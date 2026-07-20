use crate::{model::SupportContext, store::Store};
use anyhow::{Context, Result};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::CallToolRequestParams,
    schemars::JsonSchema,
    service::{RoleClient, RunningService},
    tool, tool_handler, tool_router,
    transport::{ConfigureCommandExt, TokioChildProcess},
    ClientHandler, Peer, ServerHandler, ServiceExt,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{path::PathBuf, time::Duration};

#[derive(Debug, Deserialize, JsonSchema)]
struct TelegramUserRequest {
    telegram_user_id: u64,
}

#[derive(Clone)]
pub struct JsonCrmServer {
    store: Store,
    tool_router: ToolRouter<Self>,
}

impl JsonCrmServer {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl JsonCrmServer {
    #[tool(
        description = "Read the active support ticket and linked user for a Telegram user from the configured CRM data"
    )]
    fn get_user_ticket_context(
        &self,
        Parameters(TelegramUserRequest { telegram_user_id }): Parameters<TelegramUserRequest>,
    ) -> Result<String, String> {
        let context = self
            .store
            .context_for_telegram_user(telegram_user_id)
            .map_err(|error| error.to_string())?;
        serde_json::to_string(&context).map_err(|error| error.to_string())
    }
}

#[tool_handler(router = self.tool_router, name = "support-json-crm", version = "1.0.0")]
impl ServerHandler for JsonCrmServer {}

pub async fn serve(data: PathBuf) -> Result<()> {
    JsonCrmServer::new(Store::load(&data)?)
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}

#[derive(Clone)]
struct Handler;

impl ClientHandler for Handler {}

pub struct CrmClient {
    peer: Peer<RoleClient>,
    _service: RunningService<RoleClient, Handler>,
}

impl CrmClient {
    pub async fn connect(data: PathBuf) -> Result<Self> {
        let executable = std::env::current_exe().context("cannot locate executable")?;
        let command = tokio::process::Command::new(executable).configure(|value| {
            value.arg("mcp-server").arg("--data").arg(data);
        });
        let transport = TokioChildProcess::new(command).context("cannot start JSON CRM MCP")?;
        let service = tokio::time::timeout(Duration::from_secs(15), Handler.serve(transport))
            .await
            .context("JSON CRM MCP connection timed out")??;
        let peer = service.peer().clone();
        tokio::time::timeout(Duration::from_secs(15), peer.list_all_tools())
            .await
            .context("JSON CRM MCP tool listing timed out")?
            .context("cannot list JSON CRM MCP tools")?;
        Ok(Self {
            peer,
            _service: service,
        })
    }

    pub async fn user_ticket_context(&self, telegram_user_id: u64) -> Result<SupportContext> {
        let mut arguments = Map::new();
        arguments.insert("telegram_user_id".into(), Value::from(telegram_user_id));
        let request = CallToolRequestParams::new("get_user_ticket_context".to_string())
            .with_arguments(arguments);
        let result = tokio::time::timeout(Duration::from_secs(15), self.peer.call_tool(request))
            .await
            .context("JSON CRM MCP call timed out")?
            .context("JSON CRM MCP call failed")?;
        let text = result
            .content
            .iter()
            .filter_map(|item| item.as_text().map(|value| value.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        if result.is_error.unwrap_or(false) {
            anyhow::bail!(text);
        }
        serde_json::from_str(&text).context("JSON CRM MCP returned invalid context")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn tool_returns_joined_context() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/support.json");
        let server = JsonCrmServer::new(Store::load(&path).unwrap());
        let output = server
            .get_user_ticket_context(Parameters(TelegramUserRequest {
                telegram_user_id: 201223976,
            }))
            .unwrap();
        assert!(output.contains("AUTH_CODE_EXPIRED"));
        assert!(output.contains("USER-42"));
    }
}
