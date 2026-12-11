use super::chapter_scroll::Spot;
use dioxus::prelude::*;

const CHAPTER_WHEEL_JS: &str = include_str!("chapter_wheel.js");

/// What the wheel script reports, for the haptics and the panel's life.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WheelEvent {
    /// A row reached the lens.
    Tick,
    /// A finger landed on the rail.
    Down,
    /// A row tapped, or the panel closed without one.
    Pick(Option<Spot>),
    /// Folded back into the pill: unmount the panel.
    Done,
}

/// Reads one message of the wheel script; rows say -1 for the note's top
/// and -2 for its end, as chapter_scroll does.
pub fn parse_wheel_event(msg: &serde_json::Value) -> Option<WheelEvent> {
    match msg {
        serde_json::Value::String(s) => match s.as_str() {
            "tick" => Some(WheelEvent::Tick),
            "down" => Some(WheelEvent::Down),
            "done" => Some(WheelEvent::Done),
            _ => None,
        },
        serde_json::Value::Object(o) => {
            let pick = o.get("pick")?;
            if pick.is_null() {
                return Some(WheelEvent::Pick(None));
            }
            let spot = match pick.as_i64()? {
                -1 => Spot::Top,
                -2 => Spot::End,
                n => Spot::Chapter(usize::try_from(n).ok()?),
            };
            Some(WheelEvent::Pick(Some(spot)))
        }
        _ => None,
    }
}

// Kept apart from the hook (which needs a Dioxus runtime) so it is testable.
pub fn build_chapter_wheel(
    panel_id: &str,
    bar_id: &str,
    chapter: &str,
) -> String {
    let lit = |s: &str| serde_json::to_string(s).unwrap_or_default();
    CHAPTER_WHEEL_JS
        .replace("\"__PANEL__\"", &lit(panel_id))
        .replace("\"__BAR__\"", &lit(bar_id))
        .replace("\"__CHAPTER__\"", &lit(chapter))
}

/// Runs a script built by `build_chapter_wheel` while the panel is mounted.
pub fn use_chapter_wheel(script: String, on_event: EventHandler<WheelEvent>) {
    use_future(move || {
        let script = script.clone();
        async move {
            let mut eval = document::eval(&script);
            while let Ok(msg) = eval.recv::<serde_json::Value>().await {
                if let Some(event) = parse_wheel_event(&msg) {
                    on_event.call(event);
                }
            }
        }
    });
}
