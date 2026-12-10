use crate::application::agent_activation::PaletteAgent;
use crate::application::hermes_chat::{
    HermesError, ModelOptions, Skill as HermesSkill,
};
use crate::application::hermes_message::Attachment as HermesAttachment;
use crate::application::summary_jobs::SummaryRuns;
use crate::application::transcription_manager::Job;
use crate::domain::Attachment;
use crate::domain::ChatScope;
use crate::infrastructure::audio::RecordingState;
use crate::infrastructure::hermes::HermesJob;
use dioxus::prelude::*;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Debug, PartialEq)]
pub enum SidebarTab {
    Notes,
    Chats,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingsSection {
    General,
    Account,
    Intelligence,
    Transcription,
    Storage,
    Backup,
    Connections,
    Privacy,
    Shortcuts,
    Spaces,
    AiClaude,
    AiOpenAi,
    AiExa,
}

impl SettingsSection {
    pub fn title_key(self) -> &'static str {
        match self {
            Self::General => "settings-section-general",
            Self::Account => "settings-section-account",
            Self::Intelligence => "settings-section-intelligence",
            Self::Transcription => "settings-section-transcription",
            Self::Storage => "settings-storage-title",
            Self::Backup => "settings-backup-title",
            Self::Connections => "settings-section-connections",
            Self::Privacy => "settings-section-privacy",
            Self::Shortcuts => "settings-section-shortcuts",
            Self::Spaces => "settings-section-spaces",
            Self::AiClaude => "settings-provider-claude",
            Self::AiOpenAi => "settings-provider-openai",
            Self::AiExa => "settings-provider-exa",
        }
    }

    /// The screen a provider's page goes back to.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::AiClaude | Self::AiOpenAi | Self::AiExa => {
                Some(Self::Intelligence)
            }
            _ => None,
        }
    }
}

// Which sidebar row's context menu is open. ONE global slot instead of a per-row
// boolean: the outside-click backdrop can then live OUTSIDE the translated drawer
// panel and outside the row subtree, so deleting the row can never orphan a
// full-screen tap-eater in the DOM (the "everything frozen after delete" bug).
#[derive(Clone, Debug, PartialEq)]
pub enum RowMenu {
    Conversation(String),
    Folder(String),
    Note { note_id: String, page: NoteMenuPage },
    ThreadNote { note_id: String, thread_id: String },
    Space(String),
}

/// A note menu page belongs to the active selection and is discarded on close.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoteMenuPage {
    Actions,
    Move,
    ConfirmDelete,
}

// The attribute toggles sitting in the notes search field. Additive: a note has
// to clear every one that is on. `thread` is the odd one out, it swaps the feed
// to threads rather than narrowing the notes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NoteFilters {
    pub voice: bool,
    pub reminder: bool,
    pub document: bool,
    pub thread: bool,
}

impl NoteFilters {
    pub fn is_empty(self) -> bool {
        !self.voice && !self.reminder && !self.document && !self.thread
    }

