# Safety and Human-in-the-Loop

## Policy

The model may propose an action. Deterministic code decides whether the action
can run. Model confidence never replaces authorization.

## Risk Levels

| Level | Examples | Default behavior |
|---|---|---|
| Read-only | README retrieval, git branch, file listing, diff | Run within project scope |
| Local reversible | Formatting, generating an unstaged file | Explain and allow only within requested scope |
| Mutating | Editing source, changing configuration | Require explicit task authorization |
| External | Commit, push, PR comment, message, deployment | Require explicit confirmation immediately before execution |
| Destructive | File deletion, history rewrite, production data change | Deny by default; require specific confirmation and safeguards |

## Approval Request

An approval prompt must state the exact tool, target, important parameters,
expected effect and recovery path. Approval applies only to the described
operation and expires after use.

## Secrets

API keys come from environment variables. Tool arguments, logs, metrics,
fixtures and LLM prompts must not contain secrets unless the external service
strictly requires them and the user has authorized that integration.

## Failure Rules

- A failed policy check denies execution.
- A timeout does not imply success.
- Retry never changes the requested scope or risk level.
- Fallback cannot replace a denied tool with a less visible mutation.
- Uncertain critical decisions escalate to a human.
