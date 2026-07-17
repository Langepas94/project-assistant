use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_READ_CHARS: usize = 100_000;
const MAX_MATCHES: usize = 200;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct WriteResult {
    pub path: String,
    pub changed: bool,
    pub diff: String,
}

pub fn read_file(root: &Path, relative_path: &str) -> Result<String> {
    let path = resolve_project_path(root, relative_path)?;
    verify_no_symlinks(root, &path)?;
    let metadata = fs::metadata(&path)
        .with_context(|| format!("cannot inspect project file: {relative_path}"))?;
    if !metadata.is_file() {
        anyhow::bail!("project path is not a file: {relative_path}");
    }
    if metadata.len() > MAX_FILE_BYTES {
        anyhow::bail!("project file exceeds {MAX_FILE_BYTES} bytes: {relative_path}");
    }
    let content = fs::read_to_string(&path)
        .with_context(|| format!("project file is not valid UTF-8: {relative_path}"))?;
    Ok(content.chars().take(MAX_READ_CHARS).collect())
}

pub fn search_files(root: &Path, query: &str) -> Result<Vec<SearchMatch>> {
    let query = query.trim();
    if query.is_empty() {
        anyhow::bail!("search query cannot be empty");
    }
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort();
    let mut matches = Vec::new();
    for path in files {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .to_string();
        let Ok(content) = read_file(root, &relative) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if line.contains(query) {
                matches.push(SearchMatch {
                    path: relative.clone(),
                    line: index + 1,
                    text: line.trim().chars().take(300).collect(),
                });
                if matches.len() == MAX_MATCHES {
                    return Ok(matches);
                }
            }
        }
    }
    Ok(matches)
}

pub fn write_file(
    root: &Path,
    relative_path: &str,
    content: &str,
    authorized: bool,
) -> Result<WriteResult> {
    if !authorized {
        anyhow::bail!("file write requires explicit task authorization");
    }
    if content.len() as u64 > MAX_FILE_BYTES {
        anyhow::bail!("file content exceeds {MAX_FILE_BYTES} bytes");
    }
    let path = resolve_project_path(root, relative_path)?;
    verify_no_symlinks(root, &path)?;
    let previous = if path.exists() {
        fs::read_to_string(&path)
            .with_context(|| format!("cannot read existing file: {relative_path}"))?
    } else {
        String::new()
    };
    if previous == content {
        return Ok(WriteResult {
            path: relative_path.to_string(),
            changed: false,
            diff: "No changes".to_string(),
        });
    }
    let parent = path
        .parent()
        .context("project file must have a parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("cannot create directory: {}", parent.display()))?;
    let temporary = parent.join(format!(".project-assistant-{}.tmp", std::process::id()));
    fs::write(&temporary, content)
        .with_context(|| format!("cannot write temporary file: {}", temporary.display()))?;
    fs::rename(&temporary, &path)
        .with_context(|| format!("cannot replace project file: {relative_path}"))?;
    Ok(WriteResult {
        path: relative_path.to_string(),
        changed: true,
        diff: render_diff(relative_path, &previous, content),
    })
}

fn resolve_project_path(root: &Path, relative_path: &str) -> Result<PathBuf> {
    let relative = Path::new(relative_path);
    if relative.as_os_str().is_empty() || relative.is_absolute() {
        anyhow::bail!("project path must be relative");
    }
    if relative.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        anyhow::bail!("project path cannot leave the project root");
    }
    Ok(root.join(relative))
}

fn verify_no_symlinks(root: &Path, path: &Path) -> Result<()> {
    let relative = path.strip_prefix(root).context("invalid project path")?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        current.push(component);
        if current.exists() && fs::symlink_metadata(&current)?.file_type().is_symlink() {
            anyhow::bail!(
                "project path contains a symbolic link: {}",
                current.display()
            );
        }
    }
    Ok(())
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(directory)
        .with_context(|| format!("cannot read directory: {}", directory.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            let name = entry.file_name();
            if matches!(
                name.to_str(),
                Some(".git" | ".assistant" | "target" | "node_modules")
            ) {
                continue;
            }
            collect_files(root, &path, files)?;
        } else if file_type.is_file() && entry.metadata()?.len() <= MAX_FILE_BYTES {
            files.push(path);
        }
    }
    Ok(())
}

fn render_diff(path: &str, before: &str, after: &str) -> String {
    let removed = before
        .lines()
        .map(|line| format!("-{line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let added = after
        .lines()
        .map(|line| format!("+{line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("--- a/{path}\n+++ b/{path}\n{removed}\n{added}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "project-assistant-files-{name}-{}",
            std::process::id()
        ))
    }

    #[test]
    fn searches_across_multiple_files() {
        let root = fixture("search");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/one.rs"), "ProjectClient::connect();\n").unwrap();
        fs::write(root.join("src/two.rs"), "let client: ProjectClient;\n").unwrap();
        fs::write(root.join("README.md"), "ProjectClient is local\n").unwrap();

        let result = search_files(&root, "ProjectClient").unwrap();

        assert_eq!(result.len(), 3);
        assert_eq!(result[0].path, "README.md");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn writes_idempotently_and_returns_diff() {
        let root = fixture("write");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let first = write_file(&root, ".assistant/report.md", "# Report\n", true).unwrap();
        let second = write_file(&root, ".assistant/report.md", "# Report\n", true).unwrap();

        assert!(first.changed);
        assert!(first.diff.contains("+# Report"));
        assert!(!second.changed);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_unauthorized_and_escaping_writes() {
        let root = fixture("reject");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        assert!(write_file(&root, "report.md", "data", false).is_err());
        assert!(write_file(&root, "../report.md", "data", true).is_err());
        let _ = fs::remove_dir_all(root);
    }
}
