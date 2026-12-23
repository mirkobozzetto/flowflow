# FlowFlow architecture reference

Modules, data entities, pipelines and styling. Moved word for word out of `CLAUDE.md`, which
keeps only what every session needs. Read it before adding or moving code in `src/`; update it
in the same change.

## Architecture (Clean Architecture, SRP — 202 modules, 4 layers)

Layered clean architecture. Dependencies point inward only:
`ui` / `infrastructure` -> `application` -> `domain`. `domain` imports nothing
outward; a view never orchestrates (it delegates to `application`).

LlmClient dispatches on `Provider` enum: OpenAI (embeddings + chat/agent) or Anthropic (chat/agent only, embeddings always OpenAI). Provider, OpenAI key, and Anthropic key persisted in SQLite via Settings UI.

```
src/
  main.rs                  entry point (dotenvy + dioxus::launch)
  lib.rs                   pub mod exports (enables integration tests in tests/)
  prelude.rs               shared re-exports

  domain/                  entities + pure rules (no IO, no outward deps)
    note.rs, folder.rs, thread.rs, conversation.rs, attachment.rs, reminder.rs
    agent_manifest.rs, governance.rs, orchestration.rs   agent/marketplace contracts

  application/             use cases + orchestration (composes domain + infra)
    constants.rs           AI config + prompts (RAG_AGENT_SYSTEM_PROMPT, RAG_AGENT_WEB_SYSTEM_PROMPT, NOTE_ACTION_PROMPT, SUMMARIZE_FOLDER_PROMPT, tags)
    rag/                   RAG pipeline: mod.rs (query: scope gate -> hybrid search -> context -> agent), fusion (RRF), temporal, scoring, rerank, config, context
    web_search.rs          Exa web search (exa_search) merged via RRF when web_on
    chat_surface.rs        chat/generic-action tool surface: which connector tools an open agent run mounts, under which contract (reads pass, writes hold for approval); the ONLY open-ended mount point
    tools/                 rig Tool trait (search, create, summarize) + multi-contract ContractHook (prefix-resolved, fail-closed)
    embed/                 embed_note/attachment + chunk_store (background)
    transcription_manager/ STT job orchestration (job, append, processing)
    backup/                backup/export/restore (archive, snapshot, stage, swap, validate, manifest, paths)
    tagging.rs, titling.rs, intent.rs, reminders.rs, chain.rs, agent_builder.rs, connector_module.rs, note_persistence.rs, ai.rs, i18n/, error.rs

  infrastructure/          IO: SQLite, LLM, MCP, vector DB, sync, platform
    llm.rs                 LlmClient + Provider enum (embed, chat, run_mcp_agent generic primitive)
    vectordb.rs            VectorStore (LanceDB: hybrid_search, store, delete, fts index)
    persistence/           Database + repos (note, folder, thread, conversation, attachment, settings, peer, chunk, reminder, schema/migrations)
    mcp/                   MCP client
    backend/               backend HTTP client (accounts, entitlements, signed agent fetch)
    transcription/         Soniox cloud + local Whisper (client, provider, whisper, models, hesitations)
    sync/                  P2P sync: engine, protocol/{collect,apply/,session,wire,catalog}, peers/{lan,codec,account_join,identity,peer_store,host,join}, vv, reconcile, transport, conflict, gc
    platform/              iOS/macOS FFI (ios/{picker,player,share,reminders,live_activity,sync_ffi}, parsers, pdf)
    audio.rs               AudioRecorder (cpal, WAV capture)

  ui/                      Dioxus components (1 component = 1 file)
    app/                   root + routing (mod, router, nav, top_bar, fab, boot, consent, watchers, restore_lock, animations, contexts)
    chat/                  ChatView + RAG chat (view, chat_input, actions, action_card, bubbles, sources_accordion, menu, typing_indicator, empty_state, models)
    notes/                 list + detail (note_list, note_card, detail/ + detail/hooks/, attachments, tags, reminders, folder_picker, audio_player, menu)
    sidebar/               drawer (mod, folders, conversations) + use_swipe_drawer
    thread/                folder-scoped thread chat (card, detail, entry_button, header_menu)
    recording/             recording bar + 60fps waveform (bar, controls, waveform)
    settings/              tabs (general, intelligence, transcription, connections, account, backup, privacy, storage, shortcuts)
    sync/                  pairing + conflicts UI (controls, pairing, conflicts)
    hooks/                 reusable hooks (swipe.rs = use_swipe_drawer / use_sheet_dismiss, +.ts source -> .js via `make js`)
    keyboard/, state.rs, kit.rs, icons.rs, clipboard.rs
```

