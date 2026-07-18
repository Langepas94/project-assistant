# Roadmap

## Phase 1: Project-Aware Help

Status: implemented MVP.

- Standalone CLI and one-shot mode.
- README and docs retrieval.
- stdio MCP connection.
- Git branch, tracked files and diff tools.
- Evidence-bound LLM answer and raw fallback.
- JSON user/ticket context through read-only MCP tools.
- Evidence-bound `/support` flow for the travel Telegram agent.
- MCP file reading, cross-file literal search and bounded authorized writes.
- Goal-oriented usage search and deterministic change-report workflows.

## Phase 2: Production Tool Runtime

- Tool Registry with schemas, timeouts and risk levels.
- Tool Executor with structured results and error taxonomy.
- Deterministic Policy Gate and approval tokens.
- Retry and fallback policies for transient failures.
- Structured tracing without source or secret leakage.
- Production CRM adapter implementing the support MCP contracts.

## Phase 3: Specialized Sub-Agents

- Intent Router for help, research, implementation and review requests.
- Chain for inspect, plan, implement and verify workflows.
- Fan-out for independent module research and test analysis.
- Context budgets and compact sub-agent result contracts.

## Phase 4: Engineering Pipelines

Status: implemented MVP.

- Automatic pull-request review trigger, including draft and fork PRs.
- Authorized `/ai-review` and `/review` PR comment triggers.
- Validated base/head diff and changed-file retrieval through MCP.
- RAG input from README/docs and changed code.
- Evidence-backed review output with three required sections.
- Marker-based PR comment update and downloadable review artifact.
- Deployed assistant view backed by the same GitHub PR comment.
- Repository configuration acts as approval for the dedicated PR comment.

Failure notifications and check-run annotations remain future work.

## Phase 5: Evaluation and Operations

- Golden project-question dataset.
- Latency, token cost, quality and success-rate baselines.
- Prompt and model comparison runs.
- Production dashboards and alerts.
- Release gates based on measured regressions.
