# Architecture

## Current MVP

```text
CLI /help, /support, /work or /review
   |
   v
Orchestrator
   |-------------------|
   v                   v
RAG Retriever      Project MCP client
   |                   |
README + docs       stdio MCP server
                       |
                    git branch/files/diff
                    read/search/write files
                    JSON users/tickets
   |-------------------|
             v
        Evidence prompt
             |
             v
       LLM or raw fallback
```

`src/main.rs` parses the project path, starts the MCP connection, dispatches
commands and assembles evidence. `src/rag.rs` discovers documentation, chunks
it and ranks chunks deterministically. `src/project_mcp.rs` contains both sides
of the stdio MCP connection. `src/llm.rs` performs an OpenAI-compatible request
and constrains the answer to supplied evidence.

The MCP process is a child instance of the same binary started with
`--mcp-server <project>`. It exposes read-only git operations and, when
`--support-data` is configured, read-only user, ticket and joined context tools.
The JSON store validates identifiers and relationships at startup. `/support`
requests one joined context, enriches the retrieval query with its diagnostic
fields, and sends the selected product documentation and scoped context to the
support prompt. A CRM can replace the JSON store behind the same MCP contracts.

`/work` uses a deterministic intent router for supported file goals. Usage
search invokes the MCP `search_files` tool across bounded UTF-8 files. Change
report generation calls `git_branch`, `list_files`, `git_status`, `read_file`
and `git_diff`, renders a stable Markdown artifact, and invokes `write_file`
with explicit task authorization. `src/file_ops.rs` rejects absolute paths,
parent traversal, symbolic-link traversal, oversized files and unauthorized
writes.

`/review <base> <head>` requests the changed paths and bounded diff through
MCP. Documentation chunks are ranked against the diff, while current contents
of changed UTF-8 files are read through MCP and ranked as code evidence. The
LLM receives only those bounded inputs and must return potential bugs,
architecture issues and recommendations. The AI Review workflow invokes this
command automatically for every new or synchronized PR and after an authorized
`/ai-review` or `/review` PR comment. It updates a single marker-based bot
comment instead of appending duplicates. The developer web API retrieves these
same comments from GitHub and renders them alongside the project assistant.

The workflow uses `pull_request_target` only to execute trusted reviewer code
from `main`. PR metadata, diff, documentation and changed files are fetched
through the GitHub API and never checked out, built or run, so fork content
remains untrusted evidence rather than executable workflow code.

## Target Architecture

```text
Interface
   |
Intent Router
   |
Orchestrator ---------------- Metrics and trace
   |
Tool Registry -> Policy Gate -> Tool Executor
   |                |
   |                +-> Human approval for dangerous operations
   |
   +-> RAG
   +-> Project MCP
   +-> Filesystem tools
   +-> External MCP connectors
   |
Sub-agent Runtime
   +-> Router
   +-> Chain
   +-> Fan-out
```

The Tool Registry owns names, descriptions, input schemas, timeouts, risk
levels and side-effect declarations. The Tool Executor is the only component
allowed to invoke a tool. The Policy Gate evaluates every invocation before
execution and cannot be bypassed by model output.

Sub-agents receive a bounded task, the minimum evidence and their own context
window. The orchestrator keeps only task state, decisions and compact results.

## Evidence Model

Documentation evidence and live project evidence remain distinct:

- RAG explains intended structure, conventions and contracts.
- MCP reports current branch, tracked files and diff.
- PR review MCP tools report changed files and a bounded base-to-head diff.
- File MCP tools return current file content, cross-file matches and write diffs.
- Support MCP reports the selected ticket and linked user.
- Future AST tools report symbols and references.

Answers name sources and distinguish documented facts from current-state facts.

## Deployed developer assistant

The developer web interface keeps intended and live evidence independent:

```text
/help question
   |--------------------------|
   v                          v
GitHub documentation      Project MCP over stdio
README + docs             /opt/tg-agent
current commit SHA        branch/files/status/diff
   |--------------------------|
               v
     DeepSeek V4 Flash answer
```

Each request checks the configured GitHub reference. A parsed documentation
cache is used only when the remote commit SHA is unchanged. The MCP server runs
against the production project path and does not use the GitHub documentation
cache as live repository state.

## Reliability

Network, MCP and subprocess operations require timeouts. Retry is limited to
transient failures. Fallback returns deterministic evidence or escalates to the
user. No error path may silently authorize a dangerous operation.
