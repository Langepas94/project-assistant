# Developer Assistant

Standalone AI assistant that understands an existing product repository and
supports engineers. It does not run inside the target application and does not
change its runtime behavior.

The end-user support backend is an independent Cargo project under
`support-assistant/`. It has its own protected API, JSON CRM MCP, RAG knowledge
base, runtime configuration and Docker deployment. The Telegram bot sends the
authenticated Telegram user ID with `/support`; MCP resolves that user's active
ticket before the answer is generated. The backend does not require or launch
the developer assistant.

The assistant retrieves context from the target project's `README` and `docs/`,
connects to a project MCP over stdio, answers `/help` questions about
architecture and `/support` questions about the product, and executes bounded
file goals through `/work`. The MCP exposes live git context, scoped file
operations, plus selected users and tickets from a local JSON data source.

Current status: working MVP. The CLI, README/docs retrieval, MCP handshake,
project tools, JSON support context, `/help`, `/support`, two deterministic
file workflows and automatic pull-request review are implemented. A production
CRM adapter, tool registry hardening and production metrics remain future work.

## Run

```bash
export LLM_API_KEY=...
export LLM_BASE_URL=<OPENAI_COMPATIBLE_ENDPOINT>
export LLM_MODEL=<MODEL_ID>

cargo run --release -- --project ../tg-agent
```

Interactive examples:

```text
/help Как устроен проект?
/help Где реализован MCP-клиент?
/work Найди все места, где используется `ProjectClient`
/work Подготовь отчет об изменениях
/exit
```

The first `/work` goal searches all bounded UTF-8 project files and returns
file names, line numbers and matching lines. The second reads the tracked file
list, README and current git diff, then creates or replaces
`.assistant/change-report.md`. It returns the resulting diff and produces no
change when repeated against the same repository state.

Support mode for the travel Telegram agent:

```bash
cargo run --release -- \
  --project ../tg-agent \
  --support-data examples/travel-support-data.json \
  "/support TICKET-1001 Почему не работает авторизация?"
```

The assistant retrieves product knowledge from `../tg-agent/README.md` and its
`docs/`, obtains `TICKET-1001` plus the linked user through MCP, and supplies
both evidence types to the LLM. Support retrieval treats `docs/user/` as the
authoritative user flow and uses the remaining documentation only for
secondary diagnostics. Without an LLM key, it prints the same selected evidence
for inspection.

The private operator web console is available at
`https://tg-travel-support.langepas422769.chatgpt.site`. Its source is under
`web/`. The interface shows the selected ticket and user context, retrieves
relevant product evidence and prepares an actionable support response.

One-shot mode:

```bash
cargo run --release -- --project ../tg-agent "/help Как устроен проект?"
```

Without an LLM key, the command still verifies MCP and prints the current
branch with the retrieved source chunks.

## Automatic pull-request review

`.github/workflows/ai-review.yml` runs automatically for every new and updated
pull request. The trusted reviewer is built from `main`; pull-request code,
diff and documentation are fetched as data through the GitHub API and are never
checked out or executed. The workflow passes the PR to `/review-github`, ranks
relevant README/docs and changed-code chunks, and
publishes one updated Markdown comment with these sections:

- Potential bugs
- Architecture issues
- Recommendations

By default the workflow uses GitHub Models with its scoped workflow token.
Optional repository Actions secrets `LLM_API_KEY`, `LLM_BASE_URL` and
`LLM_MODEL` switch it to another OpenAI-compatible provider. The workflow must
first be present on the repository's default branch. A repository owner, member
or collaborator can request the same review again by posting `/ai-review` or
`/review` as a PR comment.

The deployed developer interface reads the same marker-based bot comments from
the repository configured with `--github-repo` and shows them in its AI-review
section. GitHub is the single source of truth; the web interface does not keep
a separate copy of a review.

The same review can be inspected locally:

```bash
cargo run --release -- --project /path/to/repository \
  "/review <base-commit-sha> <head-commit-sha>"
```

## Developer assistant web

The deployed developer interface accepts `/help <question>`, retrieves the
latest `README` and `docs/` evidence from GitHub, obtains live git context from
the target project through MCP and asks DeepSeek V4 Flash to produce a sourced
answer.

```bash
export DEEPSEEK_API_KEY=...
export LLM_BASE_URL=<OPENAI_COMPATIBLE_ENDPOINT>
export LLM_MODEL=deepseek-v4-flash

cargo run --release -- \
  --project ../tg-agent \
  --github-repo Langepas94/tg-agent \
  --github-ref main \
  --assistant-web 127.0.0.1:8082
```

The API key, endpoint and model are mandatory runtime configuration. The
repository and compiled binary contain no working LLM endpoint or credential.

For every `/help` request the assistant checks the current GitHub commit for
the configured reference. Documentation chunks are reused only while that
commit SHA remains unchanged. The MCP process remains connected to the live
project path supplied through `--project`, so the documentation revision and
the deployed git branch are reported as separate evidence.

## RAG sources

- `README`, `README.md`, or `readme.md` in the target project root
- Recursive `.md`, `.txt`, `.json`, `.yaml`, and `.yml` files under `docs/`

Documents are split into overlapping chunks and ranked locally for each query.
Assistant web mode obtains the same source set from the configured GitHub
repository: the root README plus recursive `.md`, `.txt`, `.json`, `.yaml` and
`.yml` files under `docs/`. This includes OpenAPI descriptions and data schemas
stored under `docs/`.
For `/support`, ticket fields are included in the retrieval query so FAQ and
documentation ranking reflects the actual failure. Matching `docs/user/`
chunks are returned first; technical sources fill only the remaining result
slots. The selected chunks and only the relevant ticket/user context are passed
to the LLM.

## Documentation

- `AGENTS.md` — operating rules for neural-network coding agents
- `docs/product-requirements.md` — product scope and acceptance criteria
- `docs/architecture.md` — current and target architecture
- `docs/safety.md` — Human-in-the-Loop and tool risk policy
- `docs/evaluation.md` — testing and AI quality metrics
- `docs/development.md` — local development and verification
- `docs/support-data.md` — JSON schema and MCP support tools
- `docs/roadmap.md` — staged path from MVP to production-ready system
- `docs/research/production-agent-notes.md` — distilled source material

## Principles

- Solve a developer task in as few user iterations as safely possible.
- Treat the agent as an orchestrator over bounded tools, not an unrestricted shell.
- Keep project documentation and live repository state as separate evidence sources.
- Require a human decision before dangerous or externally visible operations.
- Constrain file reads, searches and authorized writes to the project root.
- Measure latency, cost, quality and success rate before claiming improvement.
