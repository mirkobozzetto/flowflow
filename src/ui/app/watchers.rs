use crate::application::note_persistence::append_transcription_to_note;
use crate::application::summary_jobs::SummaryJobs;
use crate::application::transcription_manager::{
    job_needs_screen_on, JobStatus, TranscriptionManager,
};
use crate::infrastructure::persistence::Database;
use crate::infrastructure::sync::engine::SyncEngine;
use crate::ui::{AppState, View};
use dioxus::prelude::*;
use std::sync::Arc;

pub fn use_transcription_watcher(
    manager: TranscriptionManager,
    db: Signal<Arc<Database>>,
    engine: Signal<Arc<SyncEngine>>,
    app: AppState,
) {
    use_future(move || {
        let manager = manager.clone();
        let db = db();
        let mut app = app;
        async move {
            // Auto-lock would background the app: a local job pauses, a Soniox
            // upload is cut. iOS re-enables it on every return to the
            // foreground, so it is asserted on each tick while a job runs, not
            // only once.
            let mut awake = false;
            loop {
                let snap = manager.snapshot();
                if *app.transcription_jobs.peek() != snap {
                    app.transcription_jobs.set(snap.clone());
                }
                let running = job_needs_screen_on(&snap);
                if running || awake {
                    crate::infrastructure::platform::keep_screen_awake(running);
                    awake = running;
                }
                let current = (app.current_note_id)();
                let viewing_note =
                    matches!((app.view)(), View::NoteDetail { .. });
                for (note_id, q) in snap.iter() {
                    let is_done = matches!(
                        q.front().map(|j| &j.status),
                        Some(JobStatus::Done(_))
                    );
                    let is_open = viewing_note
                        && current.as_deref() == Some(note_id.as_str());
                    if !is_done || is_open {
                        continue;
                    }
                    let Some((transcript, audio_id)) =
                        manager.take_done(note_id)
                    else {
                        continue;
                    };
                    if let Some(aid) = &audio_id {
                        if let Err(e) =
                            db.set_audio_transcript(aid, &transcript)
                        {
                            crate::infrastructure::platform::device_log(
                                &format!("[words] {aid}: not stored: {e}"),
                            );
                        }
                    }
                    append_transcription_to_note(
                        &db,
                        note_id,
                        &transcript.text(),
                    );
                    app.notes_version.set((app.notes_version)() + 1);
                    app.transcription_done_badge
                        .set((app.transcription_done_badge)() + 1);
                    engine.peek().schedule_debounced();
                }
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    700,
                ))
                .await;
            }
        }
    });
}

/// Mirrors the summaries running or failed into the app, for the note and its
/// card in the list.
pub fn use_summary_watcher(jobs: SummaryJobs, app: AppState) {
    use_future(move || {
        let mut runs = jobs.subscribe();
        let mut app = app;
        async move {
            loop {
                let snap = runs.borrow_and_update().clone();
                app.summary_runs.set(snap);
                if runs.changed().await.is_err() {
                    return;
                }
            }
        }
    });
}

pub fn use_sync_watcher(
    engine: Signal<Arc<SyncEngine>>,
    app: AppState,
    mut restore_locked: Signal<bool>,
    mut index_rebuilding: Signal<bool>,
) {
    use_future(move || {
        let mut app = app;
        async move {
            let mut last_seen = engine.peek().data_version();
            loop {
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    400,
                ))
                .await;
                let lock_now =
                    crate::application::backup::restore_lock_active();
                if *restore_locked.peek() != lock_now {
                    restore_locked.set(lock_now);
                }
                let rebuilding =
                    crate::application::backup::restore_recovery_window_active()
                        && crate::infrastructure::sync::reconcile::reconcile_running(
                        );
                if *index_rebuilding.peek() != rebuilding {
                    index_rebuilding.set(rebuilding);
                }
                let current_view = (app.view)();
                if crate::ui::sync::pending_pairing_uri_exists()
                    && current_view != View::SyncPairing
                {
                    app.previous_view.set(Some(current_view));
                    app.view.set(View::SyncPairing);
                }
                let current = engine.peek().data_version();
                if current == last_seen {
                    continue;
                }
                last_seen = current;
                app.sync_data_version.set(current);
                app.notes_version.set((app.notes_version)() + 1);
                app.folders_version.set((app.folders_version)() + 1);
                app.attachments_version.set((app.attachments_version)() + 1);
            }
        }
    });
}

