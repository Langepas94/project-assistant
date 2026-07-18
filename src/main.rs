mod file_ops;
mod github_docs;
mod llm;
mod project_mcp;
mod rag;
mod support;
mod web_help;
mod web_support;

use anyhow::{Context, Result};
use serde_json::{Map, Value};
use std::{io::Write, path::PathBuf};

struct CliOptions {
    root: PathBuf,
    support_data: Option<PathBuf>,
    web_bind: Option<String>,
    assistant_web_bind: Option<String>,
    github_repository: Option<String>,
    github_reference: String,
    command: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments.first().map(String::as_str) == Some("--mcp-server") {
        let root = arguments
            .get(1)
            .map(PathBuf::from)
            .context("--mcp-server requires a project path")?;
        let support_data = parse_mcp_support_data(&arguments[2..])?;
        return project_mcp::serve(root, support_data).await;
    }

    let options = parse_arguments(&arguments)?;
    if let Some(bind) = options.assistant_web_bind {
        let repository = options
            .github_repository
            .context("--assistant-web requires --github-repo <owner/name>")?;
        return web_help::serve(options.root, repository, options.github_reference, &bind).await;
    }
    if let Some(bind) = options.web_bind {
        let support_data = options
            .support_data
            .context("--web requires --support-data <json>")?;
        return web_support::serve(options.root, support_data, &bind).await;
    }
    let mcp =
        project_mcp::ProjectClient::connect(options.root.clone(), options.support_data.clone())
            .await?;
    if let Some(command) = options.command {
        return handle(&options.root, &mcp, &command).await;
    }

    println!("Project assistant: {}", options.root.display());
    println!("Use /help <question>, /support <ticket-id> <question>, /work <goal>, /review <base> <head>, /review-github <owner/repo> <pr>, or /exit");
    loop {
        print!("> ");
        std::io::stdout().flush()?;
        let mut input = String::new();
        if std::io::stdin().read_line(&mut input)? == 0 {
            break;
        }
        let input = input.trim();
        if input == "/exit" {
            break;
        }
        if let Err(error) = handle(&options.root, &mcp, input).await {
            eprintln!("Error: {error:#}");
        }
    }
    Ok(())
}

fn parse_arguments(arguments: &[String]) -> Result<CliOptions> {
    let mut root = std::env::current_dir()?;
    let mut support_data = None;
    let mut web_bind = None;
    let mut assistant_web_bind = None;
    let mut github_repository = None;
    let mut github_reference = "main".to_string();
    let mut command = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        if arguments[index] == "--project" {
            root = arguments
                .get(index + 1)
                .map(PathBuf::from)
                .context("--project requires a path")?;
            index += 2;
        } else if arguments[index] == "--support-data" {
            support_data = Some(
                arguments
                    .get(index + 1)
                    .map(PathBuf::from)
                    .context("--support-data requires a JSON path")?,
            );
            index += 2;
        } else if arguments[index] == "--web" {
            web_bind = Some(
                arguments
                    .get(index + 1)
                    .cloned()
                    .context("--web requires a bind address")?,
            );
            index += 2;
        } else if arguments[index] == "--assistant-web" {
            assistant_web_bind = Some(
                arguments
                    .get(index + 1)
                    .cloned()
                    .context("--assistant-web requires a bind address")?,
            );
            index += 2;
        } else if arguments[index] == "--github-repo" {
            github_repository = Some(
                arguments
                    .get(index + 1)
                    .cloned()
                    .context("--github-repo requires owner/name")?,
            );
            index += 2;
        } else if arguments[index] == "--github-ref" {
            github_reference = arguments
                .get(index + 1)
                .cloned()
                .context("--github-ref requires a branch or tag")?;
            index += 2;
        } else {
            command.push(arguments[index].clone());
            index += 1;
        }
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("project does not exist: {}", root.display()))?;
    let support_data = support_data
        .map(|path| {
            path.canonicalize()
                .with_context(|| format!("support data does not exist: {}", path.display()))
        })
        .transpose()?;
    Ok(CliOptions {
        root,
        support_data,
        web_bind,
        assistant_web_bind,
        github_repository,
        github_reference,
        command: (!command.is_empty()).then(|| command.join(" ")),
    })
}

fn parse_mcp_support_data(arguments: &[String]) -> Result<Option<PathBuf>> {
    match arguments {
        [] => Ok(None),
        [flag, path] if flag == "--support-data" => Ok(Some(PathBuf::from(path))),
        _ => anyhow::bail!("invalid MCP server arguments"),
    }
}

