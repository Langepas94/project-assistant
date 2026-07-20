use anyhow::Result;

#[cfg(target_os = "macos")]
use anyhow::Context;
#[cfg(target_os = "macos")]
use std::{path::PathBuf, process::Stdio, time::Duration};
#[cfg(target_os = "macos")]
use tokio::{net::TcpListener, process::Command, time::timeout};

#[cfg(target_os = "macos")]
const PROCESS_TIMEOUT: Duration = Duration::from_secs(120);

pub async fn run() -> Result<()> {
    match run_desktop().await {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = show_error(&format!("{error:#}")).await;
            Err(error)
        }
    }
}

#[cfg(target_os = "macos")]
async fn run_desktop() -> Result<()> {
    let Some(root) = choose_project().await? else {
        return Ok(());
    };
    let root = root
        .canonicalize()
        .with_context(|| format!("Не удалось открыть проект {}", root.display()))?;
    let repository = discover_github_repository(&root).await;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Не удалось запустить локальный веб-интерфейс")?;
    let address = listener.local_addr()?;
    let url = format!("http://{address}");
    open_browser(&url).await?;
    crate::web_help::serve_listener(root, repository, "main".to_string(), listener).await
}

#[cfg(not(target_os = "macos"))]
async fn run_desktop() -> Result<()> {
    anyhow::bail!("Desktop-режим сейчас поддерживается только на macOS")
}

#[cfg(target_os = "macos")]
async fn choose_project() -> Result<Option<PathBuf>> {
    let script = "try\nPOSIX path of (choose folder with prompt \"Выберите папку проекта\")\non error number -128\nreturn \"\"\nend try";
    let output = run_process("osascript", &["-e", script]).await?;
    if !output.status.success() {
        anyhow::bail!("Не удалось открыть выбор папки")
    }
    let path = String::from_utf8(output.stdout)?.trim().to_string();
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

#[cfg(target_os = "macos")]
async fn discover_github_repository(root: &std::path::Path) -> Option<String> {
    let output = timeout(
        Duration::from_secs(10),
        Command::new("git")
            .args(["remote", "get-url", "origin"])
            .current_dir(root)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_github_repository(String::from_utf8(output.stdout).ok()?.trim())
}

fn parse_github_repository(remote: &str) -> Option<String> {
    let remote = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    let path = if let Some(path) = remote.strip_prefix("git@github.com:") {
        path
    } else if let Some(path) = remote.strip_prefix("ssh://git@github.com/") {
        path
    } else if let Some(path) = remote.strip_prefix("https://github.com/") {
        path
    } else {
        remote.strip_prefix("http://github.com/")?
    };
    let mut parts = path.split('/');
    let owner = parts.next()?;
    let repository = parts.next()?;
    if owner.is_empty() || repository.is_empty() || parts.next().is_some() {
        return None;
    }
    Some(format!("{owner}/{repository}"))
}

#[cfg(target_os = "macos")]
async fn open_browser(url: &str) -> Result<()> {
    let output = run_process("open", &[url]).await?;
    if output.status.success() {
        Ok(())
    } else {
        anyhow::bail!("Не удалось открыть веб-интерфейс")
    }
}

#[cfg(target_os = "macos")]
async fn show_error(message: &str) -> Result<()> {
    let escaped = message.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display dialog \"{}\" with title \"Project Assistant\" buttons {{\"OK\"}} default button \"OK\" with icon stop",
        escaped
    );
    let _ = run_process("osascript", &["-e", &script]).await?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
async fn show_error(_message: &str) -> Result<()> {
    Ok(())
}

#[cfg(target_os = "macos")]
async fn run_process(program: &str, arguments: &[&str]) -> Result<std::process::Output> {
    timeout(
        PROCESS_TIMEOUT,
        Command::new(program)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output(),
    )
    .await
    .with_context(|| format!("Команда {program} не завершилась вовремя"))?
    .with_context(|| format!("Не удалось запустить {program}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_github_remotes() {
        assert_eq!(
            parse_github_repository("git@github.com:Langepas94/project-assistant.git"),
            Some("Langepas94/project-assistant".to_string())
        );
        assert_eq!(
            parse_github_repository("https://github.com/Langepas94/project-assistant.git"),
            Some("Langepas94/project-assistant".to_string())
        );
        assert_eq!(
            parse_github_repository("ssh://git@github.com/Langepas94/project-assistant"),
            Some("Langepas94/project-assistant".to_string())
        );
    }

    #[test]
    fn rejects_non_github_and_malformed_remotes() {
        assert_eq!(
            parse_github_repository("git@gitlab.com:owner/repo.git"),
            None
        );
        assert_eq!(parse_github_repository("https://github.com/owner"), None);
        assert_eq!(
            parse_github_repository("https://github.com/owner/repo/extra"),
            None
        );
    }
}