## Data Entities

### Note (global entity — voice and text are input modes, not types)

- id (UUID), note_type (voice/text), title, content, tags[], duration, audio_file_path
- Auto-titled with date+time when created on the fly
- Speech-to-text available from any note
- Embedding: auto-embedded on save (>50 chars) → chunked → OpenAI → LanceDB

### Folder (hierarchy)

- id, name, description, parent_id (self-ref), created_at
- N:N relation with Note via junction table (notes_folders)
- ON DELETE SET NULL for parent (children become root)

### Conversation (chat history)

- id (UUID), title (auto from first question, 50 chars), created_at, modified_at
- Messages: id, conversation_id (FK CASCADE), role (user/bot), content, sources_json
- Sidebar tabs Notes/Chats with rename/delete (same UX as folders)

### Attachment (imported document linked to a note)

- id (UUID), note_id (FK CASCADE on parent note), filename, content_text, imported_at
- Stored in SQLite (V3 migration), one-to-many with Note via `attachments.note_id`
- Auto-embedded on import (>50 chars) → chunked → OpenAI → LanceDB
  - Vector chunk id scheme: `att:{attachment_id}:{chunk_idx}` (distinct from note chunks)
- Supported formats: TXT, MD, CSV (direct), PDF (pdf-extract), DOCX (zip + quick-xml)
- CASCADE delete on parent note removal

### Settings (key-value)

- key (PK), value — stores API keys and `llm_provider` in SQLite
- Known keys: `openai_api_key`, `anthropic_api_key`, `soniox_api_key`, `llm_provider` (openai/anthropic), `stt_provider` (soniox/whisper_local), `whisper_model` (catalog id)
- Fallback chain: DB → env var → compile-time `option_env!()`
- `stt_provider`/`whisper_model` travel in backup; model files never do (device-local artifacts)

## Main Pipelines

```
Note Pipeline:
  Mic capture → WAV → TranscriptionClient (Soniox REST or local Whisper per stt_provider)
    → SQLite (metadata) + auto-embed on save
    → OpenAI embed → chunk → LanceDB (vector)

Local Whisper Path (offline):
  Settings → download ggml model (size confirm, sha256 verified, .part+rename)
    → WhisperLocal: WAV decode → mono 16 kHz → whisper-rs (Metal) → clean_hesitations
    → airplane mode works end to end; consent gate applies to all providers

RAG Chat Pipeline:
  User question → OpenAI embed (query vector, always OpenAI)
    → LanceDB vector search (top 5 chunks)
    → Build context from matched notes
    → Agent with tools (search_notes, create_note, summarize_folder)
    → OpenAI or Anthropic chat per Provider setting (system prompt + context + question, up to 4 tool turns)
    → Response with source citations
```

## Styling

- **Tailwind CSS V4** via Dioxus auto-detection
- `tailwind.css` at project root = input file
- `dx serve` auto-compiles to `assets/tailwind.css`
- Custom colors: `ios-green` (#34c759), `ios-red` (#ff3b30), `ios-blue` (#007aff)
- Mobile-first: touch targets 44px, safe area insets, scroll fix on empty pages
- Animations: slideInRight/slideOutRight (views), fadeInUp (chat messages), typingDot (loading), pulseSoft (transcription)
