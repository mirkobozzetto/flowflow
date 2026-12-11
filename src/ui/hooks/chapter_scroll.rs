use crate::infrastructure::platform::haptic;
use dioxus::document::Eval;
use dioxus::prelude::*;
use std::time::{Duration, Instant};

const CHAPTER_SCROLL_JS: &str = include_str!("chapter_scroll.js");
/// No tick this long after a jump: its smooth scroll crosses every chapter in
/// between, and the pick already gave its own tap.
const JUMP_QUIET: Duration = Duration::from_millis(900);

/// Where a jump from the chapter sheet lands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Top,
    Chapter(usize),
    End,
}

/// The chapter under the reading bar, and a way to scroll to one.
#[derive(Clone, Copy)]
pub struct ChapterScroll {
    pub current: Signal<usize>,
    eval: Signal<Option<Eval>>,
    jumped_at: Signal<Option<Instant>>,
    hushed: Signal<bool>,
}

impl ChapterScroll {
    /// Scroll to `spot`; a chapter lands right under the bar.
    pub fn jump(&self, spot: Spot) {
        let mut jumped_at = self.jumped_at;
        jumped_at.set(Some(Instant::now()));
        self.send(match spot {
            Spot::Top => -1,
            Spot::End => -2,
            Spot::Chapter(n) => n as i64,
        });
    }

    /// Scroll so word `word` of clip `audio_id` sits mid-screen.
    pub fn reveal(&self, audio_id: &str, word: usize) {
        let mut jumped_at = self.jumped_at;
        jumped_at.set(Some(Instant::now()));
        self.send(serde_json::json!({ "audio": audio_id, "word": word }));
    }

    /// No tick for the chapters crossed while `on`: the chapter wheel moves
    /// the note itself and ticks each row on its own.
    pub fn hush(&self, on: bool) {
        let mut hushed = self.hushed;
        hushed.set(on);
    }

    fn send(&self, msg: impl serde::Serialize) {
        if let Some(eval) = self.eval.peek().as_ref() {
            let _ = eval.send(msg);
        }
    }
}

// Kept apart from the hook (which needs a Dioxus runtime) so it is testable.
pub fn build_chapter_scroll(bar_id: &str) -> String {
    CHAPTER_SCROLL_JS.replace("__BAR__", bar_id)
}

pub fn use_chapter_scroll(bar_id: &'static str) -> ChapterScroll {
    let mut current = use_signal(|| 0usize);
    let mut eval: Signal<Option<Eval>> = use_signal(|| None);
    let jumped_at: Signal<Option<Instant>> = use_signal(|| None);
    let hushed = use_signal(|| false);
    use_future(move || async move {
        let mut channel = dioxus::document::eval(&build_chapter_scroll(bar_id));
        eval.set(Some(channel));
        // The first report only says where the note opened.
        let mut first = true;
        while let Ok(n) = channel.recv::<usize>().await {
            let quiet = *hushed.peek()
                || jumped_at.peek().is_some_and(|t| t.elapsed() < JUMP_QUIET);
            if !first && !quiet && n != *current.peek() {
                haptic("selection");
            }
            first = false;
            current.set(n);
        }
    });
    ChapterScroll {
        current,
        eval,
        jumped_at,
        hushed,
    }
}
