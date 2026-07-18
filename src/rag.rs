use anyhow::{Context, Result};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const CHUNK_SIZE: usize = 1_800;
const CHUNK_OVERLAP: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chunk {
    pub source: String,
    pub text: String,
}

pub fn retrieve(root: &Path, query: &str, limit: usize) -> Result<Vec<Chunk>> {
    Ok(rank_chunks(load(root)?, query, limit))
}

pub fn retrieve_support(root: &Path, query: &str, limit: usize) -> Result<Vec<Chunk>> {
    let chunks = load(root)?;
    let (user_docs, secondary_docs): (Vec<_>, Vec<_>) = chunks
        .into_iter()
        .partition(|chunk| chunk.source.starts_with("docs/user/"));
    let mut result = rank_chunks(user_docs, query, limit);
    if result.len() < limit {
        result.extend(rank_chunks(secondary_docs, query, limit - result.len()));
    }
    Ok(result)
}

pub fn retrieve_documents(
    documents: Vec<(String, String)>,
    query: &str,
    limit: usize,
) -> Vec<Chunk> {
    rank_chunks(chunks_from_documents(documents), query, limit)
}

pub(crate) fn rank_chunks(chunks: Vec<Chunk>, query: &str, limit: usize) -> Vec<Chunk> {
    let query_terms = expanded_query_terms(query);
    let document_frequency = document_frequency(&chunks);
    let count = chunks.len().max(1) as f64;
    let mut ranked = chunks
        .into_iter()
        .enumerate()
        .map(|(order, chunk)| {
            let frequencies = frequencies(&terms(&chunk.text));
            let score = query_terms.iter().fold(0.0, |sum, term| {
                let tf = frequencies.get(term).copied().unwrap_or(0) as f64;
                let df = document_frequency.get(term).copied().unwrap_or(0) as f64;
                sum + tf * ((count + 1.0) / (df + 1.0)).ln_1p()
            });
            (score, order, chunk)
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
    });
    ranked
        .into_iter()
        .filter(|(score, _, _)| *score > 0.0)
        .take(limit)
        .map(|(_, _, chunk)| chunk)
        .collect()
}

pub(crate) fn chunks_from_documents(documents: Vec<(String, String)>) -> Vec<Chunk> {
    documents
        .into_iter()
        .flat_map(|(source, text)| split(&source, &text))
        .collect()
}

pub fn render(chunks: &[Chunk]) -> String {
    chunks
        .iter()
        .map(|chunk| format!("SOURCE: {}\n{}", chunk.source, chunk.text.trim()))
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}

fn load(root: &Path) -> Result<Vec<Chunk>> {
    let mut files = Vec::new();
    for name in ["README.md", "README", "readme.md"] {
        let path = root.join(name);
        if path.is_file() {
            files.push(path);
            break;
        }
    }
    collect_docs(&root.join("docs"), &mut files)?;
    if files.is_empty() {
        anyhow::bail!("README and docs were not found in {}", root.display());
    }
    files.sort();
    let mut chunks = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .with_context(|| format!("failed to read {}", file.display()))?;
        let source = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        chunks.extend(split(&source, &text));
    }
    Ok(chunks)
}

fn collect_docs(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(root).with_context(|| format!("failed to read {}", root.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect_docs(&path, files)?;
        } else if matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("md" | "txt" | "json" | "yaml" | "yml")
        ) {
            files.push(path);
        }
    }
    Ok(())
}

fn split(source: &str, text: &str) -> Vec<Chunk> {
    let chars = text.chars().collect::<Vec<_>>();
    if chars.len() <= CHUNK_SIZE {
        return vec![Chunk {
            source: source.to_string(),
            text: text.to_string(),
        }];
    }
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + CHUNK_SIZE).min(chars.len());
        if end < chars.len() {
            if let Some(offset) = chars[start..end].iter().rposition(|value| *value == '\n') {
                end = start + offset + 1;
            }
        }
        chunks.push(Chunk {
            source: source.to_string(),
            text: chars[start..end].iter().collect(),
        });
        if end == chars.len() {
            break;
        }
        let overlap_start = end.saturating_sub(CHUNK_OVERLAP).max(start + 1);
        start = chars[overlap_start..end]
            .iter()
            .position(|value| *value == '\n')
            .map(|offset| overlap_start + offset + 1)
            .unwrap_or(end);
    }
    chunks
}

