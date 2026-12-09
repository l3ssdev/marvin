# Marvin

A local-only desktop chat app for [Ollama](https://ollama.com) models, written in Rust (egui). Built for coding, technical work and web research. No account, no cloud: chats stay on your machine.

## Features

- Streaming chat with any local Ollama model; reasoning shown in a collapsible block
- ChatGPT-style Markdown: headings, tables, syntax-highlighted code blocks with copy
- Optional DuckDuckGo web search
- **Connectors**: local MCP (stdio) servers that give the model tools (files, fetch, git, …)
- Chats saved per file in `~/.local/share/marvin/chats/`; export any answer with **Download .md** (`~/Downloads`)
- **Chat management**: rename, pin, delete with confirmation (right-click a chat), search inside chat contents, model-generated titles, export/import all chats (Settings → General)
- **Attachments**: drop or attach images (vision models), PDFs (needs `pdftotext`) and text/code files; the file picker needs `zenity`
- **Generation settings**: temperature, seed, context window, keep-alive; tokens, tokens/sec and a context-full warning under each answer
- **Model manager**: download (with progress) and delete Ollama models in Settings → Models
- **Tool approval**: each connector tool call asks Allow once / Always / Deny, and tool arguments and results are expandable in the answer
- **Memory**: facts kept across chats (Settings → Memory, `/remember <fact>`, or ask a tool-capable model to remember)
- Signed in-app updates (Ed25519)

## Requirements

- Ubuntu (or another Linux with X11/Wayland)
- Rust toolchain ([rustup](https://rustup.rs))
- Ollama running on `localhost:11434` with at least one model pulled
- Optional, for connectors: `npx` (Node) and/or `uvx` (uv)

## Build and run

```sh
cargo build --release
./target/release/marvin
```

Tests: `cargo test --release`.

## Connectors

Settings → Connectors → add a name and a command, e.g.

```
npx -y @modelcontextprotocol/server-filesystem /home/you/projects
uvx mcp-server-fetch
```

Enabled connectors start with each message and stop afterwards. The model must support tool calling. Each tool call asks for permission unless the connector is set to Auto-run, so only add commands you trust. The command is split on spaces with "double" and 'single' quote grouping (no shell or env vars).

## Security

- Only `localhost` hosts are accepted unless "Allow remote host" is enabled
- Data directory is private (`0700`); tool output is treated as untrusted input
- Updates require an HTTPS manifest and a valid signature

## Releasing an update

1. Bump the version in `Cargo.toml` and run `cargo build --release`
2. Publish and sign:
   ```sh
   cargo run --release --bin marvin-release -- publish --version X.Y.Z \
     --binary target/release/marvin --base-url https://your.host/marvin --notes "…"
   ```
3. Upload `latest.json` and the binary, and set the manifest URL in Settings → Updates

The signing key lives in `~/.config/marvin-release/signing.key`: back it up.

## Layout

| Path | Purpose |
|---|---|
| `src/app.rs` | App state, send loop, tool rounds |
| `src/ollama.rs` | Streaming Ollama client |
| `src/mcp.rs` | MCP stdio client |
| `src/storage.rs` | Settings and chat persistence |
| `src/update.rs`, `src/signing.rs` | Signed updater |
| `src/ui/` | Chat, markdown, settings, connectors, window chrome |
| `src/bin/marvin-release.rs` | Release signing tool |
