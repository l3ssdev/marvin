<div align="center">

<img src="assets/icon.png" alt="Marvin" width="110">

# Marvin

**A private, local-only desktop chat app for [Ollama](https://ollama.com) models.**
Built for coding, technical work and web research. No account, no cloud: your chats stay on your machine.

![Rust](https://img.shields.io/badge/Rust-egui-orange?logo=rust&logoColor=white)
![Platform](https://img.shields.io/badge/Linux%20%7C%20Windows-blue)
![Ollama](https://img.shields.io/badge/Ollama-local-black)
![License](https://img.shields.io/badge/license-MIT-green)
![Privacy](https://img.shields.io/badge/data-stays%20local-2ea44f)

</div>

---

## ✨ Features

| | |
|---|---|
| 💬 **Chat** | Streaming replies with any local model, collapsible reasoning, styled tables, images (loaded automatically, or click-to-load via Settings) and highlighted, copyable code |
| 🧠 **Per-chat models** | Pick a model per chat; Marvin unloads the previous one first so your RAM/VRAM isn't doubled |
| 📎 **Attachments** | Images (vision models), PDFs and text/code files via the **+** menu or drag and drop |
| 🌐 **Web search** | Optional DuckDuckGo search with cited sources |
| 🔌 **Connectors** | Local MCP servers give the model tools (files, fetch, git…) with Allow once / Always / Deny approval |
| 🗂️ **Chat management** | Rename, pin, confirm-delete, search inside chats, model-generated titles, export/import |
| 🎛️ **Generation** | Temperature, seed, context window, keep-alive; tokens, tok/s and a context-full warning, and chat compaction (`/compact`, optional auto-compact) |
| 📦 **Model manager** | Download (with progress) and delete Ollama models in-app |
| 🧾 **Memory** | Facts remembered across chats: `/remember <fact>` or ask the model |
| 🔄 **Updates** | Signed in-app updates (Ed25519) |

Chats are stored one file each in `~/.local/share/marvin/chats/`; export any answer with **Download .md**.

## 🚀 Quick start

**Download:** grab the latest build for Linux or Windows from the [Releases page](https://github.com/l3ssdev/marvin/releases/latest), unpack it and run `marvin` (needs [Ollama](https://ollama.com) running).

**Windows:** the binary isn't code-signed yet, so SmartScreen shows "Windows protected your PC". Click **More info** then **Run anyway**, or build from source below.

**Or build from source:**

```sh
git clone https://github.com/l3ssdev/marvin.git
cd marvin
cargo build --release
./target/release/marvin      # Windows: target\release\marvin.exe
```

**Requirements**

- Linux (X11 or Wayland) or Windows 10/11
- [Rust toolchain](https://rustup.rs)
- [Ollama](https://ollama.com) on `localhost:11434` with at least one model pulled
- Optional: `npx` (Node) / `uvx` (uv) for connectors, `pdftotext` (poppler) for PDFs, `zenity` for the Linux file picker (Windows uses the built-in dialog)

Run the tests with `cargo test --release`.

## 🔌 Connectors

Settings → Connectors → add a name and a command, e.g.

```
npx -y @modelcontextprotocol/server-filesystem /home/you/projects
uvx mcp-server-fetch
```

Enabled connectors start with each message and stop afterwards. The model must support tool calling. Each tool call asks for permission unless the connector is set to Auto-run, so only add commands you trust. The command is split on spaces with "double" and 'single' quote grouping (no shell or env vars).

## 🔒 Security

- Only `localhost` hosts are accepted unless "Allow remote host" is enabled
- Data directory is private (`0700`); tool output is treated as untrusted input
- Updates require an HTTPS manifest and a valid signature

## 📦 Publishing a release

Push a version tag and GitHub Actions builds Linux and Windows binaries and attaches them to a release:

```sh
git tag v1.0.0 && git push origin v1.0.0
```

## 📦 Releasing an in-app update

1. Bump the version in `Cargo.toml` and run `cargo build --release`
2. Publish and sign:
   ```sh
   cargo run --release --bin marvin-release -- publish --version X.Y.Z \
     --binary target/release/marvin --base-url https://your.host/marvin --notes "…"
   ```
3. Upload `latest.json` and the binary, and set the manifest URL in Settings → Updates

The signing key lives in your config dir (`~/.config/marvin-release/signing.key` on Linux): back it up.

## 🗺️ Layout

| Path | Purpose |
|---|---|
| `src/app.rs` | App state, send loop, tool rounds |
| `src/ollama.rs` | Streaming Ollama client |
| `src/mcp.rs` | MCP stdio client |
| `src/storage.rs` | Settings and chat persistence |
| `src/update.rs`, `src/signing.rs` | Signed updater |
| `src/ui/` | Chat, markdown, settings, connectors, window chrome |
| `src/bin/marvin-release.rs` | Release signing tool |

## License

MIT, see [LICENSE](LICENSE). Bundled fonts keep their own licenses (see `assets/fonts/README.md`).
