# Roadmap

## Phase 1: Project-Aware Help

Status: implemented MVP.

- Standalone CLI and one-shot mode.
- README and docs retrieval.
- stdio MCP connection.
- Git branch, tracked files and diff tools.
- Evidence-bound LLM answer and raw fallback.

## Phase 2: Production Tool Runtime

- Tool Registry with schemas, timeouts and risk levels.
- Tool Executor with structured results and error taxonomy.
- Deterministic Policy Gate and approval tokens.
- Retry and fallback policies for transient failures.
- Structured tracing without source or secret leakage.

## Phase 3: Specialized Sub-Agents

- Intent Router for help, research, implementation and review requests.
- Chain for inspect, plan, implement and verify workflows.
- Fan-out for independent module research and test analysis.
- Context budgets and compact sub-agent result contracts.

## Phase 4: Engineering Pipelines

- Pull-request review trigger.
- Diff plus RAG input assembly.
- Evidence-backed review output.
- Human approval before posting comments or changing checks.
- Failure notification and manual recovery path.

## Phase 5: Evaluation and Operations

- Golden project-question dataset.
- Latency, token cost, quality and success-rate baselines.
- Prompt and model comparison runs.
- Production dashboards and alerts.
- Release gates based on measured regressions.
