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
