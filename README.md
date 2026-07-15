# Developer Assistant

Standalone AI assistant that understands an existing repository. It does not
run inside the target application and does not change its runtime behavior.

The assistant retrieves context from the target project's `README` and `docs/`,
connects to a read-only project MCP over stdio, and answers `/help` questions
about architecture and structure. The MCP exposes `git_branch`, `list_files`,
and `git_diff`.

Current status: working MVP. The CLI, README/docs retrieval, MCP handshake,
`git_branch`, optional file/diff tools and `/help` are implemented. Tool
registry hardening, sub-agents, automated review pipelines and production
metrics are specified in `docs/roadmap.md` and are not presented as complete.

## Run

```bash
export LLM_API_KEY=...
export LLM_BASE_URL=https://api.openai.com/v1
export LLM_MODEL=gpt-4.1-mini

cargo run --release -- --project ../tg-agent
```

Interactive examples:

```text
/help Как устроен проект?
/help Где реализован MCP-клиент?
/exit
```

One-shot mode:

```bash
cargo run --release -- --project ../tg-agent "/help Как устроен проект?"
```

Without an LLM key, the command still verifies MCP and prints the current
branch with the retrieved source chunks.

## RAG sources

- `README`, `README.md`, or `readme.md` in the target project root
- Recursive `.md`, `.txt`, `.json`, `.yaml`, and `.yml` files under `docs/`

Documents are split into overlapping chunks and ranked locally for each query.
The selected chunks, source paths, and current git branch are passed to the LLM.

## Documentation

- `AGENTS.md` — operating rules for neural-network coding agents
- `docs/product-requirements.md` — product scope and acceptance criteria
- `docs/architecture.md` — current and target architecture
- `docs/safety.md` — Human-in-the-Loop and tool risk policy
- `docs/evaluation.md` — testing and AI quality metrics
- `docs/development.md` — local development and verification
- `docs/roadmap.md` — staged path from MVP to production-ready system
- `docs/research/production-agent-notes.md` — distilled source material

## Principles

- Solve a developer task in as few user iterations as safely possible.
- Treat the agent as an orchestrator over bounded tools, not an unrestricted shell.
- Keep project documentation and live repository state as separate evidence sources.
- Require a human decision before dangerous or externally visible operations.
- Measure latency, cost, quality and success rate before claiming improvement.
