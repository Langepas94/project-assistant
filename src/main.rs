mod llm;
mod project_mcp;
mod rag;

use anyhow::{Context, Result};
use std::{io::Write, path::PathBuf};

#[tokio::main]
async fn main() -> Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments.first().map(String::as_str) == Some("--mcp-server") {
        let root = arguments
            .get(1)
            .map(PathBuf::from)
            .context("--mcp-server requires a project path")?;
        return project_mcp::serve(root).await;
    }

    let (root, command) = parse_arguments(&arguments)?;
    let mcp = project_mcp::ProjectClient::connect(root.clone()).await?;
    if let Some(command) = command {
        return handle(&root, &mcp, &command).await;
    }

    println!("Project assistant: {}", root.display());
    println!("Use /help <question> or /exit");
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
        if let Err(error) = handle(&root, &mcp, input).await {
            eprintln!("Error: {error:#}");
        }
    }
    Ok(())
}

fn parse_arguments(arguments: &[String]) -> Result<(PathBuf, Option<String>)> {
    let mut root = std::env::current_dir()?;
    let mut command = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        if arguments[index] == "--project" {
            root = arguments
                .get(index + 1)
                .map(PathBuf::from)
                .context("--project requires a path")?;
            index += 2;
        } else {
            command.push(arguments[index].clone());
            index += 1;
        }
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("project does not exist: {}", root.display()))?;
    Ok((root, (!command.is_empty()).then(|| command.join(" "))))
}

async fn handle(
    root: &std::path::Path,
    mcp: &project_mcp::ProjectClient,
    input: &str,
) -> Result<()> {
    let Some(question) = input.strip_prefix("/help") else {
        anyhow::bail!("unknown command; use /help <question>");
    };
    let question = question.trim();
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
        let (parsed_root, command) = parse_arguments(&arguments).unwrap();
        assert_eq!(parsed_root, root.canonicalize().unwrap());
        assert_eq!(command.as_deref(), Some("/help structure"));
    }
}
