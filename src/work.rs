use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use crate::{
    file_ops::{SearchMatch, WritePreview, WriteResult},
    project_mcp::ProjectClient,
};

const REPORT_PATH: &str = ".assistant/change-report.md";
const MAX_ANALYZED_FILES: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkGoal {
    FindUsages(String),
    ChangeReport,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct FileAnalysis {
    pub path: String,
    pub matches: usize,
    pub lines: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SearchWork {
    pub kind: &'static str,
    pub query: String,
    pub summary: String,
    pub tools: Vec<&'static str>,
    pub files_read: Vec<String>,
    pub analysis: Vec<FileAnalysis>,
    pub matches: Vec<SearchMatch>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ChangePlan {
    pub kind: &'static str,
    pub summary: String,
    pub tools: Vec<&'static str>,
    pub files_read: Vec<String>,
    pub path: String,
    pub changed: bool,
    pub diff: String,
    pub expected_hash: String,
    #[serde(skip_serializing)]
    pub content: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PreparedWork {
    Search(SearchWork),
    ChangePlan(ChangePlan),
}

pub fn parse_goal(goal: &str) -> Result<WorkGoal> {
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

pub async fn prepare(mcp: &ProjectClient, goal: &str) -> Result<PreparedWork> {
    match parse_goal(goal)? {
        WorkGoal::FindUsages(query) => prepare_search(mcp, query).await,
        WorkGoal::ChangeReport => prepare_change_report(mcp).await,
    }
}

pub async fn apply(mcp: &ProjectClient, plan: &ChangePlan) -> Result<WriteResult> {
    let mut arguments = Map::new();
    arguments.insert("path".to_string(), Value::String(plan.path.clone()));
    arguments.insert("content".to_string(), Value::String(plan.content.clone()));
    arguments.insert("authorized".to_string(), Value::Bool(true));
    arguments.insert(
        "expected_hash".to_string(),
        Value::String(plan.expected_hash.clone()),
    );
    let output = mcp.call_with_arguments("write_file", arguments).await?;
    serde_json::from_str(&output).context("MCP returned invalid write result")
}

async fn prepare_search(mcp: &ProjectClient, query: String) -> Result<PreparedWork> {
    let mut arguments = Map::new();
    arguments.insert("query".to_string(), Value::String(query.clone()));
    let output = mcp.call_with_arguments("search_files", arguments).await?;
    let matches: Vec<SearchMatch> =
        serde_json::from_str(&output).context("MCP returned invalid search results")?;
    let mut counts = BTreeMap::new();
    for item in &matches {
        *counts.entry(item.path.clone()).or_insert(0_usize) += 1;
    }
    let mut analysis = Vec::new();
    for (path, match_count) in counts.iter().take(MAX_ANALYZED_FILES) {
        let content = read_file(mcp, path).await?;
        analysis.push(FileAnalysis {
            path: path.clone(),
            matches: *match_count,
            lines: content.lines().count(),
        });
    }
    let files_read = analysis
        .iter()
        .map(|item| item.path.clone())
        .collect::<Vec<_>>();
    let summary = format!(
        "Found {} matches across {} files; read and analyzed {} files",
        matches.len(),
        counts.len(),
        files_read.len()
    );
    Ok(PreparedWork::Search(SearchWork {
        kind: "usage_search",
        query,
        summary,
        tools: vec!["search_files", "read_file"],
        files_read,
        analysis,
        matches,
    }))
}

async fn prepare_change_report(mcp: &ProjectClient) -> Result<PreparedWork> {
    let branch = mcp.call("git_branch").await?;
    let files = mcp.call("list_files").await?;
    let status = mcp.call("git_status").await?;
    let diff = mcp.call("git_diff").await?;
    let readme = read_optional_file(mcp, "README.md").await;
    let report = render_change_report(&branch, &files, &readme, &status, &diff);
    let mut arguments = Map::new();
    arguments.insert("path".to_string(), Value::String(REPORT_PATH.to_string()));
    arguments.insert("content".to_string(), Value::String(report.clone()));
    let output = mcp.call_with_arguments("preview_write", arguments).await?;
    let preview: WritePreview =
        serde_json::from_str(&output).context("MCP returned invalid write preview")?;
    Ok(PreparedWork::ChangePlan(ChangePlan {
        kind: "change_report",
        summary: if preview.changed {
            format!("Prepared a reproducible change report for {}", preview.path)
        } else {
            format!("{} is already up to date", preview.path)
        },
        tools: vec![
            "git_branch",
            "list_files",
            "git_status",
            "git_diff",
            "read_file",
            "preview_write",
        ],
        files_read: vec!["README.md".to_string()],
        path: preview.path,
        changed: preview.changed,
        diff: preview.diff,
        expected_hash: preview.expected_hash,
        content: report,
    }))
}

async fn read_file(mcp: &ProjectClient, path: &str) -> Result<String> {
    let mut arguments = Map::new();
    arguments.insert("path".to_string(), Value::String(path.to_string()));
    mcp.call_with_arguments("read_file", arguments).await
}

async fn read_optional_file(mcp: &ProjectClient, path: &str) -> String {
    read_file(mcp, path).await.unwrap_or_default()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_goals() {
        assert_eq!(
            parse_goal("Найди все места, где используется `ProjectClient`").unwrap(),
            WorkGoal::FindUsages("ProjectClient".to_string())
        );
        assert_eq!(
            parse_goal("Подготовь отчет об изменениях").unwrap(),
            WorkGoal::ChangeReport
        );
        assert!(parse_goal("Исправь весь проект").is_err());
    }

    #[test]
    fn report_is_deterministic() {
        let first = render_change_report(
            "main",
            "README.md\nsrc/main.rs\n",
            "# Demo\n",
            " M src/main.rs",
            "diff --git a/src/main.rs b/src/main.rs\n",
        );
        let second = render_change_report(
            "main",
            "README.md\nsrc/main.rs\n",
            "# Demo\n",
            " M src/main.rs",
            "diff --git a/src/main.rs b/src/main.rs\n",
        );
        assert_eq!(first, second);
        assert!(first.contains("- `src/main.rs`"));
        assert_eq!(status_path("M Cargo.lock"), Some("Cargo.lock"));
        assert_eq!(status_path(" M Cargo.toml"), Some("Cargo.toml"));
    }
}