    pub fn count(self) -> usize {
        [self.voice, self.reminder, self.document, self.thread]
            .into_iter()
            .filter(|on| *on)
            .count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    NotesList,
    NoteDetail { note_id: String },
    ThreadDetail { thread_id: String },
    Chat { conversation_id: Option<String> },
    // A conversation with Hermes; None until its first message opens one.
    HermesChat { session_id: Option<String> },
    // Hermes' scheduled tasks, and one of them with its last result.
    HermesJobs,
    HermesJob { job_id: String },
    // Read-only view of someone else's share, opened from a link (0001)
    SharedView { code: String },
    Settings,
    SettingsSection(SettingsSection),
    SyncPairing,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub view: Signal<View>,
    pub sidebar_open: Signal<bool>,
    pub selected_folder_id: Signal<Option<String>>,
    pub recording_state: Signal<RecordingState>,
    pub folders_version: Signal<u32>,
    // Closed exceptions shared by both theme navigators and persisted locally.
    // An absent id is open, including newly created folders.
    pub collapsed_folders: Signal<HashSet<String>>,
    pub sliding_out: Signal<bool>,
    pub notes_version: Signal<u32>,
    pub current_note_id: Signal<Option<String>>,
    pub previous_view: Signal<Option<View>>,
    pub search_query: Signal<String>,
    pub note_filters: Signal<NoteFilters>,
    pub show_note_menu: Signal<bool>,
    pub note_delete_pending: Signal<Option<String>>,
    pub note_delete_error: Signal<Option<String>>,
    pub attachments_version: Signal<u32>,
    pub attachment_modal: Signal<Option<Attachment>>,
    pub show_chat_menu: Signal<bool>,
    pub show_thread_menu: Signal<bool>,
    // Opens the thread menu directly on its theme chooser (top-bar theme tap).
    pub show_thread_theme: Signal<bool>,
    // A command the + palette wants sent as the next chat message ("lance <alias>");
    // consumed and cleared by the chat input.
    pub pending_chat_input: Signal<Option<String>>,
    pub show_tools_menu: Signal<bool>,
    pub show_mention_menu: Signal<bool>,
    pub show_note_tools_menu: Signal<bool>,
    // The agent the note + palette wants run on the open note's text; consumed and
    // cleared by NoteActions, which owns the run and its approval cards.
    pub pending_note_agent: Signal<Option<PaletteAgent>>,
    // Per-chat web-search toggle (mirrors chat_scope: restored on open, persisted
    // per conversation). Default OFF; the composer "+" menu flips it.
    pub chat_web: Signal<bool>,
    pub sidebar_tab: Signal<SidebarTab>,
    pub show_folder_picker: Signal<bool>,
    pub chat_scope: Signal<Option<ChatScope>>,
    // Scope a brand-new chat should adopt (e.g. opened from a folder); consumed
    // and cleared by the chat view when it creates the conversation.
    pub pending_chat_scope: Signal<Option<ChatScope>>,
    pub detail_folder_id: Signal<Option<String>>,
    pub ai_consent: Signal<Option<bool>>,
    pub current_lang: Signal<String>,
    pub transcription_jobs: Signal<HashMap<String, VecDeque<Job>>>,
    pub summary_runs: Signal<SummaryRuns>,
    pub transcription_done_badge: Signal<usize>,
    pub audio_import_requested: Signal<bool>,
    pub sync_data_version: Signal<u64>,
    pub row_menu: Signal<Option<RowMenu>>,
    // Where the finger was when the row menu opened, in client pixels. The menu
    // grows out of that point instead of a fixed corner.
    pub row_menu_at: Signal<(f64, f64)>,
    pub view_history: Signal<Vec<View>>,
    pub view_future: Signal<Vec<View>>,
    pub history_nav: Signal<bool>,
    pub picker_kb_up: Signal<u32>,
    pub picker_kb_down: Signal<u32>,
    pub picker_kb_commit: Signal<u32>,
    // Source id a menu asked to share; a note opens its share sheet, a
    // thread's ShareSection scrolls into view, publishes and copies the link.
    pub share_request: Signal<Option<String>>,
    // The open Hermes conversation's models (read from Hermes) and the one
    // picked for it, None following Hermes' default. Shared by the top bar,
    // which shows and changes it, and the chat, which sends with it.
    pub hermes_models: Signal<Option<ModelOptions>>,
    pub hermes_pick: Signal<Option<(String, String)>>,
    pub hermes_effort: Signal<Option<String>>,
    // Bumped when the notes chat's model or level is picked: the "+" menu
    // and the empty chat re-read it.
    pub chat_model_version: Signal<u32>,
    // What the next Hermes question carries: filled by the "+" menus and by
    // a note's "Send to Hermes", emptied when the question leaves.
    pub hermes_attachments: Signal<Vec<HermesAttachment>>,
    // Why the last attachment did not make it, shown above the field.
    pub hermes_attach_error: Signal<Option<String>>,
    // The skills on Hermes, read when its chat opens; None while reading.
    pub hermes_skills: Signal<Option<Result<Vec<HermesSkill>, HermesError>>>,
    // Hermes' scheduled tasks as last read, shared by the list, a task's
    // screen and the top bar; None before the first read.
    pub hermes_jobs: Signal<Option<Result<Vec<HermesJob>, HermesError>>>,
    // The "+" of the tasks list opens the new-task sheet.
    pub hermes_job_form: Signal<bool>,
    pub show_job_menu: Signal<bool>,
    // The "…" of the Hermes chat.
    pub show_hermes_menu: Signal<bool>,
}

impl AppState {
    /// Single invalidation point for DB-backed lists that stay mounted (the drawer
    /// panel never unmounts on mobile): every conversation mutation calls this
    /// instead of bumping ad-hoc version signals.
    pub fn invalidate_data(&mut self) {
        self.sync_data_version.set((self.sync_data_version)() + 1);
    }

