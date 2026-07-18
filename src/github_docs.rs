use anyhow::{Context, Result};
use reqwest::{Client, Url};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;

use crate::rag::{self, Chunk};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_DOCUMENTS: usize = 200;
const MAX_DOCUMENT_BYTES: usize = 1_000_000;
const MAX_TOTAL_BYTES: usize = 10_000_000;

#[derive(Clone)]
pub struct GitHubDocs {
    client: Client,
    repository: String,
    reference: String,
    token: Option<String>,
    cache: Arc<RwLock<Option<CachedDocs>>>,
}

#[derive(Clone)]
struct CachedDocs {
    sha: String,
    chunks: Vec<Chunk>,
}

#[derive(Deserialize)]
struct CommitResponse {
    sha: String,
}

#[derive(Deserialize)]
struct TreeResponse {
    tree: Vec<TreeEntry>,
    truncated: bool,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<usize>,
}

impl GitHubDocs {
    pub fn new(repository: String, reference: String) -> Result<Self> {
        validate_repository(&repository)?;
        validate_reference(&reference)?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(REQUEST_TIMEOUT)
            .user_agent("project-assistant/0.1")
            .build()
            .context("cannot create GitHub client")?;
        Ok(Self {
            client,
            repository,
            reference,
            token: std::env::var("GITHUB_TOKEN").ok(),
            cache: Arc::new(RwLock::new(None)),
        })
    }

    pub async fn retrieve(&self, query: &str, limit: usize) -> Result<(String, Vec<Chunk>)> {
        let sha = self.latest_sha().await?;
        if let Some(cached) = self.cache.read().await.as_ref() {
            if cached.sha == sha {
                return Ok((sha, rag::rank_chunks(cached.chunks.clone(), query, limit)));
            }
        }
        let chunks = self.load_chunks(&sha).await?;
        let result = rag::rank_chunks(chunks.clone(), query, limit);
        *self.cache.write().await = Some(CachedDocs {
            sha: sha.clone(),
            chunks,
        });
        Ok((sha, result))
    }

    async fn latest_sha(&self) -> Result<String> {
        let url = format!(
            "https://api.github.com/repos/{}/commits/{}",
            self.repository, self.reference
        );
        let response: CommitResponse = self
            .request(&url)
            .send()
            .await
            .context("GitHub commit request failed")?
            .error_for_status()
            .context("GitHub commit request returned an error")?
            .json()
            .await
            .context("GitHub commit response is invalid")?;
        Ok(response.sha)
    }

    async fn load_chunks(&self, sha: &str) -> Result<Vec<Chunk>> {
        let url = format!(
            "https://api.github.com/repos/{}/git/trees/{sha}?recursive=1",
            self.repository
        );
        let tree: TreeResponse = self
            .request(&url)
            .send()
            .await
            .context("GitHub tree request failed")?
            .error_for_status()
            .context("GitHub tree request returned an error")?
            .json()
            .await
            .context("GitHub tree response is invalid")?;
        if tree.truncated {
            anyhow::bail!("GitHub repository tree is truncated");
        }
        let mut entries = tree
            .tree
            .into_iter()
            .filter(|entry| entry.kind == "blob" && is_document_path(&entry.path))
            .filter(|entry| entry.size.unwrap_or(0) <= MAX_DOCUMENT_BYTES)
            .collect::<Vec<_>>();
        entries.sort_by(|left, right| left.path.cmp(&right.path));
        if entries.is_empty() {
            anyhow::bail!("README and docs were not found in GitHub repository");
        }
        if entries.len() > MAX_DOCUMENTS {
            anyhow::bail!("GitHub documentation contains too many files");
        }
        let mut documents = Vec::with_capacity(entries.len());
        let mut total_bytes = 0;
        for entry in entries {
            let url = raw_url(&self.repository, sha, &entry.path)?;
            let bytes = self
                .request(url.as_str())
                .send()
                .await
                .with_context(|| format!("GitHub document request failed: {}", entry.path))?
                .error_for_status()
                .with_context(|| {
                    format!("GitHub document request returned an error: {}", entry.path)
                })?
                .bytes()
                .await
                .with_context(|| format!("GitHub document response is invalid: {}", entry.path))?;
            if bytes.len() > MAX_DOCUMENT_BYTES {
                anyhow::bail!("GitHub document is too large: {}", entry.path);
            }
            total_bytes += bytes.len();
            if total_bytes > MAX_TOTAL_BYTES {
                anyhow::bail!("GitHub documentation is too large");
            }
            let text = String::from_utf8(bytes.to_vec())
                .with_context(|| format!("GitHub document is not UTF-8: {}", entry.path))?;
            documents.push((entry.path, text));
        }
        Ok(rag::chunks_from_documents(documents))
    }

    fn request(&self, url: &str) -> reqwest::RequestBuilder {
        let request = self.client.get(url);
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }
}

fn validate_repository(value: &str) -> Result<()> {
    let parts = value.split('/').collect::<Vec<_>>();
    if parts.len() != 2 || parts.iter().any(|part| !valid_component(part)) {
        anyhow::bail!("GitHub repository must use owner/name format");
    }
    Ok(())
}

fn validate_reference(value: &str) -> Result<()> {
    if value.is_empty()
        || value.starts_with('/')
        || value.ends_with('/')
        || value.split('/').any(|part| !valid_component(part))
    {
        anyhow::bail!("GitHub reference is invalid");
    }
    Ok(())
}

fn valid_component(value: &str) -> bool {
    !value.is_empty()
        && !matches!(value, "." | "..")
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

fn is_document_path(path: &str) -> bool {
    if matches!(path, "README" | "README.md" | "readme.md") {
        return true;
    }
    if !path.starts_with("docs/") {
        return false;
    }
    matches!(
        path.rsplit_once('.').map(|(_, extension)| extension),
        Some("md" | "txt" | "json" | "yaml" | "yml")
    )
}

fn raw_url(repository: &str, sha: &str, path: &str) -> Result<Url> {
    let mut url = Url::parse("https://raw.githubusercontent.com")?;
    let mut segments = url
        .path_segments_mut()
        .map_err(|_| anyhow::anyhow!("cannot build GitHub document URL"))?;
    for segment in repository
        .split('/')
        .chain(std::iter::once(sha))
        .chain(path.split('/'))
    {
        segments.push(segment);
    }
    drop(segments);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_readme_docs_and_api_schemas() {
        assert!(is_document_path("README.md"));
        assert!(is_document_path("docs/architecture.md"));
        assert!(is_document_path("docs/openapi.yaml"));
        assert!(is_document_path("docs/schema.json"));
        assert!(!is_document_path("src/main.rs"));
        assert!(!is_document_path("private.json"));
    }

    #[test]
    fn validates_repository_and_reference() {
        assert!(validate_repository("Langepas94/tg-agent").is_ok());
        assert!(validate_repository("https://github.com/a/b").is_err());
        assert!(validate_reference("main").is_ok());
        assert!(validate_reference("release/2026-07").is_ok());
        assert!(validate_reference("../main").is_err());
    }

    #[test]
    fn builds_encoded_raw_url() {
        let url = raw_url("owner/repo", "abc123", "docs/api schema.yaml").unwrap();
        assert_eq!(
            url.as_str(),
            "https://raw.githubusercontent.com/owner/repo/abc123/docs/api%20schema.yaml"
        );
    }
}
