mod app;
mod chat;
mod clipboard;
mod composer;
pub(crate) mod delete_confirm;
mod folder_navigation;
pub(crate) mod hermes_jobs;
pub mod hooks;
pub mod icons;
mod keyboard;
pub(crate) mod kit;
mod notes;
mod onboarding;
mod recording;
mod settings;
pub(crate) mod sf_icon;
mod shared;
mod sidebar;
mod state;
mod sync;
mod thread;

pub use chat::{md_blocks, md_to_html, MdBlock};
pub use state::{
    AppState, NoteFilters, NoteMenuPage, RowMenu, SettingsSection, SidebarTab,
    View,
};

use dioxus::prelude::*;

use app::consent::ConsentScreen;
use app::restore_lock::RestoreLockScreen;
use app::{
    load_consent, load_lang, use_app_contexts, use_history_tracker,
    use_picker_reset_on_view, use_record_deeplink_watcher,
    use_share_align_watcher, use_share_deeplink_watcher,
    use_share_inbox_watcher, use_space_pull_watcher, use_summary_watcher,
    use_sync_watcher, use_transcription_watcher, AppContexts, AppRouter,
};

#[component]
pub fn App() -> Element {
    let AppContexts {
        db,
        engine,
        recorder,
        manager,
        summaries,
        restore_locked,
        index_rebuilding,
    } = use_app_contexts();

    let app = use_context_provider(|| {
        let d = db();
        let mut app = AppState::new(load_consent(&d), load_lang(&d));
        app.collapsed_folders
            .set(folder_navigation::load_closed_folders(&d));
        app
    });

    use_transcription_watcher(manager.clone(), db, engine, app);
    use_summary_watcher(summaries, app);
    use_sync_watcher(engine, app, restore_locked, index_rebuilding);
    use_picker_reset_on_view(app);
    use_history_tracker(app);
    use_record_deeplink_watcher(app, recorder);
    use_share_inbox_watcher(app, db);
    use_share_align_watcher(app, db);
    use_space_pull_watcher(app, db);
    use_share_deeplink_watcher(app, db);
    #[cfg(debug_assertions)]
    app::use_screenshot_watcher(app, db);

    #[cfg(target_os = "macos")]
    keyboard::use_macos_shortcuts(app);
    keyboard::use_keyboard_inset();

    rsx! {
        document::Stylesheet { href: asset!("/assets/tailwind.css") }

        if restore_locked() {
            RestoreLockScreen {}
        } else if (app.ai_consent)().is_none() {
            ConsentScreen {}
        } else {
            AppRouter { index_rebuilding }
        }
    }
}