    pub fn new(consent: Option<bool>, lang: String) -> Self {
        Self {
            view: Signal::new(View::NotesList),
            sidebar_open: Signal::new(false),
            selected_folder_id: Signal::new(None),
            recording_state: Signal::new(RecordingState::Idle),
            folders_version: Signal::new(0),
            collapsed_folders: Signal::new(HashSet::new()),
            sliding_out: Signal::new(false),
            notes_version: Signal::new(0),
            current_note_id: Signal::new(None),
            previous_view: Signal::new(None),
            search_query: Signal::new(String::new()),
            note_filters: Signal::new(NoteFilters::default()),
            show_note_menu: Signal::new(false),
            note_delete_pending: Signal::new(None),
            note_delete_error: Signal::new(None),
            attachments_version: Signal::new(0),
            attachment_modal: Signal::new(None),
            show_chat_menu: Signal::new(false),
            show_thread_menu: Signal::new(false),
            show_thread_theme: Signal::new(false),
            pending_chat_input: Signal::new(None),
            show_tools_menu: Signal::new(false),
            show_mention_menu: Signal::new(false),
            show_note_tools_menu: Signal::new(false),
            pending_note_agent: Signal::new(None),
            chat_web: Signal::new(false),
            sidebar_tab: Signal::new(SidebarTab::Notes),
            show_folder_picker: Signal::new(false),
            chat_scope: Signal::new(None),
            pending_chat_scope: Signal::new(None),
            detail_folder_id: Signal::new(None),
            ai_consent: Signal::new(consent),
            current_lang: Signal::new(lang),
            transcription_jobs: Signal::new(HashMap::new()),
            summary_runs: Signal::new(HashMap::new()),
            transcription_done_badge: Signal::new(0),
            audio_import_requested: Signal::new(false),
            sync_data_version: Signal::new(0),
            row_menu: Signal::new(None),
            row_menu_at: Signal::new((0.0, 0.0)),
            view_history: Signal::new(Vec::new()),
            view_future: Signal::new(Vec::new()),
            history_nav: Signal::new(false),
            picker_kb_up: Signal::new(0),
            picker_kb_down: Signal::new(0),
            picker_kb_commit: Signal::new(0),
            share_request: Signal::new(None),
            hermes_models: Signal::new(None),
            hermes_pick: Signal::new(None),
            hermes_effort: Signal::new(None),
            chat_model_version: Signal::new(0),
            hermes_attachments: Signal::new(Vec::new()),
            hermes_attach_error: Signal::new(None),
            hermes_skills: Signal::new(None),
            hermes_jobs: Signal::new(None),
            hermes_job_form: Signal::new(false),
            show_job_menu: Signal::new(false),
            show_hermes_menu: Signal::new(false),
        }
    }
}
