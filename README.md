# Recall

Local-first AI memory graph, session monitor, and MCP server for Windows built with Tauri v2, Rust, SQLite (FTS5), and React.

## Highlights

- **Shared MCP server (`127.0.0.1:4717/mcp`)**: Exposes `context_search`, `context_neighbors`, `context_trace`, and `context_propose` over Streamable HTTP JSON-RPC 2.0 so coding agents share persistent memory.
- **Read-only live session discovery**: Automatically discovers local sessions from Antigravity, Claude Code, OpenCode (`SQLITE_OPEN_READ_ONLY`), and Codex with token and cost summaries.
- **SQLite FTS5 knowledge graph**: Stores decisions, facts, notes, projects, and sessions with `WITH RECURSIVE` neighbor traversal, keyword Jaccard auto-linking (`SIMILAR_TO`), and edit rollback snapshots.
- **One-click MCP client registration**: Patches Claude Desktop and OpenCode configs with automatic `.bak` backups.
- **Fast and non-blocking**: Frame-1 boot cache hydration, deferred background session scanning, async `spawn_blocking` Tauri commands, and cancellation guards against stale async updates.
- **Offline typography**: Bundled `Instrument Sans` and `Geist Mono` fonts.

## Tech Stack

- **Backend**: Rust, Tauri v2, `axum`, `rusqlite` (FTS5), `tokio`
- **Frontend**: React, TypeScript, Tailwind CSS v4, Vite

## Build from Source

```powershell
pnpm install
.\node_modules\.bin\vite.cmd build
cd src-tauri
cargo test --lib
cargo build --release --features tauri/custom-protocol
```

The release binary is output to `src-tauri/target/release/context-hub.exe` (around 4.5 MB). Data is stored locally in `%APPDATA%\context-hub\context.sqlite`.
