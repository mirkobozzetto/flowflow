use crate::application::i18n::t;
use crate::domain::reading::letter_motion;
use crate::infrastructure::platform::haptic;
use crate::ui::AppState;
use dioxus::prelude::*;

/// The pill in the reading bar's place while a note's chapters are made: a
/// thin rim turning round it, a warm gradient crossing the words and each
/// letter breathing at its own pace (styles: tailwind.css, `chapters-*`).
/// After a failure, a short line and a retry.
#[component]
pub fn PendingBar(failed: bool, on_retry: EventHandler<()>) -> Element {
    let app: AppState = use_context();
    let lang = (app.current_lang)();
    let making = t(&lang, "reading-chapters-making");
    // One box per letter, each on its own clock; a space alone in its box
    // would collapse.
    let letters: Vec<(usize, char, String)> = making
        .chars()
        .map(|c| if c == ' ' { '\u{a0}' } else { c })
        .enumerate()
        .map(|(i, c)| {
            let m = letter_motion(i);
            let style = format!(
                "--i: {i}; --s: {:.3}; --bd: {:.2}s; --bdl: -{:.2}s; --o: {:.2}; --od: {:.2}s; --odl: -{:.2}s",
                m.scale, m.breathe_s, m.breathe_offset_s, m.ink, m.ink_s, m.ink_offset_s
            );
            (i, c, style)
        })
        .collect();

    rsx! {
        div {
            class: "sticky z-10 -mx-4 px-4 pt-3 pb-2 bg-stone-100",
            style: "top: -0.75rem;",
            div { class: if failed { "chapters-glow" } else { "chapters-glow is-making" },
                div { class: "chapters-glow-halo" }
                div { class: "chapters-pill relative w-full h-11 rounded-full bg-warm-white border border-stone-200 shadow-card",
                    if failed {
                        div { class: "chapters-land absolute inset-0 flex items-center gap-2 pl-4 pr-1.5",
                            span { class: "flex-1 min-w-0 truncate text-sm text-stone-500",
                                {t(&lang, "reading-chapters-failed")}
                            }
                            button {
                                class: "pressable h-8 px-3 rounded-full text-sm font-semibold text-ios-orange-dark active:bg-ios-orange/10",
                                onclick: move |_| {
                                    haptic("light");
                                    on_retry.call(());
                                },
                                {t(&lang, "reading-chapters-retry")}
                            }
                        }
                    } else {
                        div {
                            class: "absolute inset-0 flex items-center justify-center px-5",
                            role: "status",
                            aria_label: "{making}",
                            span { class: "chapters-wave text-sm font-medium", aria_hidden: "true",
                                for (i, c, style) in letters {
                                    span { key: "{i}", class: "chapters-ch", style: "{style}", "{c}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
