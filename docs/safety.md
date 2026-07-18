# Safety and Human-in-the-Loop

## Policy

The model may propose an action. Deterministic code decides whether the action
can run. Model confidence never replaces authorization.

## Risk Levels

| Level | Examples | Default behavior |
|---|---|---|
| Read-only | README retrieval, git branch, file listing, diff | Run within project scope |
| Read-only support | One configured user or ticket lookup | Run within configured data scope |
| Local reversible | Formatting, generating an unstaged file | Explain and allow only within requested scope |
| Mutating | Editing source, changing configuration | Require explicit task authorization |
| External | Commit, push, PR comment, message, deployment | Require explicit confirmation immediately before execution |
| Destructive | File deletion, history rewrite, production data change | Deny by default; require specific confirmation and safeguards |

CLI `/work` is explicit task authorization for the supported local write
workflow. Local web `/work` first returns the exact target and diff, then
requires a single-use approval token before writing. Web mutation is disabled
unless the listener is bound to a loopback address. The approval expires after
ten minutes and is consumed before execution. Direct MCP writes without the
`authorized` flag fail closed. Reads and writes reject paths outside the project
root, symbolic-link traversal and files larger than the configured bound. A
content fingerprint from preview prevents overwriting a file that changed
before approval.

Enabling `.github/workflows/ai-review.yml` and granting its scoped
`pull-requests: write` permission is repository-owner authorization for its
single marker-based review comment. Its `models: read` permission authorizes
the default GitHub Models inference call. The workflow does not execute fork
code with repository secrets: `pull_request_target` builds the trusted reviewer
from `main` and obtains PR content only through bounded GitHub API reads. It
never checks out or executes PR source. Manual commands are accepted only from
an owner, member or collaborator. The workflow cannot merge or change check
conclusions. Removing the workflow or its write permission revokes that
authorization.

## Approval Request

An approval prompt must state the exact tool, target, important parameters,
expected effect and recovery path. Approval applies only to the described
operation and expires after use.

## Secrets

API keys come from environment variables. Tool arguments, logs, metrics,
fixtures and LLM prompts must not contain secrets unless the external service
strictly requires them and the user has authorized that integration.

Support prompts receive only the requested ticket and its linked user. Example
data uses masked identifiers and must never contain authentication passwords,
tokens or raw credentials. Responses must not disclose unrelated profile data.

## Failure Rules

- A failed policy check denies execution.
- A timeout does not imply success.
- Retry never changes the requested scope or risk level.
- Fallback cannot replace a denied tool with a less visible mutation.
- Uncertain critical decisions escalate to a human.
