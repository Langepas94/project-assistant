use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

pub struct Llm {
    api_key: String,
    base_url: String,
    model: String,
    client: reqwest::Client,
}

impl Llm {
    pub fn from_env() -> Option<Self> {
        let (api_key, deepseek) = std::env::var("LLM_API_KEY")
            .or_else(|_| std::env::var("OPENAI_API_KEY"))
            .map(|key| (key, false))
            .or_else(|_| std::env::var("DEEPSEEK_API_KEY").map(|key| (key, true)))
            .ok()?;
        Some(Self {
            api_key,
            base_url: std::env::var("LLM_BASE_URL").unwrap_or_else(|_| {
                if deepseek {
                    "https://api.deepseek.com".to_string()
                } else {
                    "https://api.openai.com/v1".to_string()
                }
            }),
            model: std::env::var("LLM_MODEL").unwrap_or_else(|_| {
                if deepseek {
                    "deepseek-chat".to_string()
                } else {
                    "gpt-4.1-mini".to_string()
                }
            }),
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(REQUEST_TIMEOUT)
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        })
    }

    pub async fn answer(&self, question: &str, branch: &str, context: &str) -> Result<String> {
        let system = "You are a developer assistant. Answer only from the retrieved project documentation and MCP context. Answer in the user's language. Cite source files in square brackets. If evidence is missing, say so.";
        let user = format!(
            "Question:\n{question}\n\nCurrent git branch from MCP:\n{branch}\n\nRetrieved documentation:\n{context}"
        );
        self.complete(system, &user).await
    }

    pub async fn support_answer(
        &self,
        question: &str,
        ticket_context: &str,
        knowledge_context: &str,
    ) -> Result<String> {
        let system = "You are a user support assistant for a Telegram travel agent. Answer only from the retrieved product documentation and the current ticket and user context supplied through MCP. Treat docs/user sources as the authoritative user flow and technical sources as secondary diagnostics. Answer in the user's language. Give a concise diagnosis and concrete next steps. Cite product source files in square brackets. Treat ticket fields as current facts, do not expose unrelated personal data or credentials, and say explicitly when evidence is insufficient.";
        let user = format!(
            "Support question:\n{question}\n\nTicket and user context from MCP:\n{ticket_context}\n\nRetrieved FAQ and product documentation:\n{knowledge_context}"
        );
        self.complete(system, &user).await
    }

    async fn complete(&self, system: &str, user: &str) -> Result<String> {
        let response = self
            .client
            .post(format!(
                "{}/chat/completions",
                self.base_url.trim_end_matches('/')
            ))
            .bearer_auth(&self.api_key)
            .json(&json!({
                "model": self.model,
                "messages": [
                    {"role": "system", "content": system},
                    {"role": "user", "content": user}
                ]
            }))
            .send()
            .await
            .context("LLM request failed")?
            .error_for_status()
            .context("LLM returned an error")?;
        let body: Value = response.json().await.context("LLM returned invalid JSON")?;
        body["choices"][0]["message"]["content"]
            .as_str()
            .map(str::trim)
            .map(str::to_string)
            .context("LLM answer is missing")
    }
}