/// One-gesture capture: the Control Center / Lock Screen / Action Button
/// control opens the app on flowflow://record; this watcher drains that
/// deep link and starts a new voice recording as if the mic button was
/// tapped. Only from a quiet state - never steals an ongoing recording.
pub fn use_record_deeplink_watcher(
    app: AppState,
    recorder: Signal<
        Arc<std::sync::Mutex<crate::infrastructure::audio::AudioRecorder>>,
    >,
) {
    use crate::infrastructure::audio::RecordingState;
    use_future(move || {
        let mut app = app;
        async move {
            // Debug-only self-test: FLOWFLOW_VOICE_PROBE=1 opens a new note
            // and starts a take by itself, so the voice timeline can be
            // checked from a log line without a finger on the screen.
            let mut probe = cfg!(debug_assertions)
                && std::env::var_os("FLOWFLOW_VOICE_PROBE").is_some();
            loop {
                if probe {
                    probe = false;
                    futures_timer::Delay::new(
                        std::time::Duration::from_millis(1500),
                    )
                    .await;
                    crate::infrastructure::sync::deeplink::push(
                        "flowflow://record".to_string(),
                    );
                    spawn(async move {
                        futures_timer::Delay::new(
                            std::time::Duration::from_millis(3500),
                        )
                        .await;
                        std::process::exit(0);
                    });
                }
                #[cfg(target_os = "ios")]
                let group_flag =
                    crate::infrastructure::platform::ios::take_pending_record();
                #[cfg(not(target_os = "ios"))]
                let group_flag = false;
                if group_flag
                    || crate::infrastructure::sync::deeplink::take_matching(
                        "flowflow://record",
                    )
                    .is_some()
                {
                    let state = (app.recording_state)();
                    let quiet = state == RecordingState::Idle
                        || matches!(state, RecordingState::Error(_))
                        || matches!(state, RecordingState::Transcribed { .. });
                    if quiet
                        && !crate::application::backup::restore_lock_active()
                    {
                        app.current_note_id.set(None);
                        crate::ui::recording::start_recording(recorder, app);
                        // Empty-id NoteDetail = the new-note composer: the
                        // send button turns the take into a note and the
                        // user STAYS on it (not dumped on the list). Bounce
                        // through NotesList first: a NoteDetail already on
                        // screen would otherwise keep its mounted state.
                        app.view.set(View::NotesList);
                        futures_timer::Delay::new(
                            std::time::Duration::from_millis(30),
                        )
                        .await;
                        app.view.set(View::NoteDetail {
                            note_id: String::new(),
                        });
                    }
                }
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    300,
                ))
                .await;
            }
        }
    });
}

