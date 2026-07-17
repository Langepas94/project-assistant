use anyhow::{Context, Result};
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{path::PathBuf, sync::Arc};

use crate::{llm::Llm, project_mcp::ProjectClient, rag, support::SupportContext};

#[derive(Clone)]
struct AppState {
    root: PathBuf,
    mcp: Arc<ProjectClient>,
    password: Arc<String>,
}

#[derive(Deserialize)]
struct AnswerRequest {
    ticket_id: String,
    question: String,
}

#[derive(Serialize)]
struct AnswerResponse {
    answer: String,
    context: SupportContext,
    sources: Vec<rag::Chunk>,
}

pub async fn serve(root: PathBuf, support_data: PathBuf, bind: &str) -> Result<()> {
    let password = std::env::var("SUPPORT_WEB_PASSWORD")
        .context("SUPPORT_WEB_PASSWORD is required for web mode")?;
    let mcp = Arc::new(ProjectClient::connect(root.clone(), Some(support_data)).await?);
    let state = AppState {
        root,
        mcp,
        password: Arc::new(password),
    };
    let app = Router::new()
        .route("/support/", get(index))
        .route("/support/styles.css", get(styles))
        .route("/support/app.js", get(script))
        .route("/support/api/context/:ticket_id", get(context))
        .route("/support/api/answer", post(answer))
        .route("/support/health", get(health))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .with_context(|| format!("cannot bind support web server to {bind}"))?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../web-static/index.html"))
}

async fn styles() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../web-static/styles.css"),
    )
}

async fn script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web-static/app.js"),
    )
}

async fn health() -> &'static str {
    "ok"
}

async fn context(
    State(state): State<AppState>,
    Path(ticket_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<SupportContext>, WebError> {
    authorize(&state, &headers)?;
    Ok(Json(load_context(&state, &ticket_id).await?))
}

async fn answer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<AnswerRequest>,
) -> Result<Json<AnswerResponse>, WebError> {
    authorize(&state, &headers)?;
    let question = request.question.trim();
    if question.is_empty() {
        return Err(WebError::bad_request("question cannot be empty"));
    }
    let context = load_context(&state, &request.ticket_id).await?;
    let retrieval_query = format!(
        "{question}\n{}\n{}\n{}\n{}",
        context.ticket.subject,
        context.ticket.description,
        context.ticket.metadata,
        context.user.travel_preferences.join(" ")
    );
    let sources =
        rag::retrieve_support(&state.root, &retrieval_query, 5).map_err(WebError::internal)?;
    let knowledge = rag::render(&sources);
    let ticket_json = serde_json::to_string_pretty(&context).map_err(WebError::internal)?;
    let answer = match Llm::from_env() {
        Some(llm) => llm
            .support_answer(question, &ticket_json, &knowledge)
            .await
            .map_err(WebError::internal)?,
        None => "LLM is not configured on the support server".to_string(),
    };
    Ok(Json(AnswerResponse {
        answer,
        context,
        sources,
    }))
}

async fn load_context(state: &AppState, ticket_id: &str) -> Result<SupportContext, WebError> {
    let mut arguments = Map::new();
    arguments.insert(
        "ticket_id".to_string(),
        Value::String(ticket_id.to_string()),
    );
    let output = state
        .mcp
        .call_with_arguments("get_ticket_context", arguments)
        .await
        .map_err(WebError::not_found)?;
    serde_json::from_str(&output).map_err(WebError::internal)
}

fn authorize(state: &AppState, headers: &HeaderMap) -> Result<(), WebError> {
    let supplied = headers
        .get("x-support-password")
        .and_then(|value| value.to_str().ok());
    if supplied == Some(state.password.as_str()) {
        Ok(())
    } else {
        Err(WebError(
            StatusCode::UNAUTHORIZED,
            "invalid support password".to_string(),
        ))
    }
}

struct WebError(StatusCode, String);

impl WebError {
    fn bad_request(message: &str) -> Self {
        Self(StatusCode::BAD_REQUEST, message.to_string())
    }

    fn not_found(error: impl std::fmt::Display) -> Self {
        Self(StatusCode::NOT_FOUND, error.to_string())
    }

    fn internal(error: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
    }
}

impl IntoResponse for WebError {
    fn into_response(self) -> axum::response::Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}
