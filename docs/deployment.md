# VPS Deployment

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
deployment needs authenticated GitHub API limits. Secrets and the LLM endpoint
stay in server-side environment files and are never returned to the browser.
The repository contains neither a working endpoint nor a credential.

## Service command

```bash
/usr/local/bin/project-assistant \
  --project /opt/tg-agent \
  --github-repo Langepas94/tg-agent \
  --github-ref main \
  --assistant-web 0.0.0.0:8083
```

`/health` is available for service checks. Public `/api/help` access is bounded
by an in-memory hourly request limit and a concurrency limit. A domain and TLS
reverse proxy can replace the direct VPS port without changing the application
command contract.

## Verification

1. Confirm `/health` returns `ok`.
2. Submit `/help Как устроен проект?` through the web interface.
3. Confirm the response contains a GitHub commit SHA and README or `docs/`
   sources.
4. Confirm the reported branch matches `git -C /opt/tg-agent branch
   --show-current`.
5. Confirm the Telegram bot service remains healthy.