fn document_frequency(chunks: &[Chunk]) -> HashMap<String, usize> {
    let mut result = HashMap::new();
    for chunk in chunks {
        for term in terms(&chunk.text).into_iter().collect::<HashSet<_>>() {
            *result.entry(term).or_insert(0) += 1;
        }
    }
    result
}

fn frequencies(values: &[String]) -> HashMap<String, usize> {
    let mut result = HashMap::new();
    for value in values {
        *result.entry(value.clone()).or_insert(0) += 1;
    }
    result
}

fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|value: char| !value.is_alphanumeric() && value != '_' && value != '-')
        .filter(|value| value.chars().count() >= 2)
        .map(str::to_string)
        .collect()
}

fn expanded_query_terms(text: &str) -> Vec<String> {
    let mut result = terms(text);
    let lower = text.to_lowercase();
    for (needle, additions) in [
        ("проект", &["project"][..]),
        ("структур", &["structure", "architecture"]),
        ("устро", &["structure", "architecture"]),
        ("архитектур", &["architecture"]),
        ("ветк", &["branch", "git"]),
        ("файл", &["file", "files"]),
        ("документ", &["documentation", "docs", "readme"]),
        ("реализ", &["implementation", "implemented"]),
        ("команд", &["command", "commands"]),
        (
            "авториза",
            &["auth", "authentication", "password", "/start"],
        ),
        ("парол", &["password", "bot_password", "/start"]),
        ("маршрут", &["route", "trip", "planning"]),
        ("поезд", &["travel", "trip"]),
        ("погод", &["weather"]),
    ] {
        if lower.contains(needle) {
            result.extend(additions.iter().map(|value| value.to_string()));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrieves_readme_and_docs() {
        let root =
            std::env::temp_dir().join(format!("project-assistant-rag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("docs")).unwrap();
        fs::write(root.join("README.md"), "A mobile application").unwrap();
        fs::write(
            root.join("docs/architecture.md"),
            "Project structure uses clean architecture",
        )
        .unwrap();
        let result = retrieve(&root, "Как устроена структура проекта?", 1).unwrap();
        assert_eq!(result[0].source, "docs/architecture.md");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn renders_source_names() {
        let output = render(&[Chunk {
            source: "README.md".to_string(),
            text: "Overview".to_string(),
        }]);
        assert!(output.contains("SOURCE: README.md"));
    }

    #[test]
    fn omits_documents_without_matching_terms() {
        let root = std::env::temp_dir().join(format!(
            "project-assistant-empty-rag-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("README.md"), "Weather and outdoor routes").unwrap();

        let result = retrieve(&root, "database migrations", 5).unwrap();

        assert!(result.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn support_prioritizes_user_documentation() {
        let root = std::env::temp_dir().join(format!(
            "project-assistant-support-rag-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("docs/user")).unwrap();
        fs::write(
            root.join("docs/user/access.md"),
            "Авторизация пользователя: отправьте /start с паролем владельца.",
        )
        .unwrap();
        fs::write(
            root.join("docs/troubleshooting.md"),
            "Авторизация: техническая диагностика BOT_PASSWORD.",
        )
        .unwrap();

        let result = retrieve_support(&root, "Почему не работает авторизация?", 5).unwrap();

        assert_eq!(result[0].source, "docs/user/access.md");
        assert!(result
            .iter()
            .any(|chunk| chunk.source == "docs/troubleshooting.md"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn retrieves_relevant_changed_code() {
        let documents = vec![
            (
                "src/auth.rs".to_string(),
                "fn validate_password(password: &str) -> bool".to_string(),
            ),
            (
                "src/weather.rs".to_string(),
                "fn load_forecast(city: &str)".to_string(),
            ),
        ];

        let result = retrieve_documents(documents, "password validation", 1);

        assert_eq!(result[0].source, "src/auth.rs");
    }
}
