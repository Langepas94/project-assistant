# Evaluation and Metrics

## Deterministic Tests

- Command parsing and invalid input.
- README and docs discovery.
- Chunking and source attribution.
- Retrieval relevance for representative questions.
- MCP handshake and tool inventory.
- Git branch, file list and diff outputs.
- Safety policy denial and approval paths when mutating tools are introduced.

## Golden Scenarios

Keep a small set of historical project questions with expected source files and
required answer facts. Run them when prompts, ranking or models change.

Initial scenarios:

1. «Как устроен проект?» retrieves architecture and README.
2. «Где реализован MCP-клиент?» retrieves the file map containing that module.
3. «Какая текущая ветка?» uses MCP branch context.
4. A question absent from documentation produces an explicit insufficiency.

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
