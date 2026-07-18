# Development

## Prerequisites

- Rust stable toolchain
- Git available on PATH
- An existing target repository with README and `docs/`
- Optional OpenAI-compatible LLM API key

## Setup

```bash
cp .env.example .env
cargo build
```

The application reads environment variables from the process. It does not load
or persist `.env` by itself.

## Run

```bash
cargo run --release -- --project /path/to/repository
```

One-shot mode:

```bash
cargo run --release -- --project /path/to/repository "/help Где находится API?"
```

Support mode with a JSON CRM substitute:

```bash
cargo run --release -- --project ../tg-agent \
  --support-data examples/travel-support-data.json \
  "/support TICKET-1001 Почему не работает авторизация?"
```

File workflows:

```bash
cargo run --release -- --project . \
  '/work Найди все места, где используется `ProjectClient`'
cargo run --release -- --project . \
  "/work Подготовь отчет об изменениях"
```

The generated report is stored at `.assistant/change-report.md`. Re-running the
same goal against unchanged tracked state is idempotent.

Local browser mode exposes the same file workflows only on a loopback listener:

```bash
cargo run --release -- \
  --project /path/to/repository \
  --github-repo owner/repository \
  --assistant-web 127.0.0.1:8082
```

Usage search reads and analyzes matching files immediately. A change report is
shown as a diff and is written only after the user selects `Apply changes`.
Binding the assistant to `0.0.0.0` disables both `/api/work` operations.

Pull-request review can be run locally with two commit SHAs:

```bash
export LLM_API_KEY=...
export LLM_BASE_URL=<OPENAI_COMPATIBLE_ENDPOINT>
export LLM_MODEL=<MODEL_ID>
cargo run --release -- --project . \
  "/review $(git rev-parse origin/main) $(git rev-parse HEAD)"
```

For the GitHub demonstration, ensure the workflow is already on the default
branch and open any PR. GitHub Models is the default provider; configure the
same three values as Actions secrets only to use another OpenAI-compatible
provider. The AI Review workflow updates one PR comment and uploads
`ai-review.md` as a run artifact. Add `/ai-review` or `/review` as a PR comment
from an owner, member or collaborator to rerun it manually.

The developer web configured for the same repository loads that exact bot
comment through `/api/reviews`. Use the interface's refresh button to verify
that the PR result and deployed view are identical.

The operator web console lives in `web/` and is validated independently:

```bash
cd web
npm ci
npm test
```

## Validation

```bash
cargo fmt --all -- --check
cargo test
cargo build --release
```

When MCP or retrieval changes, run a one-shot command and verify the reported
branch and selected source paths. When file tools change, run both `/work`
scenarios and verify the saved report plus the second-run `No changes` result.

## Adding Documentation

Place product knowledge in `docs/` using Markdown, text, JSON or YAML. Keep
architecture and contracts factual. Put planned work in `docs/roadmap.md` rather
than describing it as implemented.
