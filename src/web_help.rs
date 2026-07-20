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
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, Semaphore};

use crate::{
    file_ops::WriteResult, github_docs::GitHubDocs, llm::Llm, project_mcp::ProjectClient, rag, work,
};

const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
const RATE_WINDOW: Duration = Duration::from_secs(60 * 60);
const RATE_LIMIT: usize = 60;
const MAX_CONCURRENT_ANSWERS: usize = 2;
const MAX_COMMAND_LENGTH: usize = 1_000;
const WORK_TIMEOUT: Duration = Duration::from_secs(30);
const APPROVAL_LIFETIME: Duration = Duration::from_secs(10 * 60);
const MAX_PENDING_APPROVALS: usize = 32;

#[derive(Clone)]
struct AppState {
    root: PathBuf,
    project: String,
    docs: Option<GitHubDocs>,
    mcp: Arc<ProjectClient>,
    limiter: Arc<RateLimiter>,
    concurrency: Arc<Semaphore>,
    work_enabled: bool,
    pending_work: Arc<Mutex<HashMap<String, PendingWork>>>,
    token_counter: Arc<AtomicU64>,
}

struct RateLimiter {
    requests: Mutex<VecDeque<Instant>>,
}

struct PendingWork {
    plan: work::ChangePlan,
    created_at: Instant,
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

#[derive(Deserialize)]
struct WorkRequest {
    command: String,
}

#[derive(Deserialize)]
struct ApplyWorkRequest {
    approval_token: String,
}

#[derive(Serialize)]
struct CapabilitiesResponse {
    local_work: bool,
    project: String,
    github: bool,
}

#[derive(Serialize)]
struct WorkPlanResponse {
    prepared: work::PreparedWork,
    approval_token: Option<String>,
}

#[derive(Serialize)]
struct ApplyWorkResponse {
    result: WriteResult,
}

#[derive(Serialize)]
struct CancelWorkResponse {
    cancelled: bool,
}

#[derive(Serialize)]
struct ReviewsResponse {
    reviews: Vec<crate::github_docs::PullRequestReview>,
}

pub async fn serve(root: PathBuf, repository: String, reference: String, bind: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .with_context(|| format!("cannot bind assistant web server to {bind}"))?;
    serve_listener(root, Some(repository), reference, listener).await
}

pub async fn serve_listener(
    root: PathBuf,
    repository: Option<String>,
    reference: String,
    listener: tokio::net::TcpListener,
) -> Result<()> {
    let work_enabled = work_enabled_for_addr(listener.local_addr()?);
    let docs = repository
        .map(|repository| GitHubDocs::new(repository, reference))
        .transpose()?;
    let project = root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("project")
        .to_string();
    let mcp = Arc::new(ProjectClient::connect(root.clone(), None).await?);
    let state = AppState {
        root,
        project,
        docs,
        mcp,
        limiter: Arc::new(RateLimiter {
            requests: Mutex::new(VecDeque::new()),
        }),
        concurrency: Arc::new(Semaphore::new(MAX_CONCURRENT_ANSWERS)),
        work_enabled,
        pending_work: Arc::new(Mutex::new(HashMap::new())),
        token_counter: Arc::new(AtomicU64::new(0)),
    };
    let app = Router::new()
        .route("/", get(index))
        .route("/styles.css", get(styles))
        .route("/app.js", get(script))
        .route("/api/help", post(help))
        .route("/api/capabilities", get(capabilities))
        .route("/api/work/plan", post(plan_work))
        .route("/api/work/apply", post(apply_work))
        .route("/api/work/cancel", post(cancel_work))
        .route("/api/reviews", get(reviews))
        .route("/health", get(health))
        .with_state(state);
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

async fn capabilities(State(state): State<AppState>) -> Json<CapabilitiesResponse> {
    Json(CapabilitiesResponse {
        local_work: state.work_enabled,
        project: state.project,
        github: state.docs.is_some(),
    })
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
    let reviews = if let Some(docs) = &state.docs {
        tokio::time::timeout(ANSWER_TIMEOUT, docs.reviews(10))
            .await
            .map_err(|_| WebError::internal("GitHub review request timed out"))?
            .map_err(WebError::internal)?
    } else {
        Vec::new()
    };
    Ok(Json(ReviewsResponse { reviews }))
}

async fn plan_work(
    State(state): State<AppState>,
    Json(request): Json<WorkRequest>,
) -> Result<Json<WorkPlanResponse>, WebError> {
    require_local_work(&state)?;
    if !state.limiter.allow().await {
        return Err(WebError::too_many_requests("hourly request limit reached"));
    }
    let goal = parse_work_command(&request.command)?;
    let prepared = tokio::time::timeout(WORK_TIMEOUT, work::prepare(&state.mcp, goal))
        .await
        .map_err(|_| WebError::internal("work planning timed out"))?
        .map_err(WebError::bad_request_error)?;
    let approval_token = match &prepared {
        work::PreparedWork::ChangePlan(plan) if plan.changed => {
            let token = next_approval_token(&state);
            let mut pending = state.pending_work.lock().await;
            pending.retain(|_, item| item.created_at.elapsed() < APPROVAL_LIFETIME);
            if pending.len() >= MAX_PENDING_APPROVALS {
                return Err(WebError::too_many_requests("too many pending approvals"));
            }
            pending.insert(
                token.clone(),
                PendingWork {
                    plan: plan.clone(),
                    created_at: Instant::now(),
                },
            );
            Some(token)
        }
        _ => None,
    };
    Ok(Json(WorkPlanResponse {
        prepared,
        approval_token,
    }))
}

async fn apply_work(
    State(state): State<AppState>,
    Json(request): Json<ApplyWorkRequest>,
) -> Result<Json<ApplyWorkResponse>, WebError> {
    require_local_work(&state)?;
    let pending = state
        .pending_work
        .lock()
        .await
        .remove(request.approval_token.trim())
        .ok_or_else(|| WebError::bad_request("approval is missing, expired, or already used"))?;
    if pending.created_at.elapsed() >= APPROVAL_LIFETIME {
        return Err(WebError::bad_request(
            "approval expired; prepare the work again",
        ));
    }
    let result = tokio::time::timeout(WORK_TIMEOUT, work::apply(&state.mcp, &pending.plan))
        .await
        .map_err(|_| WebError::internal("file write timed out"))?
        .map_err(WebError::bad_request_error)?;
    Ok(Json(ApplyWorkResponse { result }))
}

async fn cancel_work(
    State(state): State<AppState>,
    Json(request): Json<ApplyWorkRequest>,
) -> Result<Json<CancelWorkResponse>, WebError> {
    require_local_work(&state)?;
    let cancelled = state
        .pending_work
        .lock()
        .await
        .remove(request.approval_token.trim())
        .is_some();
    Ok(Json(CancelWorkResponse { cancelled }))
}

async fn answer(state: &AppState, question: &str) -> Result<HelpResponse, WebError> {
    let (documentation_commit, sources) = if let Some(docs) = &state.docs {
        docs.retrieve(question, 5)
            .await
            .map_err(WebError::internal)?
    } else {
        (
            "local files".to_string(),
            rag::retrieve(&state.root, question, 5).map_err(WebError::internal)?,
        )
    };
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

fn parse_work_command(command: &str) -> Result<&str, WebError> {
    let command = command.trim();
    if command.chars().count() > MAX_COMMAND_LENGTH {
        return Err(WebError::bad_request("command is too long"));
    }
    let goal = command
        .strip_prefix("/work")
        .filter(|_| command == "/work" || command.starts_with("/work "))
        .map(str::trim)
        .ok_or_else(|| WebError::bad_request("use /work <file-oriented goal>"))?;
    if goal.is_empty() {
        return Err(WebError::bad_request("use /work <file-oriented goal>"));
    }
    Ok(goal)
}

fn require_local_work(state: &AppState) -> Result<(), WebError> {
    if state.work_enabled {
        Ok(())
    } else {
        Err(WebError::forbidden(
            "file work is available only when the assistant listens on a loopback address",
        ))
    }
}

fn work_enabled_for_addr(address: SocketAddr) -> bool {
    address.ip().is_loopback()
}

fn next_approval_token(state: &AppState) -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = state.token_counter.fetch_add(1, Ordering::Relaxed);
    format!("{timestamp:x}-{counter:x}")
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

    fn bad_request_error(error: impl std::fmt::Display) -> Self {
        Self(StatusCode::BAD_REQUEST, error.to_string())
    }

    fn forbidden(message: &str) -> Self {
        Self(StatusCode::FORBIDDEN, message.to_string())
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

    #[test]
    fn accepts_only_work_commands_with_goals() {
        assert_eq!(
            parse_work_command("/work Найди использования `ProjectClient`").unwrap(),
            "Найди использования `ProjectClient`"
        );
        assert!(parse_work_command("/work").is_err());
        assert!(parse_work_command("/help test").is_err());
    }

    #[test]
    fn enables_file_work_only_for_loopback() {
        assert!(work_enabled_for_addr("127.0.0.1:8082".parse().unwrap()));
        assert!(work_enabled_for_addr("[::1]:8082".parse().unwrap()));
        assert!(!work_enabled_for_addr("0.0.0.0:8082".parse().unwrap()));
    }

    #[tokio::test]
    async fn limits_requests() {
        let limiter = RateLimiter {
            requests: Mutex::new((0..RATE_LIMIT).map(|_| Instant::now()).collect()),
        };
        assert!(!limiter.allow().await);
    }
}
