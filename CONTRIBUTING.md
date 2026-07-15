# Contributing

Read `AGENTS.md` and `docs/architecture.md` before changing code. Open changes
against `main`, keep each change focused, and include tests for behavior.

Local validation:

```bash
cargo fmt --all -- --check
cargo test
cargo build --release
```

Do not commit `.env`, API keys, target-project state or captured private source
code. Changes that introduce mutating tools must include a risk classification,
an explicit confirmation flow and denial-path tests.
