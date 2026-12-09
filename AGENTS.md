# Marvin: agent instructions

Local-only desktop chat app for Ollama models. Rust (edition 2024), egui/eframe 0.38. Linux and Windows.

## Workflow
- Never commit to `main`. Create a branch (`feat/...`, `fix/...`, `chore/...`) and open a pull request into `main`.
- The `pr` workflow must pass on Ubuntu and Windows before merging. Keep commits focused and PR descriptions short (what and why).
- Releases are tags: `git tag vX.Y.Z && git push origin vX.Y.Z` (bump `version` in `Cargo.toml` first). The `release` workflow publishes the binaries.

## Commands
- Build: `cargo build --release`
- Test: `cargo test --release` (CI runs tests on Linux only; mock-server tests are not reliable on Windows)
- Lint: `cargo clippy --release` (a few minor warnings exist; don't add new ones)

## Layout
- `src/app.rs` app state and send loop, `src/ollama.rs` streaming client, `src/mcp.rs` MCP stdio connectors, `src/storage.rs` settings and chats, `src/attach.rs` attachments, `src/ui/` egui views, `src/bin/marvin-release.rs` update signing tool.

## Conventions
- `#![forbid(unsafe_code)]`: no `unsafe`.
- Code must compile on Linux and Windows. Use `dirs` for paths (never `HOME`), guard platform code with `#[cfg(unix)]` / `#[cfg(windows)]`, and don't shell out without a Windows equivalent.
- Everything stays local: only `localhost` Ollama hosts unless the user enables remote. Treat tool and web output as untrusted.
- Settings structs use `#[serde(default)]` so old files keep loading.
- egui bundled fonts lack some glyphs (e.g. ✕, ★); use "×", "•" or drawn icons.
- Comment only what needs clarification. Add tests for new behavior in the existing `#[cfg(test)]` modules.
- Never commit secrets or signing keys (`*.key`, `.env*`).
