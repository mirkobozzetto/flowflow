# CLAUDE.md — FlowFlow

## Project

**FlowFlow** — 100% Rust mobile app for recording voice notes, transcribing them, generating tags/titles via AI, organizing in folders, and chatting with notes via local RAG.

Inspired by SuperPowerNotes (Next.js/TypeScript app by Mirko). See `ANALYSIS.md` for full source codebase analysis.

## Owner

Mirko Bozzetto — freelance full-stack developer, Brussels.

## Technical Constraints

- **Language**: principalement Rust. JS/TS toléré seulement comme glue impérative minimale dans la webview (`document::eval`: canvas, scroll, clipboard, keyboard) et FFI natif (objc2/Swift) pour les primitives plateforme. Pas de framework JS, pas de logique métier hors Rust.
- **UI**: Dioxus (native mobile support)
- **Target**: iOS only (Android later)
- **Vector DB**: LanceDB (local semantic search)
- **Metadata**: SQLite (rusqlite)
- **Transcription**: Soniox REST API (async)
- **Embeddings**: OpenAI API (text-embedding-3-small)
- **HTTP**: reqwest
- **Async**: tokio

## Work Methodology

- One step at a time. After each step → STOP → show result → wait for Mirko's validation.
- No predefined file structure beyond current step.
- If it doesn't compile or work → fix before moving forward.
- No assumptions — test everything.
- Builds and installs are run by Claude, not Mirko. Claude runs the toolchain itself (`cargo`, `make all` for the iOS device, `make desktop-app` for the Mac app), fixes what breaks, and then hands Mirko only the manual test steps (what to tap and observe). Never hand Mirko a build or serve command (`make ddev`/`make dev`/etc.) to run. Mirko validates on device; Claude does not push until he has.
- When unsure between two approaches → present options with pros/cons → Mirko decides.
- Git: commit after each validated step, descriptive messages.
- File names, structure, architecture evolve as needed. Nothing is set in stone.

## Architecture

Clean architecture, dependencies point inward only: `ui` / `infrastructure` -> `application` -> `domain`.
**Before adding or moving code in `src/`, or answering a question about the code, read
[docs/architecture.md](docs/architecture.md)**: module tree, data entities, main pipelines, styling.

## Stack Versions

Pinned versions and why: `docs/guides/stack.md`. Key constraints to keep in mind:
Dioxus 0.8.0-alpha.1, Rust 1.94.1, `IPHONEOS_DEPLOYMENT_TARGET=16.0` (required by
lancedb/zstd-sys), and arrow-array/arrow-schema must match lancedb's arrow version.

## Commands (use Makefile)

```bash
make all            # build + sign widget + icon + install (auto-renews expired profiles)
make ddev           # dx serve --ios --device (hot reload, no widget signing)
make dev            # dx serve --ios (simulator)
make desktop        # dx serve --desktop (Mac window, real mic)
make build          # cargo build --features mobile
make format         # cargo fmt
make check          # fmt check + clippy
make deploy         # dx build device + icon injection
make appstore       # release build + distribution signing + IPA
make renew          # regenerate iOS provisioning profiles (xcodebuild + tools/provision-renew template)
make check-profiles # show profile expiration dates
make logs           # open Console.app (select iPhone, filter "FlowFlow")
make clean          # rm target/dx
```

## Environment Variables

Create a `.env` file at the project root (never committed):

```
SONIOX_API_KEY=your_soniox_api_key
OPENAI_API_KEY=your_openai_api_key
ANTHROPIC_API_KEY=your_anthropic_api_key
```

Keys can be set in-app (Settings view → saved in SQLite) or via `.env` at compile time.
Fallback chain: SQLite settings → env var → `option_env!()` compile-time.
OpenAI key is always required (used for embeddings). Anthropic key is required only when Provider is set to Anthropic in Settings.
Soniox: <https://console.soniox.com> — OpenAI: <https://platform.openai.com/api-keys> — Anthropic: <https://console.anthropic.com>

## References

- `docs/guides/stack.md`: pinned dependency versions and why each is pinned
- `docs/guides/device-setup.md`: one-time iPhone setup, provisioning profile, manual simctl/devicectl commands
- `docs/guides/appstore.md`: App Store build and submission
- `docs/HISTORY.md`: what shipped, milestone by milestone, plus the original track board
- `ANALYSIS.md`: full SuperPowerNotes analysis
- `INSTRUCTIONS.md`: first session startup brief
- SuperPowerNotes source: `/Users/mirkobozzetto/stuffs/superpowernotes`