/// Debug builds only: a `shot` file next to the store names a screen to set
/// up for the App Store screenshots (scripts/capture-screenshots.sh): the
/// simulator runs headless and cannot be tapped, and a URL would raise an
/// "Open in FlowFlow?" alert. home, record, menu, note, edit (the note with
/// its title focused), chat, settings (`section=account|ai|transcription|
/// connections`), hermes (the latest Hermes conversation),
/// hermes-new, tap (`selector=<css>` or the button showing `label=<text>`
/// clicked, the screen kept). Lines after
/// the screen: `photo=<file next to the store>` attached to the Hermes
/// question, `text=<words>` typed in its field.
#[cfg(debug_assertions)]
pub fn use_screenshot_watcher(app: AppState, db: Signal<Arc<Database>>) {
    use_future(move || {
        let mut app = app;
        async move {
            loop {
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    300,
                ))
                .await;
                let file = crate::infrastructure::persistence::db_path()
                    .with_file_name("shot");
                let Ok(shot) = std::fs::read_to_string(&file) else {
                    continue;
                };
                let _ = std::fs::remove_file(&file);
                let mut lines = shot.lines();
                let screen = lines.next().unwrap_or_default().trim();
                let args: Vec<(&str, &str)> =
                    lines.filter_map(|l| l.split_once('=')).collect();
                let arg = |key: &str| {
                    args.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
                };
                if screen == "record" {
                    crate::infrastructure::sync::deeplink::push(
                        "flowflow://record".to_string(),
                    );
                    continue;
                }
                // A tap on what is on screen, for the previews: no reset.
                if screen == "tap" {
                    if let Some(selector) = arg("selector") {
                        dioxus::document::eval(&format!(
                            "document.querySelector({selector:?})?.click();"
                        ));
                    }
                    // The innermost button whose text holds the label.
                    if let Some(label) = arg("label") {
                        dioxus::document::eval(&format!(
                            "[...document.querySelectorAll('button')].reverse().find(b => b.textContent.includes({label:?}))?.click();"
                        ));
                    }
                    continue;
                }
                let note = db
                    .peek()
                    .list_notes()
                    .ok()
                    .and_then(|notes| notes.into_iter().next())
                    .map(|n| n.id);
                let chat = db
                    .peek()
                    .list_conversations()
                    .ok()
                    .and_then(|c| c.into_iter().next())
                    .map(|c| c.id);
                app.sidebar_open.set(screen == "menu");
                app.show_tools_menu.set(false);
                app.show_note_tools_menu.set(false);
                app.hermes_attachments.set(Vec::new());
                // Through the list first, so a mounted detail is rebuilt.
                app.view.set(View::NotesList);
                futures_timer::Delay::new(std::time::Duration::from_millis(60))
                    .await;
                match screen {
                    "note" | "edit" => {
                        if let Some(note_id) = note {
                            app.view.set(View::NoteDetail { note_id });
                        }
                        if screen == "edit" {
                            futures_timer::Delay::new(
                                std::time::Duration::from_millis(400),
                            )
                            .await;
                            dioxus::document::eval(
                                "document.querySelector('.note-title-field')?.focus();",
                            );
                        }
                    }
                    "chat" => app.view.set(View::Chat {
                        conversation_id: chat,
                    }),
                    "settings" => {
                        use crate::ui::state::SettingsSection as S;
                        app.view.set(
                            match arg("section").unwrap_or_default() {
                                "account" => View::SettingsSection(S::Account),
                                "ai" => View::SettingsSection(S::Intelligence),
                                "transcription" => {
                                    View::SettingsSection(S::Transcription)
                                }
                                "connections" => {
                                    View::SettingsSection(S::Connections)
                                }
                                _ => View::Settings,
                            },
                        );
                    }
                    "hermes" | "hermes-new" => {
                        let latest = db
                            .peek()
                            .list_hermes_conversations()
                            .ok()
                            .and_then(|c| c.into_iter().next())
                            .map(|c| c.id);
                        app.view.set(View::HermesChat {
                            session_id: latest.filter(|_| screen == "hermes"),
                        });
                        if let Some(name) = arg("photo") {
                            if let Ok(jpeg) =
                                std::fs::read(file.with_file_name(name))
                            {
                                app.hermes_attachments.set(vec![
                                    crate::application::hermes_message::Attachment::Photo {
                                        name: name.to_string(),
                                        jpeg,
                                    },
                                ]);
                            }
                        }
                        if let Some(text) = arg("text") {
                            app.pending_chat_input.set(Some(text.to_string()));
                        }
                    }
                    _ => {}
                }
            }
        }
    });
}

/// A tapped share link (flowflow://share/{code}) opens the read-only view.
/// Same mailbox as the record deep link, scoped by prefix.
pub fn use_share_deeplink_watcher(app: AppState, db: Signal<Arc<Database>>) {
    use crate::application::hermes_chat;
    use crate::domain::share::{parse_share_link, SHARE_LINK_PREFIX};
    use crate::domain::space::{parse_space_link, SPACE_LINK_PREFIX};
    use crate::ui::state::SettingsSection;
    use_future(move || {
        let mut app = app;
        async move {
            loop {
                if let Some(uri) =
                    crate::infrastructure::sync::deeplink::take_matching(
                        SHARE_LINK_PREFIX,
                    )
                {
                    if let Some(code) = parse_share_link(&uri) {
                        app.previous_view.set(Some(View::NotesList));
                        app.view.set(View::SharedView {
                            code: code.to_string(),
                        });
                    }
                }
                // A space link JOINS instead of opening a snapshot: tapping an
                // invite in a message is the whole onboarding path.
                if let Some(uri) =
                    crate::infrastructure::sync::deeplink::take_matching(
                        SPACE_LINK_PREFIX,
                    )
                {
                    if let Some(code) = parse_space_link(&uri) {
                        match crate::application::space::join(&db(), code).await
                        {
                            Ok(_) => {
                                app.folders_version
                                    .set((app.folders_version)() + 1);
                                app.notes_version
                                    .set((app.notes_version)() + 1);
                            }
                            Err(e) => eprintln!("[space] join deeplink: {e}"),
                        }
                    }
                }
                // Before the QR code below, whose prefix they share.
                if let Some(uri) =
                    crate::infrastructure::sync::deeplink::take_matching(
                        crate::application::hermes_jobs::JOB_LINK_PREFIX,
                    )
                {
                    crate::ui::hermes_jobs::open_linked(app, &db(), &uri).await;
                }
                if let Some(uri) =
                    crate::infrastructure::sync::deeplink::take_matching(
                        hermes_chat::CHAT_LINK_PREFIX,
                    )
                {
                    let session = url::Url::parse(&uri).ok().and_then(|u| {
                        u.query_pairs()
                            .find(|(k, _)| k == "session")
                            .map(|(_, v)| v.into_owned())
                    });
                    if let Some(session_id) = session {
                        app.sidebar_open.set(false);
                        app.view.set(View::HermesChat {
                            session_id: Some(session_id),
                        });
                    }
                }
                // A scanned Hermes QR code fills the Hermes card; nothing is
                // saved until the person taps Test, since any link can say so.
                if let Some(uri) =
                    crate::infrastructure::sync::deeplink::take_matching(
                        hermes_chat::LINK_PREFIX,
                    )
                {
                    if let Some((url, key)) = hermes_chat::parse_link(&uri) {
                        crate::ui::settings::hermes::offer_link(url, key);
                        app.sidebar_open.set(false);
                        app.view.set(View::SettingsSection(
                            SettingsSection::Connections,
                        ));
                    }
                }
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    500,
                ))
                .await;
            }
        }
    });
}

