mod guard;
mod llm;
mod mcp;
mod model;
mod rag;
mod store;

use anyhow::{Context, Result};
use axum::{
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use llm::Llm;
use mcp::CrmClient;
use rag::Knowledge;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const REQUEST_LIMIT: u32 = 30;
const REQUEST_WINDOW: Duration = Duration::from_secs(60 * 60);

#[derive(Clone)]
struct AppState {
    crm: Arc<CrmClient>,
    knowledge: Knowledge,
    llm: Llm,
    access_key: Arc<String>,
    rate_limits: Arc<Mutex<HashMap<IpAddr, RateBucket>>>,
}

#[derive(Deserialize)]
struct SupportRequest {
    command: String,
    telegram_user_id: u64,
}

#[derive(Serialize)]
struct AnswerResponse {
    answer: String,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
}

struct RateBucket {
    started_at: Instant,
    requests: u32,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().map(String::as_str) == Some("mcp-server") {
        let data = option(&args[1..], "--data").context("--data is required")?;
        return mcp::serve(PathBuf::from(data)).await;
    }
    serve().await
}

async fn serve() -> Result<()> {
    let data = required_env("SUPPORT_DATA_PATH")?;
    let knowledge_root = required_env("SUPPORT_KNOWLEDGE_DIR")?;
    let bind = std::env::var("SUPPORT_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let state = AppState {
        crm: Arc::new(CrmClient::connect(PathBuf::from(data)).await?),
        knowledge: Knowledge::load(&PathBuf::from(knowledge_root))?,
        llm: Llm::from_env()?,
        access_key: Arc::new(required_env("SUPPORT_ACCESS_KEY")?),
        rate_limits: Arc::new(Mutex::new(HashMap::new())),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/api/support", post(support))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("cannot bind {bind}"))?;
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

async fn support(
    State(state): State<AppState>,
    ConnectInfo(address): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<SupportRequest>,
) -> Result<Json<AnswerResponse>, ApiError> {
    if !authorized(&headers, &state.access_key) {
        return Err(ApiError::unauthorized());
    }
    if !allow_request(&state, client_address(&headers, address.ip())) {
        return Err(ApiError::too_many_requests());
    }
    let question = parse_support_command(&request.command).ok_or_else(ApiError::bad_request)?;
    if question.chars().count() > 2_000 {
        return Err(ApiError::bad_request());
    }
    if !guard::allows(question) {
        return Ok(Json(AnswerResponse {
            answer: guard::refusal().into(),
        }));
    }
    let context = state
        .crm
        .user_ticket_context(request.telegram_user_id)
        .await
        .map_err(|_| ApiError::not_found())?;
    let ticket_relevant = ticket_is_relevant(question, &context);
    let retrieval_query = if ticket_relevant {
        format!(
            "{} {} {} {}",
            question, context.ticket.subject, context.ticket.description, context.ticket.metadata
        )
    } else {
        question.to_string()
    };
    let knowledge = state.knowledge.retrieve(&retrieval_query, 5);
    if knowledge.is_empty() {
        return Ok(Json(AnswerResponse {
            answer: "Мне недостаточно данных для точного ответа. Уточните, на каком шаге возникла проблема и что показал продукт.".into(),
        }));
    }
    let safe_context = guard::safe_context(&context, ticket_relevant);
    let generated = state
        .llm
        .answer(question, &safe_context, &knowledge)
        .await
        .map_err(|_| ApiError::internal())?;
    Ok(Json(AnswerResponse {
        answer: guard::safe_answer(&generated),
    }))
}

fn client_address(headers: &HeaderMap, fallback: IpAddr) -> IpAddr {
    headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}

fn authorized(headers: &HeaderMap, access_key: &str) -> bool {
    headers
        .get("x-support-key")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == access_key)
}

fn ticket_is_relevant(question: &str, context: &model::SupportContext) -> bool {
    let question_terms = relevance_terms(question);
    let ticket_text = format!(
        "{} {} {}",
        context.ticket.subject, context.ticket.description, context.ticket.metadata
    );
    relevance_terms(&ticket_text)
        .iter()
        .any(|term| question_terms.contains(term))
}

fn relevance_terms(value: &str) -> HashSet<String> {
    let stop_words = [
        "была",
        "были",
        "было",
        "ваш",
        "ваша",
        "ваше",
        "данных",
        "который",
        "может",
        "могу",
        "почему",
        "получается",
        "проблема",
        "пользователь",
        "работает",
        "система",
        "через",
        "what",
        "when",
        "where",
        "which",
        "works",
    ]
    .into_iter()
    .collect::<HashSet<_>>();
    value
        .to_lowercase()
        .replace('ё', "е")
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .filter(|term| term.chars().count() >= 3 && !stop_words.contains(term))
        .map(str::to_string)
        .collect()
}

fn parse_support_command(command: &str) -> Option<&str> {
    let command = command.trim();
    let question = command.strip_prefix("/support")?;
    if !question.is_empty() && !question.starts_with(char::is_whitespace) {
        return None;
    }
    let question = question.trim();
    (!question.is_empty()).then_some(question)
}

fn allow_request(state: &AppState, address: IpAddr) -> bool {
    let now = Instant::now();
    let Ok(mut buckets) = state.rate_limits.lock() else {
        return false;
    };
    buckets.retain(|_, bucket| now.duration_since(bucket.started_at) < REQUEST_WINDOW);
    let bucket = buckets.entry(address).or_insert(RateBucket {
        started_at: now,
        requests: 0,
    });
    if bucket.requests >= REQUEST_LIMIT {
        return false;
    }
    bucket.requests += 1;
    true
}

fn required_env(name: &str) -> Result<String> {
    let value = std::env::var(name).with_context(|| format!("{name} is required"))?;
    if value.trim().is_empty() {
        anyhow::bail!("{name} cannot be empty");
    }
    Ok(value)
}

fn option(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

async fn health() -> &'static str {
    "ok"
}

struct ApiError(StatusCode);

impl ApiError {
    fn unauthorized() -> Self {
        Self(StatusCode::UNAUTHORIZED)
    }

    fn bad_request() -> Self {
        Self(StatusCode::BAD_REQUEST)
    }

    fn not_found() -> Self {
        Self(StatusCode::NOT_FOUND)
    }

    fn too_many_requests() -> Self {
        Self(StatusCode::TOO_MANY_REQUESTS)
    }

    fn internal() -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let message = match self.0 {
            StatusCode::BAD_REQUEST => "Используйте команду /support и напишите вопрос",
            StatusCode::NOT_FOUND => "Обращение не найдено",
            StatusCode::TOO_MANY_REQUESTS => "Слишком много запросов. Попробуйте позже",
            _ => "Сервис временно недоступен",
        };
        (self.0, Json(ErrorResponse { error: message })).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth_context() -> model::SupportContext {
        model::SupportContext {
            ticket: model::Ticket {
                id: "T-1".into(),
                user_id: "U-1".into(),
                status: "open".into(),
                subject: "Не получается войти".into(),
                description: "Трижды введен код из старого сообщения".into(),
                channel: Some("telegram".into()),
                metadata: serde_json::json!({
                    "topic": "authentication",
                    "keywords": ["авторизация", "вход", "войти", "код"]
                }),
            },
            user: model::User {
                id: "U-1".into(),
                telegram_user_id: 101,
                locale: Some("ru-RU".into()),
                segment: None,
                attributes: serde_json::Value::Null,
            },
        }
    }

    #[test]
    fn parses_support_command() {
        assert_eq!(
            parse_support_command("/support Почему не работает вход?"),
            Some("Почему не работает вход?")
        );
        assert_eq!(
            parse_support_command(" /support   Где мой заказ? "),
            Some("Где мой заказ?")
        );
        assert_eq!(parse_support_command("/support"), None);
        assert_eq!(parse_support_command("/supporter вопрос"), None);
        assert_eq!(parse_support_command("Почему не работает вход?"), None);
    }

    #[test]
    fn reads_proxy_client_address() {
        let mut headers = HeaderMap::new();
        headers.insert("x-real-ip", "203.0.113.7".parse().unwrap());
        assert_eq!(
            client_address(&headers, "127.0.0.1".parse().unwrap()),
            "203.0.113.7".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn requires_matching_access_key() {
        let mut headers = HeaderMap::new();
        headers.insert("x-support-key", "expected-value".parse().unwrap());
        assert!(authorized(&headers, "expected-value"));
        assert!(!authorized(&headers, "another-value"));
    }

    #[test]
    fn unrelated_question_does_not_use_auth_ticket() {
        assert!(!ticket_is_relevant(
            "У меня не получается запланировать поездку на самолете",
            &auth_context()
        ));
    }

    #[test]
    fn authentication_question_uses_auth_ticket() {
        assert!(ticket_is_relevant(
            "Почему не работает авторизация и не приходит код?",
            &auth_context()
        ));
    }
}