async fn handle(
    root: &std::path::Path,
    mcp: &project_mcp::ProjectClient,
    input: &str,
) -> Result<()> {
    if input == "/help" || input.starts_with("/help ") {
        return handle_help(root, mcp, input.trim_start_matches("/help").trim()).await;
    }
    if input == "/support" || input.starts_with("/support ") {
        return handle_support(root, mcp, input.trim_start_matches("/support").trim()).await;
    }
    if input == "/work" || input.starts_with("/work ") {
        return handle_work(mcp, input.trim_start_matches("/work").trim()).await;
    }
    if input == "/review" || input.starts_with("/review ") {
        return handle_review(root, mcp, input.trim_start_matches("/review").trim()).await;
    }
    if input == "/review-github" || input.starts_with("/review-github ") {
        return handle_github_review(input.trim_start_matches("/review-github").trim()).await;
    }
    anyhow::bail!(
        "unknown command; use /help <question>, /support <ticket-id> <question>, /work <goal>, /review <base> <head>, or /review-github <owner/repo> <pr>"
    )
}

enum WorkGoal {
    FindUsages(String),
    ChangeReport,
}

fn parse_work_goal(goal: &str) -> Result<WorkGoal> {
    let lower = goal.to_lowercase();
    if lower.contains("changelog")
        || lower.contains("change report")
        || lower.contains("отчет об изменен")
        || lower.contains("отчёт об изменен")
        || lower.contains("список изменен")
        || lower.contains("подготовь diff")
    {
        return Ok(WorkGoal::ChangeReport);
    }
    if lower.contains("использ") || lower.contains("usage") || lower.contains("uses") {
        let query = extract_search_query(goal)
            .context("name the component or API whose usages should be found")?;
        return Ok(WorkGoal::FindUsages(query));
    }
    anyhow::bail!(
        "unsupported goal; try `/work Найди все использования ProjectClient` or `/work Подготовь отчет об изменениях`"
    )
}

fn extract_search_query(goal: &str) -> Option<String> {
    for delimiter in ['`', '"', '\''] {
        let mut parts = goal.split(delimiter);
        let _ = parts.next();
        if let Some(value) = parts
            .next()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(value.to_string());
        }
    }
    goal.split_whitespace()
        .next_back()
        .map(|value| {
            value.trim_matches(|character: char| !character.is_alphanumeric() && character != '_')
        })
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

async fn handle_work(mcp: &project_mcp::ProjectClient, goal: &str) -> Result<()> {
    if goal.is_empty() {
        println!("Usage: /work <file-oriented goal>");
        return Ok(());
    }
    match parse_work_goal(goal)? {
        WorkGoal::FindUsages(query) => {
            let mut arguments = Map::new();
            arguments.insert("query".to_string(), Value::String(query.clone()));
            let result = mcp.call_with_arguments("search_files", arguments).await?;
            println!("Usages of {query}:\n{result}");
        }
        WorkGoal::ChangeReport => {
            let branch = mcp.call("git_branch").await?;
            let files = mcp.call("list_files").await?;
            let status = mcp.call("git_status").await?;
            let diff = mcp.call("git_diff").await?;
            let readme = read_optional_file(mcp, "README.md").await;
            let report = render_change_report(&branch, &files, &readme, &status, &diff);
            let mut arguments = Map::new();
            arguments.insert(
                "path".to_string(),
                Value::String(".assistant/change-report.md".to_string()),
            );
            arguments.insert("content".to_string(), Value::String(report));
            arguments.insert("authorized".to_string(), Value::Bool(true));
            let result = mcp.call_with_arguments("write_file", arguments).await?;
            println!("Change report result:\n{result}");
        }
    }
    Ok(())
}

async fn read_optional_file(mcp: &project_mcp::ProjectClient, path: &str) -> String {
    let mut arguments = Map::new();
    arguments.insert("path".to_string(), Value::String(path.to_string()));
    mcp.call_with_arguments("read_file", arguments)
        .await
        .unwrap_or_default()
}

