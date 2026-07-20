# VPS Deployment

This document covers the developer assistant only. The independent end-user
support service is built and deployed from `support-assistant/compose.yaml` on
its own port or domain. Its deployment contract is documented in
`support-assistant/README.md`; it does not share a process, binary or public
endpoint with the developer assistant.

The production support service is available at
`https://support.5-129-234-9.sslip.io`. Nginx terminates TLS and proxies only to
the standalone container on `127.0.0.1:8084`.

The developer assistant runs as a separate service and reverse-proxy target.
It is not part of the Telegram bot process.

## Runtime contract

```text
GitHub repository: Langepas94/tg-agent
GitHub reference: main
MCP project path: /opt/tg-agent
Bind address: 0.0.0.0:8083
Model: deepseek-v4-flash
```

Required environment variables:

```text
DEEPSEEK_API_KEY
LLM_BASE_URL
LLM_MODEL=deepseek-v4-flash
```

`GITHUB_TOKEN` is optional for a public repository and recommended when the
deployment needs authenticated GitHub API limits or access to private PR
comments. The token needs read-only repository access; PR comment writes remain
inside GitHub Actions. Secrets and the LLM endpoint stay in server-side
environment files and are never returned to the browser. The repository
contains neither a working endpoint nor a credential.

## Service command

```bash
/usr/local/bin/project-assistant \
  --project /opt/tg-agent \
  --github-repo Langepas94/tg-agent \
  --github-ref main \
  --assistant-web 0.0.0.0:8083
```

`/health` is available for service checks. Public `/api/help` and
`/api/reviews` access is bounded by an in-memory hourly request limit. The
review endpoint returns marker-based bot comments for recent PRs in the configured
GitHub repository. A domain and TLS reverse proxy can replace the direct VPS
port without changing the application command contract.

## Verification

1. Confirm `/health` returns `ok`.
2. Submit `/help Как устроен проект?` through the web interface.
3. Confirm the response contains a GitHub commit SHA and README or `docs/`
   sources.
4. Confirm the reported branch matches `git -C /opt/tg-agent branch
   --show-current`.
5. Confirm the Telegram bot service remains healthy.
6. Open or update a PR and confirm the AI Review workflow creates one bot
   comment.
7. Confirm the same review appears in the web AI-review section.
8. Post `/ai-review` in the PR and confirm both views update.
