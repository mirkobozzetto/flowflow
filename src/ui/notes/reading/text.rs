use super::bar::ReadingBar;
use super::heading::ChapterHeading;
use super::pending::PendingBar;
use super::scrubber::NoteScrubber;
use super::{ChapterMark, TimedClip, PAINTED_JS, TEXT_SEGMENT};
use crate::application::chapters::generate_text_chapters;
use crate::domain::reading::{
    text_paragraphs, ChaptersAttempt, ChaptersStatus,
};
use crate::domain::summary::source_hash;
use crate::infrastructure::persistence::Database;
use crate::infrastructure::platform::device_log;
use crate::ui::chat::md_to_html;
use crate::ui::notes::playback::NotePlayer;
use dioxus::prelude::*;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// A long note without a timed recording: its text paragraphs under chapter
/// headings, with the pill and the scrubber of a recording, without times.
#[component]
pub fn TextReading(
    content: Signal<String>,
    local_note_id: Signal<String>,
    player: NotePlayer,
    on_edit: EventHandler<()>,
) -> Element {
    let db: Signal<Arc<Database>> = use_context();
    let mut version = use_signal(|| 0u32);
    let paragraphs = use_memo(move || text_paragraphs(&content()));
    let hash = use_memo(move || source_hash(&content()));
    let chapters = use_memo(move || {
        let _ = version();
        let id = local_note_id();
        (!id.is_empty())
            .then(|| db().text_chapters(&id, &hash()))
            .flatten()
    });
    let no_clips = use_memo(Vec::<TimedClip>::new);

    // That the pill and its chapters show on this device, and how fast, in
    // the device log: the proof on a Mac nobody drives.
    let created = use_hook(Instant::now);
    use_effect(move || {
        let count = paragraphs.read().len();
        let Some(shown) = chapters
            .read()
            .as_ref()
            .map(|c| c.iter().filter(|c| c.start_word < count).count())
        else {
            return;
        };
        let id = local_note_id.peek().clone();
        spawn(async move {
            let _ = document::eval(PAINTED_JS).await;
            device_log(&format!(
                "[reading] {id}: {count} text paragraphs, {shown} chapters shown in {} ms",
                created.elapsed().as_millis()
            ));
        });
    });

    // Made once per text: on the first opening, after an edit, or on a retry.
    // Not tied to this view, so leaving the note does not throw the answer
    // away.
    let mut tried = use_signal(HashSet::<String>::new);
    let mut attempt = use_signal(ChaptersAttempt::default);
    let mut retries = use_signal(|| 0u32);
    use_effect(move || {
        let _ = retries();
        let id = local_note_id();
        let h = hash();
        if id.is_empty()
            || chapters.read().is_some()
            || !tried.write().insert(h.clone())
        {
            return;
        }
        let paragraphs = paragraphs.read().clone();
        let db = db();
        dioxus::core::spawn_forever(async move {
            match generate_text_chapters(&db, &id, &paragraphs, &h).await {
                Ok(c) => {
                    device_log(&format!(
                        "[chapters] {id}: {} text chapters over {} paragraphs",
                        c.len(),
                        paragraphs.len()
                    ));
                    if let Ok(mut v) = version.try_write() {
                        *v += 1;
                    }
                }
                Err(e) => {
                    device_log(&format!("[chapters] {id}: {e}"));
                    if let Ok(mut a) = attempt.try_write() {
                        a.failed(&h);
                    }
                }
            }
        });
    });
    let retry = move |_| {
        attempt.write().retry();
        tried.write().remove(&*hash.peek());
        retries += 1;
    };
    let status = attempt.read().status(&hash(), chapters.read().is_some());

    let paragraphs = paragraphs.read();
    let marks: Rc<[ChapterMark]> = chapters
        .read()
        .as_deref()
        .unwrap_or_default()
        .iter()
        .filter(|c| c.start_word < paragraphs.len())
        .enumerate()
        .map(|(n, c)| ChapterMark {
            chapter: c.clone(),
            clip: 0,
            start_ms: 0,
            n,
            len_ms: 0,
            timed: false,
        })
        .collect();
    let with_bar = !marks.is_empty();

    rsx! {
        match status {
            ChaptersStatus::Ready if with_bar => rsx! {
                ReadingBar { marks: marks.clone(), clips: no_clips, player }
                NoteScrubber { marks: marks.clone() }
            },
            ChaptersStatus::Ready => rsx! {},
            ChaptersStatus::Making => rsx! { PendingBar { failed: false, on_retry: retry } },
            ChaptersStatus::Failed => rsx! { PendingBar { failed: true, on_retry: retry } },
        }
        div { class: if with_bar { "mt-2" } else { "mt-4" },
            for (i, text) in paragraphs.iter().enumerate() {
                div { key: "p{i}",
                    if let Some(mark) = marks.iter().find(|m| m.chapter.start_word == i).cloned() {
                        ChapterHeading { mark, first: i == 0 }
                    }
                    div {
                        class: TEXT_SEGMENT,
                        onclick: move |_| on_edit.call(()),
                        dangerous_inner_html: md_to_html(text),
                    }
                }
            }
        }
    }
}
