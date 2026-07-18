use anyhow::{Context, Result};
use reqwest::{header, Client, Url};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;

use crate::rag::{self, Chunk};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_DOCUMENTS: usize = 200;
const MAX_DOCUMENT_BYTES: usize = 1_000_000;
const MAX_TOTAL_BYTES: usize = 10_000_000;
const REVIEW_MARKER: &str = "<!-- project-assistant-ai-review -->";
const MAX_PULL_REQUESTS: usize = 10;
const MAX_PULL_REQUEST_FILES: usize = 100;
const MAX_REVIEW_DIFF_CHARS: usize = 60_000;
const MAX_REVIEW_CODE_FILES: usize = 12;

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

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PullRequestReview {
    pub number: u64,
    pub title: String,
    pub url: String,
    pub head_sha: String,
    pub updated_at: String,
    pub review: String,
}

pub struct PullRequestEvidence {
    pub base: String,
    pub head: String,
    pub changed_files: String,
    pub diff: String,
    pub documentation: String,
    pub code_context: String,
}

#[derive(Deserialize)]
struct PullRequestResponse {
    number: u64,
    title: String,
    html_url: String,
    head: PullRequestHead,
    base: PullRequestHead,
    changed_files: Option<usize>,
}

#[derive(Deserialize)]
struct PullRequestHead {
    sha: String,
}

#[derive(Deserialize)]
struct PullRequestFile {
    filename: String,
    status: String,
    patch: Option<String>,
    raw_url: Option<String>,
}

#[derive(Deserialize)]
struct IssueCommentResponse {
    body: Option<String>,
    updated_at: String,
    user: IssueCommentUser,
}

#[derive(Deserialize)]
struct IssueCommentUser {
    #[serde(rename = "type")]
    kind: String,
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

    pub async fn reviews(&self, limit: usize) -> Result<Vec<PullRequestReview>> {
        let limit = limit.min(MAX_PULL_REQUESTS);
        let url = format!(
            "https://api.github.com/repos/{}/pulls?state=open&sort=updated&direction=desc&per_page={limit}",
            self.repository
        );
        let pulls: Vec<PullRequestResponse> = self
            .request(&url)
            .send()
            .await
            .context("GitHub pull request request failed")?
            .error_for_status()
            .context("GitHub pull request request returned an error")?
            .json()
            .await
            .context("GitHub pull request response is invalid")?;
        let mut reviews = Vec::new();
        for pull in pulls {
            let url = format!(
                "https://api.github.com/repos/{}/issues/{}/comments?per_page=100",
                self.repository, pull.number
            );
            let comments: Vec<IssueCommentResponse> = self
                .request(&url)
                .send()
                .await
                .with_context(|| format!("GitHub comments request failed: #{}", pull.number))?
                .error_for_status()
                .with_context(|| {
                    format!(
                        "GitHub comments request returned an error: #{}",
                        pull.number
                    )
                })?
                .json()
                .await
                .with_context(|| {
                    format!("GitHub comments response is invalid: #{}", pull.number)
                })?;
            let latest = comments
                .into_iter()
                .filter(|comment| comment.user.kind == "Bot")
                .filter_map(|comment| {
                    parse_review_comment(comment.body.as_deref()?)
                        .map(|review| (comment.updated_at, review))
                })
                .max_by(|left, right| left.0.cmp(&right.0));
            if let Some((updated_at, review)) = latest {
                reviews.push(PullRequestReview {
                    number: pull.number,
                    title: pull.title,
                    url: pull.html_url,
                    head_sha: pull.head.sha,
                    updated_at,
                    review,
                });
            }
        }
        Ok(reviews)
    }

