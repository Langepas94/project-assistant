use anyhow::{Context, Result};
use rmcp::{
    handler::server::router::tool::ToolRouter,
    handler::server::wrapper::Parameters,
    model::CallToolRequestParams,
    schemars::JsonSchema,
    service::{RoleClient, RunningService},
    tool, tool_handler, tool_router,
    transport::{ConfigureCommandExt, TokioChildProcess},
    ClientHandler, Peer, ServerHandler, ServiceExt,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{path::PathBuf, process::Command, time::Duration};

use crate::{file_ops, support::SupportStore};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const TOOL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct ProjectServer {
    root: PathBuf,
    support: Option<SupportStore>,
    tool_router: ToolRouter<Self>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct TicketRequest {
    ticket_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct UserRequest {
    user_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct FileRequest {
    path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct SearchRequest {
    query: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct RevisionRequest {
    base: String,
    head: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct WriteRequest {
    path: String,
    content: String,
    authorized: bool,
    expected_hash: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct PreviewWriteRequest {
    path: String,
    content: String,
}

impl ProjectServer {
    pub fn new(root: PathBuf, support: Option<SupportStore>) -> Self {
        Self {
            root,
            support,
            tool_router: Self::tool_router(),
        }
    }

    fn support(&self) -> Result<&SupportStore, String> {
        self.support
            .as_ref()
            .ok_or_else(|| "support data is not configured; use --support-data <json>".to_string())
    }

    fn git(&self, args: &[&str], limit: usize) -> String {
        match Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "safe.directory")
            .env("GIT_CONFIG_VALUE_0", &self.root)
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

    #[tool(description = "Get the changed file paths between two git revisions")]
    fn git_changed_files(
        &self,
        Parameters(RevisionRequest { base, head }): Parameters<RevisionRequest>,
    ) -> Result<String, String> {
        validate_revision(&base)?;
        validate_revision(&head)?;
        let range = format!("{base}...{head}");
        let output = self.git(
            &["diff", "--name-only", "--diff-filter=ACMRTD", &range, "--"],
            30_000,
        );
        git_result(output)
    }

    #[tool(description = "Get the pull-request diff between two git revisions")]
    fn git_pr_diff(
        &self,
        Parameters(RevisionRequest { base, head }): Parameters<RevisionRequest>,
    ) -> Result<String, String> {
        validate_revision(&base)?;
        validate_revision(&head)?;
        let range = format!("{base}...{head}");
        let output = self.git(
            &["diff", "--no-ext-diff", "--unified=80", &range, "--"],
            60_000,
        );
        git_result(output)
    }

    #[tool(description = "Get concise tracked and untracked working-tree status")]
    fn git_status(&self) -> String {
        self.git(
            &["status", "--short", "--", ".", ":(exclude).assistant"],
            20_000,
        )
    }

    #[tool(description = "Read one UTF-8 file inside the project root")]
    fn read_file(
        &self,
        Parameters(FileRequest { path }): Parameters<FileRequest>,
    ) -> Result<String, String> {
        file_ops::read_file(&self.root, &path).map_err(|error| error.to_string())
    }

    #[tool(description = "Search for literal text across UTF-8 project files")]
    fn search_files(
        &self,
        Parameters(SearchRequest { query }): Parameters<SearchRequest>,
    ) -> Result<String, String> {
        let matches =
            file_ops::search_files(&self.root, &query).map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(&matches).map_err(|error| error.to_string())
    }

    #[tool(description = "Preview a bounded project file write without changing the file")]
    fn preview_write(
        &self,
        Parameters(PreviewWriteRequest { path, content }): Parameters<PreviewWriteRequest>,
    ) -> Result<String, String> {
        let result = file_ops::preview_write(&self.root, &path, &content)
            .map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(&result).map_err(|error| error.to_string())
    }

    #[tool(
        description = "Create or replace a file inside the project root after explicit task authorization"
    )]
    fn write_file(
        &self,
        Parameters(WriteRequest {
            path,
            content,
            authorized,
            expected_hash,
        }): Parameters<WriteRequest>,
    ) -> Result<String, String> {
        let result = file_ops::write_file_checked(
            &self.root,
            &path,
            &content,
            authorized,
            expected_hash.as_deref(),
        )
        .map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(&result).map_err(|error| error.to_string())
    }

    #[tool(description = "Get one support ticket from the configured JSON data")]
    fn get_ticket(
        &self,
        Parameters(TicketRequest { ticket_id }): Parameters<TicketRequest>,
    ) -> Result<String, String> {
        let ticket = self
            .support()?
            .ticket(&ticket_id)
            .map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(ticket).map_err(|error| error.to_string())
    }

    #[tool(description = "Get one support user from the configured JSON data")]
    fn get_user(
        &self,
        Parameters(UserRequest { user_id }): Parameters<UserRequest>,
    ) -> Result<String, String> {
        let user = self
            .support()?
            .user(&user_id)
            .map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(user).map_err(|error| error.to_string())
    }

    #[tool(description = "Get a support ticket joined with its user context")]
    fn get_ticket_context(
        &self,
        Parameters(TicketRequest { ticket_id }): Parameters<TicketRequest>,
    ) -> Result<String, String> {
        let context = self
            .support()?
            .context(&ticket_id)
            .map_err(|error| error.to_string())?;
        serde_json::to_string_pretty(&context).map_err(|error| error.to_string())
    }
}

fn validate_revision(revision: &str) -> Result<(), String> {
    if revision.is_empty()
        || revision.starts_with('-')
        || revision.contains("..")
        || !revision
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || matches!(value, '.' | '_' | '/' | '-'))
    {
        return Err(format!("invalid git revision: {revision}"));
    }
    Ok(())
}

fn git_result(output: String) -> Result<String, String> {
    if output.starts_with("git error:") {
        Err(output)
    } else {
        Ok(output)
    }
}

#[tool_handler(router = self.tool_router, name = "project-context", version = "1.0.0")]
impl ServerHandler for ProjectServer {}

pub async fn serve(root: PathBuf, support_data: Option<PathBuf>) -> Result<()> {
    let support = support_data
        .as_deref()
        .map(SupportStore::load)
        .transpose()?;
    ProjectServer::new(root, support)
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
    pub async fn connect(root: PathBuf, support_data: Option<PathBuf>) -> Result<Self> {
        let executable = std::env::current_exe().context("cannot locate current executable")?;
        let command = tokio::process::Command::new(executable).configure(|value| {
            value.arg("--mcp-server").arg(root);
            if let Some(path) = support_data {
                value.arg("--support-data").arg(path);
            }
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
        self.call_inner(tool, None).await
    }

    pub async fn call_with_arguments(
        &self,
        tool: &str,
        arguments: Map<String, Value>,
    ) -> Result<String> {
        self.call_inner(tool, Some(arguments)).await
    }

    async fn call_inner(
        &self,
        tool: &str,
        arguments: Option<Map<String, Value>>,
    ) -> Result<String> {
        let mut request = CallToolRequestParams::new(tool.to_string());
        if let Some(arguments) = arguments {
            request = request.with_arguments(arguments);
        }
        let result = tokio::time::timeout(TOOL_TIMEOUT, self.peer.call_tool(request))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_joined_support_context() {
        let root = std::env::current_dir().unwrap();
        let store = SupportStore::load(&root.join("examples/travel-support-data.json")).unwrap();
        let server = ProjectServer::new(root, Some(store));

        let context = server
            .get_ticket_context(Parameters(TicketRequest {
                ticket_id: "TICKET-1001".to_string(),
            }))
            .unwrap();

        assert!(context.contains("AUTH_PASSWORD_REJECTED"));
        assert!(context.contains("USER-42"));
    }

    #[test]
    fn reports_missing_support_data() {
        let server = ProjectServer::new(std::env::current_dir().unwrap(), None);

        let error = server
            .get_ticket_context(Parameters(TicketRequest {
                ticket_id: "TICKET-1001".to_string(),
            }))
            .unwrap_err();

        assert!(error.contains("--support-data"));
    }

    #[test]
    fn git_status_excludes_assistant_output() {
        let root =
            std::env::temp_dir().join(format!("project-assistant-status-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".assistant")).unwrap();
        std::fs::write(root.join(".assistant/change-report.md"), "report").unwrap();
        std::fs::write(root.join("visible.txt"), "visible").unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success());
        let server = ProjectServer::new(root.clone(), None);

        let status = server.git_status();

        assert!(status.contains("visible.txt"));
        assert!(!status.contains(".assistant"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validates_git_revisions() {
        assert!(validate_revision("0123456789abcdef").is_ok());
        assert!(validate_revision("origin/feature-review").is_ok());
        assert!(validate_revision("--output=/tmp/result").is_err());
        assert!(validate_revision("main..head").is_err());
        assert!(validate_revision("main head").is_err());
    }

    #[test]
    fn returns_pull_request_files_and_diff() {
        let root =
            std::env::temp_dir().join(format!("project-assistant-pr-diff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let run = |arguments: &[&str]| {
            let output = std::process::Command::new("git")
                .args(arguments)
                .current_dir(&root)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        };
        run(&["init", "-q"]);
        run(&["config", "user.name", "Project Assistant"]);
        run(&["config", "user.email", "assistant@example.invalid"]);
        std::fs::write(root.join("src.rs"), "fn stable() {}\n").unwrap();
        std::fs::write(root.join("deleted.rs"), "fn removed() {}\n").unwrap();
        run(&["add", "src.rs", "deleted.rs"]);
        run(&["commit", "-qm", "base"]);
        let base = run(&["rev-parse", "HEAD"]);
        std::fs::write(root.join("src.rs"), "fn changed() {}\n").unwrap();
        std::fs::remove_file(root.join("deleted.rs")).unwrap();
        run(&["add", "src.rs", "deleted.rs"]);
        run(&["commit", "-qm", "head"]);
        let head = run(&["rev-parse", "HEAD"]);
        let server = ProjectServer::new(root.clone(), None);
        let request = RevisionRequest { base, head };

        let files = server
            .git_changed_files(Parameters(RevisionRequest {
                base: request.base.clone(),
                head: request.head.clone(),
            }))
            .unwrap();
        let diff = server.git_pr_diff(Parameters(request)).unwrap();

        assert_eq!(files, "deleted.rs\nsrc.rs");
        assert!(diff.contains("-fn stable() {}"));
        assert!(diff.contains("+fn changed() {}"));
        assert!(diff.contains("-fn removed() {}"));
        let _ = std::fs::remove_dir_all(root);
    }
}
