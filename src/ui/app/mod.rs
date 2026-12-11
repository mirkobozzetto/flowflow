mod animations;
mod boot;
mod contexts;
mod glass_burger;
mod router;
mod watchers;

pub(crate) mod consent;
pub(crate) mod fab;
// Back/forward history nav is wired only through the macOS keyboard shortcuts.
#[cfg(target_os = "macos")]
pub(crate) mod nav;
pub(crate) mod restore_lock;
pub(crate) mod top_bar;

pub use boot::{load_consent, load_lang};
pub use contexts::{use_app_contexts, AppContexts};
pub(crate) use glass_burger::native_glass;
pub use router::AppRouter;
#[cfg(debug_assertions)]
pub use watchers::use_screenshot_watcher;
pub use watchers::{
    use_history_tracker, use_picker_reset_on_view, use_record_deeplink_watcher,
    use_share_align_watcher, use_share_deeplink_watcher,
    use_share_inbox_watcher, use_space_pull_watcher, use_summary_watcher,
    use_sync_watcher, use_transcription_watcher,
};
