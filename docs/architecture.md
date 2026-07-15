# Architecture

## Current MVP

```text
CLI /help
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
`--mcp-server <project>`. It exposes only read-only git operations.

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
- Future AST tools report symbols and references.

Answers name sources and distinguish documented facts from current-state facts.

## Reliability

Network, MCP and subprocess operations require timeouts. Retry is limited to
transient failures. Fallback returns deterministic evidence or escalates to the
user. No error path may silently authorize a dangerous operation.
