# Product Requirements

## Product

Developer Assistant is a standalone AI tool that connects to a local software
repository, understands its documentation and live context, answers engineering
questions through `/help`, answers product support questions through `/support`,
and completes bounded file goals through `/work`.

The target repository is data. The assistant is a separate product and must not
be embedded into the application it analyzes.

## User

The users are software engineers and support specialists. A support specialist
expects a product-specific answer that accounts for the current user and ticket
without copying FAQ, diagnostics and CRM fields into every prompt.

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
11. Accept a JSON user and ticket source through `--support-data <path>`.
12. Expose read-only ticket, user and joined ticket-context tools through MCP.
13. Implement `/support <ticket-id> <question>` in interactive and one-shot modes.
14. Combine RAG evidence with only the selected ticket and linked user context.
15. Reject duplicate identifiers and tickets that reference missing users.
16. Search for a component or API across multiple project files from a goal.
17. Generate a reproducible change report from README, tracked files and diff.
18. Save generated output inside the project and return a diff of the write.
19. Reject file traversal, symbolic-link traversal and unauthorized writes.
20. Run an AI review workflow automatically for every new or updated pull request.
21. Retrieve PR changed files and diff from validated base and head revisions.
22. Combine relevant README/docs and changed-code chunks in the review prompt.
23. Return potential bugs, architecture issues and recommendations.
24. Update one identifiable PR comment and retain the review as an artifact.
25. Rerun review after an authorized `/ai-review` or `/review` PR comment.
26. Display the same GitHub bot comment in the deployed developer assistant.

## Production Direction

The mature assistant acts as a mini operating system for engineering tasks. It
selects tools from a registry, delegates bounded work to specialized sub-agents,
supports Router, Chain and Fan-out execution, and can drive event-based
pipelines such as pull-request review.

Every mutating or externally visible operation passes through Human-in-the-Loop
approval. Every pipeline defines timeouts, retries, fallback behavior, metrics
and a human escalation path.

## Non-Goals for the MVP

- Arbitrary source-code edits selected by model output.
- Running arbitrary shell commands requested by the model.
- Committing, pushing, merging or deploying.
- Posting external messages outside the explicitly configured PR review workflow.
- Claiming production readiness before evaluation baselines exist.

## Acceptance Scenario

```bash
cargo run --release -- --project ../tg-agent "/help Как устроен проект?"
```

The run must connect to the project MCP, return the current branch, retrieve
both README and `docs/` evidence, and either synthesize a sourced answer with an
LLM or print the selected evidence when no key is configured.

```bash
cargo run --release -- --project ../tg-agent \
  --support-data examples/travel-support-data.json \
  "/support TICKET-1001 Почему не работает авторизация?"
```

The run must retrieve the Telegram agent documentation, load the matching
ticket and linked user through MCP, and either synthesize a sourced support
answer or print both evidence types when no key is configured.

```bash
cargo run --release -- --project . \
  '/work Найди все места, где используется `ProjectClient`'
cargo run --release -- --project . \
  "/work Подготовь отчет об изменениях"
```

The first run must return matches from multiple files when they exist. The
second must write `.assistant/change-report.md`, return a diff, and report no
changes when repeated without another tracked repository change.
