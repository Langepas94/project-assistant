use anyhow::{Context, Result};
use rmcp::{
    handler::server::router::tool::ToolRouter,
    model::CallToolRequestParams,
    service::{RoleClient, RunningService},
    tool, tool_handler, tool_router,
    transport::{ConfigureCommandExt, TokioChildProcess},
    ClientHandler, Peer, ServerHandler, ServiceExt,
};
use std::{path::PathBuf, process::Command, time::Duration};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const TOOL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct ProjectServer {
    root: PathBuf,
    tool_router: ToolRouter<Self>,
}

impl ProjectServer {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            tool_router: Self::tool_router(),
        }
    }

    fn git(&self, args: &[&str], limit: usize) -> String {
        match Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .output()
        {
            Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
                .trim()
                .chars()
                .take(limit)
                .collect(),
            Ok(output) => format!(
                "git error: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
            Err(error) => format!("git error: {error}"),
        }
    }
}

#[tool_router]
impl ProjectServer {
    #[tool(description = "Get the current git branch")]
    fn git_branch(&self) -> String {
        self.git(&["branch", "--show-current"], 1_000)
    }

    #[tool(description = "List tracked project files")]
    fn list_files(&self) -> String {
        self.git(&["ls-files"], 30_000)
    }

    #[tool(description = "Get staged and unstaged changes")]
    fn git_diff(&self) -> String {
        let unstaged = self.git(&["diff", "--"], 20_000);
        let staged = self.git(&["diff", "--cached", "--"], 20_000);
        if unstaged.is_empty() && staged.is_empty() {
            "Working tree has no tracked changes".to_string()
        } else {
            format!("{unstaged}\n{staged}").trim().to_string()
        }
    }
}

#[tool_handler(router = self.tool_router, name = "project-context", version = "1.0.0")]
impl ServerHandler for ProjectServer {}

pub async fn serve(root: PathBuf) -> Result<()> {
    ProjectServer::new(root)
        .serve(rmcp::transport::stdio())
        .await?
        .waiting()
        .await?;
    Ok(())
}

#[derive(Clone)]
struct ProjectClientHandler;

impl ClientHandler for ProjectClientHandler {}

pub struct ProjectClient {
    peer: Peer<RoleClient>,
    _service: RunningService<RoleClient, ProjectClientHandler>,
}

impl ProjectClient {
    pub async fn connect(root: PathBuf) -> Result<Self> {
        let executable = std::env::current_exe().context("cannot locate current executable")?;
        let command = tokio::process::Command::new(executable).configure(|value| {
            value.arg("--mcp-server").arg(root);
        });
        let transport = TokioChildProcess::new(command).context("cannot start project MCP")?;
        let service = tokio::time::timeout(CONNECT_TIMEOUT, ProjectClientHandler.serve(transport))
            .await
            .context("project MCP connection timed out")??;
        let peer = service.peer().clone();
        tokio::time::timeout(TOOL_TIMEOUT, peer.list_all_tools())
            .await
            .context("MCP tool listing timed out")?
            .context("cannot list MCP tools")?;
        Ok(Self {
            peer,
            _service: service,
        })
    }

    pub async fn call(&self, tool: &str) -> Result<String> {
        let result = tokio::time::timeout(
            TOOL_TIMEOUT,
            self.peer
                .call_tool(CallToolRequestParams::new(tool.to_string())),
        )
        .await
        .with_context(|| format!("MCP call timed out: {tool}"))?
        .with_context(|| format!("MCP call failed: {tool}"))?;
        let output = result
            .content
            .iter()
            .filter_map(|content| content.as_text().map(|text| text.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        if result.is_error.unwrap_or(false) {
            anyhow::bail!(output);
        }
        Ok(output)
    }
}
