## What Changed
- Concise summary of edits and affected crates (`core`, `render`, `mcp`, `ui`, `plugin-api`, `app`).

## Verification
- [ ] `cargo test --workspace` passes cleanly with zero warnings
- [ ] `cargo build --release -p pede-ef-app` succeeds
- [ ] Tested portability when launched outside the repo root (`dist/` portable folder)
- [ ] Updated `README.md`, `AGENTS.md`, `docs/`, or `CHANGELOG.md` if architecture, MCP tools, or user-facing behavior changed