fn render_change_report(
    branch: &str,
    files: &str,
    readme: &str,
    status: &str,
    diff: &str,
) -> String {
    let tracked_files = files.lines().filter(|line| !line.trim().is_empty()).count();
    let title = readme
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .unwrap_or("Unknown project");
    let mut changed_files = diff
        .lines()
        .filter_map(|line| line.strip_prefix("diff --git a/"))
        .filter_map(|line| line.split_once(" b/").map(|(path, _)| path))
        .collect::<Vec<_>>();
    changed_files.extend(status.lines().filter_map(status_path));
    changed_files.sort_unstable();
    changed_files.dedup();
    let changed = if changed_files.is_empty() {
        "- No tracked changes".to_string()
    } else {
        changed_files
            .iter()
            .map(|path| format!("- `{path}`"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "# Project change report\n\nGenerated deterministically from project files and MCP git context.\n\n- Project: {title}\n- Branch: `{branch}`\n- Tracked files inspected: {tracked_files}\n\n## Changed files\n\n{changed}\n\n## Git status\n\n```text\n{status}\n```\n\n## Diff\n\n```diff\n{diff}\n```\n"
    )
}

fn status_path(line: &str) -> Option<&str> {
    let offset = match line.as_bytes() {
        [first, b' ', ..] if *first != b' ' => 2,
        [_, _, b' ', ..] => 3,
        _ => return None,
    };
    line.get(offset..)
        .map(str::trim)
        .filter(|path| !path.is_empty())
}

async fn handle_help(
    root: &std::path::Path,
    mcp: &project_mcp::ProjectClient,
    question: &str,
) -> Result<()> {
    if question.is_empty() {
        println!("Usage: /help <question about the project>");
        return Ok(());
    }
    let chunks = rag::retrieve(root, question, 5)?;
    let context = rag::render(&chunks);
    let branch = mcp.call("git_branch").await?;
    let answer = match llm::Llm::from_env() {
        Some(llm) => llm.answer(question, &branch, &context).await?,
        None => format!(
            "Current branch: {branch}\n\nRelevant documentation:\n{context}\n\nSet LLM_API_KEY or OPENAI_API_KEY for a synthesized answer."
        ),
    };
    println!("{answer}");
    Ok(())
}

async fn handle_review(
    root: &std::path::Path,
    mcp: &project_mcp::ProjectClient,
    arguments: &str,
) -> Result<()> {
    let revisions = arguments.split_whitespace().collect::<Vec<_>>();
    let [base, head] = revisions.as_slice() else {
        println!("Usage: /review <base-revision> <head-revision>");
        return Ok(());
    };
    let mut tool_arguments = Map::new();
    tool_arguments.insert("base".to_string(), Value::String((*base).to_string()));
    tool_arguments.insert("head".to_string(), Value::String((*head).to_string()));
    let changed_files = mcp
        .call_with_arguments("git_changed_files", tool_arguments.clone())
        .await?;
    let diff = mcp
        .call_with_arguments("git_pr_diff", tool_arguments)
        .await?;
    if changed_files.trim().is_empty() || diff.trim().is_empty() {
        println!("No changes found between {base} and {head}.");
        return Ok(());
    }
    let retrieval_query = format!(
        "code review architecture safety errors tests {} {}",
        changed_files,
        diff.chars().take(12_000).collect::<String>()
    );
    let documentation = rag::render(&rag::retrieve(root, &retrieval_query, 5)?);
    let mut code_documents = Vec::new();
    for path in changed_files
        .lines()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .take(12)
    {
        let content = read_optional_file(mcp, path).await;
        if !content.is_empty() {
            code_documents.push((path.to_string(), content));
        }
    }
    let code_context = rag::render(&rag::retrieve_documents(
        code_documents,
        &retrieval_query,
        6,
    ));
    let llm = llm::Llm::from_env()
        .context("PR review requires LLM_API_KEY or OPENAI_API_KEY, LLM_BASE_URL and LLM_MODEL")?;
    let answer = llm
        .review_answer(
            base,
            head,
            &changed_files,
            &diff,
            &documentation,
            &code_context,
        )
        .await?;
    println!("{answer}");
    Ok(())
}

async fn handle_github_review(arguments: &str) -> Result<()> {
    let values = arguments.split_whitespace().collect::<Vec<_>>();
    let [repository, number] = values.as_slice() else {
        println!("Usage: /review-github <owner/repository> <pull-request-number>");
        return Ok(());
    };
    let number = number
        .parse::<u64>()
        .context("pull request number must be a positive integer")?;
    let source = github_docs::GitHubDocs::new((*repository).to_string(), "main".to_string())?;
    let evidence = source.pull_request_evidence(number).await?;
    let llm = llm::Llm::from_env().context(
        "GitHub PR review requires LLM_API_KEY or OPENAI_API_KEY, LLM_BASE_URL and LLM_MODEL",
    )?;
    let answer = llm
        .review_answer(
            &evidence.base,
            &evidence.head,
            &evidence.changed_files,
            &evidence.diff,
            &evidence.documentation,
            &evidence.code_context,
        )
        .await?;
    println!("{answer}");
    Ok(())
}

async fn handle_support(
    root: &std::path::Path,
    mcp: &project_mcp::ProjectClient,
    arguments: &str,
) -> Result<()> {
    let mut parts = arguments.splitn(2, char::is_whitespace);
    let ticket_id = parts.next().unwrap_or_default().trim();
    let question = parts.next().unwrap_or_default().trim();
    if ticket_id.is_empty() || question.is_empty() {
        println!("Usage: /support <ticket-id> <user question>");
        return Ok(());
    }
    let mut tool_arguments = Map::new();
    tool_arguments.insert(
        "ticket_id".to_string(),
        Value::String(ticket_id.to_string()),
    );
    let ticket_context = mcp
        .call_with_arguments("get_ticket_context", tool_arguments)
        .await?;
    let support_context: support::SupportContext =
        serde_json::from_str(&ticket_context).context("MCP returned invalid support context")?;
    let retrieval_query = format!(
        "{question}\n{}\n{}\n{}\n{}",
        support_context.ticket.subject,
        support_context.ticket.description,
        support_context.ticket.metadata,
        support_context.user.travel_preferences.join(" ")
    );
    let chunks = rag::retrieve_support(root, &retrieval_query, 5)?;
    let knowledge_context = rag::render(&chunks);
    let answer = match llm::Llm::from_env() {
        Some(llm) => {
            llm.support_answer(question, &ticket_context, &knowledge_context)
                .await?
        }
        None => format!(
            "Ticket context from MCP:\n{ticket_context}\n\nRelevant product documentation:\n{knowledge_context}\n\nSet LLM_API_KEY or OPENAI_API_KEY for a synthesized support answer."
        ),
    };
    println!("{answer}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_project_and_command() {
        let root = std::env::current_dir().unwrap();
        let arguments = vec![
            "--project".to_string(),
            root.to_string_lossy().to_string(),
            "/help".to_string(),
            "structure".to_string(),
        ];
        let parsed = parse_arguments(&arguments).unwrap();
        assert_eq!(parsed.root, root.canonicalize().unwrap());
        assert_eq!(parsed.command.as_deref(), Some("/help structure"));
        assert!(parsed.support_data.is_none());
        assert!(parsed.web_bind.is_none());
        assert!(parsed.assistant_web_bind.is_none());
        assert!(parsed.github_repository.is_none());
        assert_eq!(parsed.github_reference, "main");
    }

    #[test]
    fn parses_assistant_web_and_github_source() {
        let root = std::env::current_dir().unwrap();
        let arguments = vec![
            "--project".to_string(),
            root.to_string_lossy().to_string(),
            "--github-repo".to_string(),
            "Langepas94/tg-agent".to_string(),
            "--github-ref".to_string(),
            "main".to_string(),
            "--assistant-web".to_string(),
            "127.0.0.1:8082".to_string(),
        ];

        let parsed = parse_arguments(&arguments).unwrap();

        assert_eq!(parsed.root, root.canonicalize().unwrap());
        assert_eq!(
            parsed.github_repository.as_deref(),
            Some("Langepas94/tg-agent")
        );
        assert_eq!(parsed.github_reference, "main");
        assert_eq!(parsed.assistant_web_bind.as_deref(), Some("127.0.0.1:8082"));
    }

    #[test]
    fn parses_support_data_and_command() {
        let root = std::env::current_dir().unwrap();
        let data = root.join("examples/travel-support-data.json");
        let arguments = vec![
            "--project".to_string(),
            root.to_string_lossy().to_string(),
            "--support-data".to_string(),
            data.to_string_lossy().to_string(),
            "/support".to_string(),
            "TICKET-1001".to_string(),
            "Почему не работает авторизация?".to_string(),
        ];

        let parsed = parse_arguments(&arguments).unwrap();

        assert_eq!(parsed.support_data, Some(data.canonicalize().unwrap()));
        assert_eq!(
            parsed.command.as_deref(),
            Some("/support TICKET-1001 Почему не работает авторизация?")
        );
    }

    #[test]
    fn parses_usage_and_report_goals() {
        let WorkGoal::FindUsages(query) =
            parse_work_goal("Найди все места, где используется `ProjectClient`").unwrap()
        else {
            panic!("expected usage goal");
        };
        assert_eq!(query, "ProjectClient");
        assert!(matches!(
            parse_work_goal("Подготовь отчет об изменениях").unwrap(),
            WorkGoal::ChangeReport
        ));
    }

    #[test]
    fn renders_deterministic_change_report() {
        let report = render_change_report(
            "feature/files",
            "README.md\nsrc/main.rs\nsrc/project_mcp.rs\n",
            "# Assistant\n",
            " M src/main.rs\n?? src/file_ops.rs",
            "diff --git a/src/main.rs b/src/main.rs\n+line",
        );

        assert!(report.contains("Project: Assistant"));
        assert!(report.contains("Tracked files inspected: 3"));
        assert!(report.contains("`src/main.rs`"));
        assert!(report.contains("`src/file_ops.rs`"));
        assert_eq!(status_path("M Cargo.lock"), Some("Cargo.lock"));
        assert_eq!(status_path(" M Cargo.toml"), Some("Cargo.toml"));
    }
}