    pub async fn pull_request_evidence(&self, number: u64) -> Result<PullRequestEvidence> {
        if number == 0 {
            anyhow::bail!("pull request number must be positive");
        }
        let pull_url = format!(
            "https://api.github.com/repos/{}/pulls/{number}",
            self.repository
        );
        let pull: PullRequestResponse = self
            .request(&pull_url)
            .send()
            .await
            .context("GitHub pull request request failed")?
            .error_for_status()
            .context("GitHub pull request request returned an error")?
            .json()
            .await
            .context("GitHub pull request response is invalid")?;
        if pull.changed_files.unwrap_or(0) > MAX_PULL_REQUEST_FILES {
            anyhow::bail!("pull request changes more than {MAX_PULL_REQUEST_FILES} files");
        }
        let files_url = format!("{pull_url}/files?per_page={MAX_PULL_REQUEST_FILES}");
        let files: Vec<PullRequestFile> = self
            .request(&files_url)
            .send()
            .await
            .context("GitHub pull request files request failed")?
            .error_for_status()
            .context("GitHub pull request files request returned an error")?
            .json()
            .await
            .context("GitHub pull request files response is invalid")?;
        let diff = self
            .request(&pull_url)
            .header(header::ACCEPT, "application/vnd.github.v3.diff")
            .send()
            .await
            .context("GitHub pull request diff request failed")?
            .error_for_status()
            .context("GitHub pull request diff request returned an error")?
            .text()
            .await
            .context("GitHub pull request diff response is invalid")?
            .chars()
            .take(MAX_REVIEW_DIFF_CHARS)
            .collect::<String>();
        if files.is_empty() || diff.trim().is_empty() {
            anyhow::bail!("pull request has no reviewable changes");
        }
        let changed_files = files
            .iter()
            .map(|file| file.filename.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let patch_context = files
            .iter()
            .filter_map(|file| file.patch.as_deref())
            .collect::<Vec<_>>()
            .join("\n");
        let retrieval_query = format!(
            "code review architecture safety errors tests {changed_files} {}",
            patch_context.chars().take(12_000).collect::<String>()
        );
        let documentation = rag::render(&rag::rank_chunks(
            self.load_chunks(&pull.head.sha).await?,
            &retrieval_query,
            5,
        ));
        let mut code_documents = Vec::new();
        for file in files
            .iter()
            .filter(|file| file.status != "removed")
            .take(MAX_REVIEW_CODE_FILES)
        {
            let Some(raw_url) = file.raw_url.as_deref() else {
                continue;
            };
            let Some(url) = validated_raw_url(raw_url) else {
                continue;
            };
            let response = self.request(url.as_str()).send().await;
            let Ok(response) = response else {
                continue;
            };
            let Ok(response) = response.error_for_status() else {
                continue;
            };
            let Ok(bytes) = response.bytes().await else {
                continue;
            };
            if bytes.len() > MAX_DOCUMENT_BYTES {
                continue;
            }
            let Ok(text) = String::from_utf8(bytes.to_vec()) else {
                continue;
            };
            code_documents.push((file.filename.clone(), text));
        }
        let code_context = rag::render(&rag::retrieve_documents(
            code_documents,
            &retrieval_query,
            6,
        ));
        Ok(PullRequestEvidence {
            base: pull.base.sha,
            head: pull.head.sha,
            changed_files,
            diff,
            documentation,
            code_context,
        })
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

fn parse_review_comment(body: &str) -> Option<String> {
    let content = body.strip_prefix(REVIEW_MARKER)?.trim();
    let content = content
        .strip_prefix("## Automatic AI code review")
        .unwrap_or(content)
        .trim();
    (!content.is_empty()).then(|| content.to_string())
}

fn validated_raw_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https" && url.host_str() == Some("raw.githubusercontent.com")).then_some(url)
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

    #[test]
    fn extracts_review_from_bot_comment_body() {
        let body = format!(
            "{REVIEW_MARKER}\n## Automatic AI code review\n\n## Potential bugs\n\nNo findings"
        );

        let review = parse_review_comment(&body).unwrap();

        assert!(review.starts_with("## Potential bugs"));
        assert!(parse_review_comment("ordinary comment").is_none());
        assert!(parse_review_comment(REVIEW_MARKER).is_none());
    }

    #[test]
    fn accepts_only_github_raw_content_urls() {
        assert!(validated_raw_url("https://raw.githubusercontent.com/a/b/c/src/main.rs").is_some());
        assert!(validated_raw_url("https://example.com/project.rs").is_none());
        assert!(validated_raw_url("http://raw.githubusercontent.com/a/b/c").is_none());
    }
}
