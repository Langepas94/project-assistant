# Product Requirements

## Product

Developer Assistant is a standalone AI tool that connects to a local software
repository, understands its documentation and live git context, and answers
engineering questions through a `/help` command.

The target repository is data. The assistant is a separate product and must not
be embedded into the application it analyzes.

## User

The primary user is a software engineer working in Kotlin, Java, Rust or another
repository language. The user expects project-specific answers without manually
copying README files, architecture notes or git state into every prompt.

## Core Job

Given one project path and one question, collect the minimum relevant evidence,
return a concrete answer with sources, and avoid unsupported claims.

## MVP Requirements

1. Accept a target repository through `--project <path>`.
2. Add the project README and recursive `docs/` content to retrieval.
3. Support Markdown, text, JSON and YAML documentation.
4. Connect to project context through MCP.
5. Expose at least the current git branch through MCP.
6. Optionally expose tracked files and current diff as read-only MCP tools.
7. Implement `/help <question>` in interactive and one-shot modes.
8. Answer in the user's language and cite source file names.
9. Refuse to invent details when retrieved evidence is insufficient.
10. Work without an LLM key as an inspectable retrieval and MCP fallback.

## Production Direction

The mature assistant acts as a mini operating system for engineering tasks. It
selects tools from a registry, delegates bounded work to specialized sub-agents,
supports Router, Chain and Fan-out execution, and can drive event-based
pipelines such as pull-request review.

Every mutating or externally visible operation passes through Human-in-the-Loop
approval. Every pipeline defines timeouts, retries, fallback behavior, metrics
and a human escalation path.

## Non-Goals for the MVP

- Modifying the target repository.
- Running arbitrary shell commands requested by the model.
- Committing, pushing, merging or deploying.
- Automatically posting review comments.
- Claiming production readiness before evaluation baselines exist.

## Acceptance Scenario

```bash
cargo run --release -- --project ../tg-agent "/help Как устроен проект?"
```

The run must connect to the project MCP, return the current branch, retrieve
both README and `docs/` evidence, and either synthesize a sourced answer with an
LLM or print the selected evidence when no key is configured.
