# Production Agent Notes

Sources:

- `07_7_неделя_6_поток_v1_summary.md`, dated 2026-07-13
- `07_7_неделя_6_поток_v1.md`, dated 2026-07-13

## Agent as a Mini Operating System

A useful agent orchestrates models, tools, context and external resources. The
product goal is to complete a user task in as few iterations as practical while
preserving safety and recoverability.

## Sub-Agents

Specialized sub-agents isolate context and solve bounded subtasks. Use one agent
for simple linear work. Use delegation for multi-module research, planning,
implementation and verification.

- Router selects a specialist by request type.
- Chain passes a result through dependent stages.
- Fan-out runs independent work in parallel and merges compact results.

## System Tools

Tools include filesystem operations, command execution, RAG and MCP. A Tool
Registry describes capabilities and a Tool Executor invokes them. Dangerous
operations such as deletion, configuration changes, pushes and deployments
require Human-in-the-Loop confirmation.

## AI Pipelines

A pipeline combines a trigger, input evidence, an agent and an action. A code
review pipeline can receive a pull-request diff, retrieve review conventions,
produce an evidence-backed review and request approval before posting it.

## Reliability

LLM behavior is nondeterministic, so pipelines need bounded retries, timeouts,
alternative prompts or models, deterministic validation and a human escalation
path. Failure must not silently mutate external state.

## Metrics

Track P50/P95/P99 latency, token cost, human-rated quality and successful runs
without intervention. Evaluate on historical examples, compare prompt/model
versions, run smoke tests and retain human review for critical outcomes.