/// One deletion-alignment pass at boot (proposal 0001, lifecycle rule 3):
/// kept notes whose author deleted the original are removed (note +
/// embeddings); dead shares grey their provenance out. Cheap when the device
/// holds no kept content; network errors change nothing.
pub fn use_share_align_watcher(app: AppState, db: Signal<Arc<Database>>) {
    use_future(move || {
        let mut app = app;
        async move {
            let database = db();
            if database.all_provenance_codes().is_empty() {
                return;
            }
            let events =
                crate::application::sharing::align_kept_content(&database)
                    .await;
            if !events.is_empty() {
                app.notes_version.set((app.notes_version)() + 1);
            }
        }
    });
}

/// Drain the share-extension inbox (app group): shared text/URLs become
/// notes, shared documents ride the attachment pipeline. Cheap poll - the
/// directory is empty or absent almost always.
#[allow(unused_variables)]
pub fn use_share_inbox_watcher(app: AppState, db: Signal<Arc<Database>>) {
    #[cfg(target_os = "ios")]
    use_future(move || {
        let mut app = app;
        async move {
            loop {
                let inbox =
                    crate::infrastructure::platform::ios::app_group_inbox_dir();
                if let Some(inbox) = inbox {
                    let pending = std::fs::read_dir(&inbox)
                        .map(|mut d| {
                            d.any(|e| {
                                e.ok()
                                    .map(|e| {
                                        e.path()
                                            .extension()
                                            .and_then(|x| x.to_str())
                                            == Some("json")
                                    })
                                    .unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);
                    if pending {
                        let db = db();
                        let n =
                            crate::application::share_inbox::drain(&db, &inbox)
                                .await;
                        if n > 0 {
                            app.notes_version.set((app.notes_version)() + 1);
                            app.attachments_version
                                .set((app.attachments_version)() + 1);
                        }
                    }
                }
                futures_timer::Delay::new(std::time::Duration::from_millis(
                    2000,
                ))
                .await;
            }
        }
    });
}

/// Keep joined spaces fresh (proposal 0002 T13), and claim the ones a paired
/// device joined. The 30 s floor lives in `pull_all_due`, so this loop only
/// decides how often to ASK; a pull with nothing to report costs one round
/// trip, not a transfer.
pub fn use_space_pull_watcher(app: AppState, db: Signal<Arc<Database>>) {
    use_future(move || {
        let mut app = app;
        async move {
            loop {
                let database = db();
                let changed =
                    crate::application::space::pull_all_due(&database).await;
                if changed > 0 {
                    app.notes_version.set((app.notes_version)() + 1);
                    app.folders_version.set((app.folders_version)() + 1);
                }
                futures_timer::Delay::new(std::time::Duration::from_secs(30))
                    .await;
            }
        }
    });
}

pub fn use_picker_reset_on_view(app: AppState) {
    use_effect(move || {
        let _ = (app.view)();
        let mut app = app;
        app.show_folder_picker.set(false);
    });
}

pub fn use_history_tracker(app: AppState) {
    let mut last_view = use_signal(|| app.view.peek().clone());
    use_effect(move || {
        let v = (app.view)();
        let prev = last_view.peek().clone();
        if v == prev {
            return;
        }
        last_view.set(v);
        let mut app = app;
        if *app.history_nav.peek() {
            app.history_nav.set(false);
            return;
        }
        let mut history = app.view_history.write();
        history.push(prev);
        if history.len() > 20 {
            history.remove(0);
        }
        drop(history);
        app.view_future.write().clear();
    });
}
