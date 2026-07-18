use anyhow::{Context, Result};
use axum::{
    extract::State,
    http::{header, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

use crate::{github_docs::GitHubDocs, llm::Llm, project_mcp::ProjectClient, rag};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
const RATE_WINDOW: Duration = Duration::from_secs(60 * 60);
const RATE_LIMIT: usize = 60;
const MAX_CONCURRENT_ANSWERS: usize = 2;
const MAX_COMMAND_LENGTH: usize = 1_000;

#[derive(Clone)]
struct AppState {
    docs: GitHubDocs,
    mcp: Arc<ProjectClient>,
    limiter: Arc<RateLimiter>,
    concurrency: Arc<Semaphore>,
}

struct RateLimiter {
    requests: Mutex<VecDeque<Instant>>,
}

#[derive(Deserialize)]
struct HelpRequest {
    command: String,
}

#[derive(Serialize)]
struct HelpResponse {
    answer: String,
    branch: String,
    documentation_commit: String,
    sources: Vec<rag::Chunk>,
}

#[derive(Serialize)]
struct ReviewsResponse {
    reviews: Vec<crate::github_docs::PullRequestReview>,
}

pub async fn serve(root: PathBuf, repository: String, reference: String, bind: &str) -> Result<()> {
    let docs = GitHubDocs::new(repository, reference)?;
    let mcp = Arc::new(ProjectClient::connect(root, None).await?);
    let state = AppState {
        docs,
        mcp,
        limiter: Arc::new(RateLimiter {
            requests: Mutex::new(VecDeque::new()),
        }),
        concurrency: Arc::new(Semaphore::new(MAX_CONCURRENT_ANSWERS)),
    };
    let app = Router::new()
        .route("/", get(index))
        .route("/styles.css", get(styles))
        .route("/app.js", get(script))
        .route("/api/help", post(help))
        .route("/api/reviews", get(reviews))
        .route("/health", get(health))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .with_context(|| format!("cannot bind assistant web server to {bind}"))?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../web-help-static/index.html"))
}

async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../web-help-static/styles.css"),
    )
}

async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web-help-static/app.js"),
    )
}

async fn health() -> &'static str {
    "ok"
}

async fn help(
    State(state): State<AppState>,
    Json(request): Json<HelpRequest>,
) -> Result<Json<HelpResponse>, WebError> {
    if !state.limiter.allow().await {
        return Err(WebError::too_many_requests("hourly request limit reached"));
    }
    let _permit = state
        .concurrency
        .clone()
        .try_acquire_owned()
        .map_err(|_| WebError::too_many_requests("assistant is busy"))?;
    let question = parse_help_command(&request.command)?;
    let result = tokio::time::timeout(ANSWER_TIMEOUT, answer(&state, question))
        .await
        .map_err(|_| WebError::internal("assistant request timed out"))??;
    Ok(Json(result))
}

async fn reviews(State(state): State<AppState>) -> Result<Json<ReviewsResponse>, WebError> {
    if !state.limiter.allow().await {
        return Err(WebError::too_many_requests("hourly request limit reached"));
    }
    let reviews = tokio::time::timeout(ANSWER_TIMEOUT, state.docs.reviews(10))
        .await
        .map_err(|_| WebError::internal("GitHub review request timed out"))?
        .map_err(WebError::internal)?;
    Ok(Json(ReviewsResponse { reviews }))
}

async fn answer(state: &AppState, question: &str) -> Result<HelpResponse, WebError> {
    let (documentation_commit, sources) = state
        .docs
        .retrieve(question, 5)
        .await
        .map_err(WebError::internal)?;
    let branch = state
        .mcp
        .call("git_branch")
        .await
        .map_err(WebError::internal)?;
    let context = rag::render(&sources);
    let llm = Llm::from_env().ok_or_else(|| WebError::internal("LLM is not configured"))?;
    let answer = llm
        .answer(question, &branch, &context)
        .await
        .map_err(WebError::internal)?;
    Ok(HelpResponse {
        answer,
        branch,
        documentation_commit,
        sources,
    })
}

fn parse_help_command(command: &str) -> Result<&str, WebError> {
    let command = command.trim();
    if command.chars().count() > MAX_COMMAND_LENGTH {
        return Err(WebError::bad_request("command is too long"));
    }
    let question = command
        .strip_prefix("/help")
        .filter(|_| command == "/help" || command.starts_with("/help "))
        .map(str::trim)
        .ok_or_else(|| WebError::bad_request("use /help <question>"))?;
    if question.is_empty() {
        return Err(WebError::bad_request("use /help <question>"));
    }
    Ok(question)
}

impl RateLimiter {
    async fn allow(&self) -> bool {
        let now = Instant::now();
        let mut requests = self.requests.lock().await;
        while requests
            .front()
            .is_some_and(|timestamp| now.duration_since(*timestamp) >= RATE_WINDOW)
        {
            requests.pop_front();
        }
        if requests.len() >= RATE_LIMIT {
            return false;
        }
        requests.push_back(now);
        true
    }
}

#[derive(Debug)]
struct WebError(StatusCode, String);

impl WebError {
    fn bad_request(message: &str) -> Self {
        Self(StatusCode::BAD_REQUEST, message.to_string())
    }

    fn internal(error: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    }

    fn too_many_requests(message: &str) -> Self {
        Self(StatusCode::TOO_MANY_REQUESTS, message.to_string())
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> axum::response::Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_help_commands_with_questions() {
        assert_eq!(
            parse_help_command("/help Как устроен проект?").unwrap(),
            "Как устроен проект?"
        );
        assert!(parse_help_command("Как устроен проект?").is_err());
        assert!(parse_help_command("/help").is_err());
        assert!(parse_help_command("/helper test").is_err());
        assert!(parse_help_command(&format!("/help {}", "a".repeat(1_001))).is_err());
    }

    #[tokio::test]
    async fn limits_requests() {
        let limiter = RateLimiter {
            requests: Mutex::new((0..RATE_LIMIT).map(|_| Instant::now()).collect()),
        };
        assert!(!limiter.allow().await);
    }
}
