use super::bar::BAR_ID;
use super::{clock, ChapterMark};
use crate::application::i18n::{t, t_args};
use crate::infrastructure::platform::haptic;
use crate::ui::hooks::chapter_scroll::Spot;
use crate::ui::hooks::chapter_wheel::{
    build_chapter_wheel, use_chapter_wheel, WheelEvent,
};
use crate::ui::icons::IconArrowUp;
use crate::ui::AppState;
use dioxus::prelude::*;
use std::rc::Rc;

/// Shared with the wheel script, which also finds `<PANEL_ID>-scrim`.
const PANEL_ID: &str = "chapter-wheel";
/// Rows past this one appear together, so a long list never trails in.
const STAGGER_ROWS: usize = 12;

/// The glass panel the reading pill opens into: the note's top, every
/// chapter, then its end, turned like a wheel under a lens, with the rail of
/// chapter numbers beside it. The script (chapter_wheel.ts) runs it all and
/// folds it back into the pill; `on_done` then unmounts it.
#[component]
pub fn ChapterWheel(
    marks: Rc<[ChapterMark]>,
    current: usize,
    /// The chapter the audio is in, and whether it plays or is paused.
    live: Option<usize>,
    playing: bool,
    on_pick: EventHandler<Spot>,
    on_done: EventHandler<()>,
) -> Element {
    let app: AppState = use_context();
    let lang = (app.current_lang)();
    let script = use_hook(|| {
        build_chapter_wheel(
            PANEL_ID,
            BAR_ID,
            &t(&lang, "reading-scrub-chapter"),
        )
    });
    let on_event = use_callback(move |event: WheelEvent| match event {
        WheelEvent::Tick | WheelEvent::Down => haptic("selection"),
        WheelEvent::Pick(Some(spot)) => {
            haptic("light");
            on_pick.call(spot);
        }
        WheelEvent::Pick(None) => haptic("soft"),
        WheelEvent::Done => on_done.call(()),
    });
    use_chapter_wheel(script, on_event);

    let start = t(&lang, "reading-note-start");
    let end = t(&lang, "reading-note-end");
    let head = marks.get(current).cloned();
    let timed = marks.first().is_some_and(|m| m.timed);

    rsx! {
        div {
            id: "{PANEL_ID}-scrim",
            class: "chapter-wheel-scrim fixed inset-0 z-40 bg-stone-900/20",
        }
        div {
            id: PANEL_ID,
            class: "chapter-wheel glass-panel fixed z-50 overflow-hidden",
            role: "dialog",
            aria_label: t(&lang, "reading-chapters"),
            div { class: "chapter-wheel-inner",
                // The pill again, at its place: a tap folds the panel back.
                button {
                    class: "w-full flex items-center gap-2 h-11 pl-4 pr-4 text-left",
                    "data-wheel": "close",
                    aria_label: t(&lang, "reading-close"),
                    if timed {
                        span {
                            class: "w-10 shrink-0 text-xs tabular-nums font-medium text-ios-orange-dark",
                            "data-head": "clock",
                            {head.as_ref().map(|m| clock(m.start_ms)).unwrap_or_default()}
                        }
                    }
                    span {
                        class: "flex-1 min-w-0 truncate text-sm font-medium text-stone-900",
                        "data-head": "title",
                        {head.as_ref().map(|m| m.chapter.title.clone()).unwrap_or_default()}
                    }
                    span {
                        class: "text-xs tabular-nums text-stone-400",
                        "data-head": "count",
                        "{current + 1}/{marks.len()}"
                    }
                    span { class: "inline-block w-1.5 h-1.5 ml-1 mt-1 border-l-[1.5px] border-t-[1.5px] border-stone-400 rotate-45" }
                }
                div { class: "h-px mx-4 bg-stone-900/10" }
                div {
                    class: "relative flex gap-1.5 pl-1.5 pr-2 pt-1.5 pb-2",
                    "data-wheel": "body",
                    div { class: "chapter-wheel-box", "data-wheel": "box",
                        div { class: "chapter-wheel-lens", "data-wheel": "lens" }
                        div { class: "chapter-wheel-list", "data-wheel": "list",
                            button {
                                class: "chapter-row w-full flex items-center gap-3 min-h-[44px] px-3 rounded-2xl text-left",
                                "data-n": "-1",
                                "data-title": "{start}",
                                "data-clock": "",
                                span { class: "wheel-clk w-11 shrink-0 flex text-stone-400",
                                    IconArrowUp { size: 12 }
                                }
                                span { class: "wheel-t block flex-1 min-w-0 truncate text-[15px] text-stone-900",
                                    "{start}"
                                }
                            }
                            for mark in marks.iter() {
                                {
                                    let n = mark.n;
                                    let at = if mark.timed { clock(mark.start_ms) } else { String::new() };
                                    let minutes = ((mark.len_ms + 30_000) / 60_000).max(1).to_string();
                                    rsx! {
                                        button {
                                            key: "{n}",
                                            class: "chapter-row w-full flex items-start gap-3 min-h-[52px] py-2.5 px-3 rounded-2xl text-left",
                                            style: "--i: {(n + 1).min(STAGGER_ROWS)}",
                                            "data-n": "{n}",
                                            "data-title": "{mark.chapter.title}",
                                            "data-clock": "{at}",
                                            "data-current": (n == current).then_some("true"),
                                            span { class: "wheel-clk w-11 shrink-0 pt-0.5 text-xs tabular-nums font-medium text-stone-400",
                                                if mark.timed { "{at}" } else { "{n + 1}" }
                                            }
                                            span { class: "flex-1 min-w-0",
                                                span { class: "wheel-t block truncate text-[15px] text-stone-900",
                                                    "{mark.chapter.title}"
                                                }
                                                if !mark.chapter.summary.is_empty() {
                                                    span { class: "block mt-0.5 truncate text-xs text-stone-500",
                                                        "{mark.chapter.summary}"
                                                    }
                                                }
                                            }
                                            if live == Some(n) {
                                                span {
                                                    class: "chapter-wave shrink-0 mt-1",
                                                    "data-playing": playing.then_some("true"),
                                                    i {}
                                                    i {}
                                                    i {}
                                                }
                                            }
                                            if mark.timed {
                                                span { class: "shrink-0 pt-0.5 text-xs tabular-nums text-stone-400",
                                                    {t_args(&lang, "reading-minutes", &[("n", &minutes)])}
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            button {
                                class: "chapter-row w-full flex items-center gap-3 min-h-[44px] px-3 rounded-2xl text-left",
                                style: "--i: {(marks.len() + 1).min(STAGGER_ROWS)}",
                                "data-n": "-2",
                                "data-title": "{end}",
                                "data-clock": "",
                                span { class: "wheel-clk w-11 shrink-0 flex text-stone-400",
                                    span { class: "flex rotate-180", IconArrowUp { size: 12 } }
                                }
                                span { class: "wheel-t block flex-1 min-w-0 truncate text-[15px] text-stone-900",
                                    "{end}"
                                }
                            }
                        }
                    }
                    div { class: "chapter-wheel-rail", "data-wheel": "rail",
                        div { class: "chapter-wheel-bead glass-disc", "data-wheel": "bead" }
                        span { "data-slot": "-1", IconArrowUp { size: 12 } }
                        for mark in marks.iter() {
                            span { key: "{mark.n}", "data-slot": "{mark.n}", "{mark.n + 1}" }
                        }
                        span { "data-slot": "-2",
                            span { class: "flex rotate-180", IconArrowUp { size: 12 } }
                        }
                    }
                    div { class: "chapter-wheel-bubble", "data-wheel": "bubble",
                        div { class: "flex items-center gap-2",
                            span {
                                class: "text-[11px] font-semibold tabular-nums text-ios-orange-dark",
                                "data-bubble": "n",
                            }
                            span {
                                class: "text-[11px] tabular-nums text-stone-400",
                                "data-bubble": "clock",
                            }
                        }
                        p {
                            class: "mt-0.5 text-[15px] font-semibold leading-snug text-stone-900 line-clamp-2",
                            "data-bubble": "title",
                        }
                    }
                }
            }
        }
    }
}
