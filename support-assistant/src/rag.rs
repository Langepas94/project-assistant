use anyhow::{Context, Result};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const CHUNK_SIZE: usize = 1_800;
const CHUNK_OVERLAP: usize = 240;

#[derive(Clone)]
struct Chunk {
    text: String,
}

#[derive(Clone)]
pub struct Knowledge {
    chunks: Vec<Chunk>,
}

impl Knowledge {
    pub fn load(root: &Path) -> Result<Self> {
        let mut files = Vec::new();
        for name in ["FAQ.md", "FAQ.txt", "README.md"] {
            let path = root.join(name);
            if path.is_file() {
                files.push(path);
            }
        }
        collect(&root.join("docs"), &mut files)?;
        files.sort();
        files.dedup();
        if files.is_empty() {
            anyhow::bail!("FAQ or product documentation was not found");
        }
        let mut chunks = Vec::new();
        for file in files {
            let text = fs::read_to_string(&file)
                .with_context(|| format!("cannot read knowledge file: {}", file.display()))?;
            let source = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            chunks.extend(split(&source, &text));
        }
        Ok(Self { chunks })
    }

    pub fn retrieve(&self, query: &str, limit: usize) -> String {
        let query_terms = terms(query);
        let frequencies = document_frequency(&self.chunks);
        let count = self.chunks.len().max(1) as f64;
        let mut ranked = self
            .chunks
            .iter()
            .enumerate()
            .map(|(order, chunk)| {
                let chunk_terms = term_counts(&terms(&chunk.text));
                let score = query_terms.iter().fold(0.0, |sum, term| {
                    let tf = chunk_terms.get(term).copied().unwrap_or(0) as f64;
                    let df = frequencies.get(term).copied().unwrap_or(0) as f64;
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
            .map(|(_, _, chunk)| format!("PRODUCT GUIDANCE:\n{}", chunk.text.trim()))
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    }
}

fn collect(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !root.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|value| value.starts_with('.'))
        {
            continue;
        }
        if path.is_dir() {
            collect(&path, files)?;
        } else if matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("md" | "txt" | "json" | "yaml" | "yml")
        ) {
            files.push(path);
        }
    }
    Ok(())
}

fn split(_source: &str, text: &str) -> Vec<Chunk> {
    let chars = text.chars().collect::<Vec<_>>();
    if chars.len() <= CHUNK_SIZE {
        return vec![Chunk { text: text.into() }];
    }
    let mut result = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let end = (start + CHUNK_SIZE).min(chars.len());
        result.push(Chunk {
            text: chars[start..end].iter().collect(),
        });
        if end == chars.len() {
            break;
        }
        start = end.saturating_sub(CHUNK_OVERLAP);
    }
    result
}

fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('ё', "е")
        .split(|value: char| !value.is_alphanumeric() && value != '_' && value != '-')
        .filter(|value| value.chars().count() >= 2)
        .map(str::to_string)
        .collect()
}

fn term_counts(values: &[String]) -> HashMap<String, usize> {
    let mut result = HashMap::new();
    for value in values {
        *result.entry(value.clone()).or_insert(0) += 1;
    }
    result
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_relevant_guidance() {
        let knowledge = Knowledge {
            chunks: vec![
                Chunk {
                    text: "Для авторизации повторно введите одноразовый код".into(),
                },
                Chunk {
                    text: "Маршрут можно сохранить в избранное".into(),
                },
            ],
        };

        let result = knowledge.retrieve("Не работает авторизация и код", 1);
        assert!(result.contains("одноразовый код"));
        assert!(!result.contains("Маршрут"));
    }

    #[test]
    fn retrieves_flight_product_scope() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let knowledge = Knowledge::load(&root).unwrap();
        let result =
            knowledge.retrieve("У меня не получается запланировать поездку на самолете", 2);
        assert!(result.contains("не ищет авиарейсы"));
        assert!(!result.contains("старого сообщения"));
    }
}
