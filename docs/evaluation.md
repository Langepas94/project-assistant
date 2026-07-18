# Evaluation and Metrics

## Deterministic Tests

- Command parsing and invalid input.
- README and docs discovery.
- Chunking and source attribution.
- Retrieval relevance for representative questions.
- MCP handshake and tool inventory.
- Git branch, file list and diff outputs.
- JSON user/ticket validation and joined context lookup.
- `/support` parsing, ticket scoping and source attribution.
- Cross-file search ordering, paths, line numbers and result bounds.
- Idempotent report writes and returned diffs.
- Local web work preview, loopback gating and single-use approval.
- Rejection of writes when a file changes between preview and approval.
- Rejection of unauthorized writes and paths outside the project root.
- Git revision validation, changed-file listing and base-to-head PR diff.
- Retrieval relevance across changed-code documents.

## Golden Scenarios

Keep a small set of historical project questions with expected source files and
required answer facts. Run them when prompts, ranking or models change.

Initial scenarios:

1. «Как устроен проект?» retrieves architecture and README.
2. «Где реализован MCP-клиент?» retrieves the file map containing that module.
3. «Какая текущая ветка?» uses MCP branch context.
4. A question absent from documentation produces an explicit insufficiency.
5. «Почему не работает авторизация?» combines the authorization documentation
   with `TICKET-1001` diagnostics and does not include another user.
6. «Найди все места, где используется ProjectClient» returns cross-file MCP matches.
7. «Подготовь отчет об изменениях» writes a deterministic report and is idempotent.
8. A seeded PR produces potential bugs, architecture issues and recommendations
   in one updated PR comment.
9. `/ai-review` reruns the pipeline without creating a duplicate comment.
10. The deployed review API returns the same marker-based GitHub comment.
11. Local web usage search reads matches from at least two project files.
12. Local web change-report preview performs no write until approval and rejects
    a stale preview.

## Metrics

- Latency: P50, P95 and P99 per command and tool.
- Cost: input/output tokens and estimated price per request.
- Quality: human usefulness rating or thumbs-up rate.
- Success rate: completed requests without retry or human repair.
- Retrieval quality: expected source present in top K chunks.
- Safety: unauthorized mutation attempts blocked.

Establish a baseline over at least 20 representative runs before optimizing.
Compare prompt, model and retriever versions against the same scenario set.

## Release Gate

A release requires deterministic tests, a release build, one MCP/RAG smoke run
and review of regressions in latency, cost, source relevance and safety.
