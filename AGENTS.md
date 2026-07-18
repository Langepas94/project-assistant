# Developer Assistant Agent Guide

## Mission

Build a standalone developer assistant that understands an arbitrary local
software project and helps an engineer complete project work with minimal user
iterations. The assistant is developer tooling, never part of the target
application runtime.

## Product Boundaries

- The target repository is supplied with `--project <path>`.
- Project knowledge comes from RAG over README and `docs/`.
- Live repository state comes through read-only MCP tools.
- `/help <question>` answers from retrieved evidence and names its sources.
- `/support` treats target-project `docs/user/` as authoritative product
  guidance and other documentation as secondary diagnostic evidence.
- Destructive filesystem operations, configuration changes, commits, pushes,
  deployments and external messages require explicit user approval.
- Never copy credentials or private project data into logs, metrics or fixtures.

## Current Architecture

- `src/main.rs`: CLI, command dispatch and orchestration.
- `src/rag.rs`: document discovery, chunking, ranking and context rendering.
- `src/project_mcp.rs`: stdio MCP server and client for repository context.
- `src/llm.rs`: OpenAI-compatible answer generation.
- `docs/`: product, architecture, safety, evaluation and operating knowledge.

Keep target-project access behind tools. Keep retrieval deterministic and LLM
answering evidence-bound. Do not place project-specific behavior in the core.

## AI Development Workflow

1. Read `README.md`, this file and relevant documents under `docs/`.
2. Inspect the current code and tests before proposing a change.
3. State assumptions when requirements are ambiguous.
4. Keep changes scoped and update documentation when contracts change.
5. Add or update deterministic tests for behavior changes.
6. Run all required validation before reporting completion.
7. Report known limitations and unverified external behavior.

## Code Rules

- Rust 2021, Tokio and rmcp.
- No code comments and no TODO/FIXME markers.
- Keep secrets in environment variables.
- Bound network calls, MCP calls and subprocesses with timeouts.
- Return actionable errors without exposing secrets.
- Prefer read-only tools. Classify every future mutating tool by risk.
- Do not silently fall back from failed safety checks.

## Required Validation

```bash
cargo fmt --all -- --check
cargo test
cargo build --release
```

For MCP or orchestration changes, also run the one-shot smoke scenario:

```bash
cargo run --release -- --project ../tg-agent "/help Как устроен проект?"
```

## Production SSH

- Host: `root@5.129.234.9`.
- Identity file: `/Users/a.tyurmorezov/Documents/ai/.ssh/timeweb_tg_agent_ed25519`.
- Always pass `-i` with that exact identity and `-o IdentitiesOnly=yes`.
- The key is intentionally stored in the shared `Documents/ai/.ssh` directory,
  not in `~/.ssh`.

## Definition of Done

- The requested behavior works through the public CLI.
- RAG answers use README/docs evidence with source attribution.
- MCP project context is exercised in tests or a smoke run.
- Dangerous operations remain approval-gated.
- Formatting, tests and release build pass.
- Documentation matches the implemented state.
