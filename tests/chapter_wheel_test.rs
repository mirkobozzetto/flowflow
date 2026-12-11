use flowflow::ui::hooks::chapter_scroll::Spot;
use flowflow::ui::hooks::chapter_wheel::{
    build_chapter_wheel, parse_wheel_event, WheelEvent,
};
use serde_json::json;

const PANEL: &str = "chapter-wheel";
const BAR: &str = "reading-bar";
const CHAPTER: &str = "Chapitre \"n\"";

#[test]
fn build_chapter_wheel_fills_ids_and_label() {
    let s = build_chapter_wheel(PANEL, BAR, CHAPTER);
    for placeholder in ["__PANEL__", "__BAR__", "__CHAPTER__"] {
        assert!(!s.contains(placeholder), "leftover {placeholder}");
    }
    assert!(s.contains("\"chapter-wheel\""));
    assert!(s.contains("\"reading-bar\""));
    assert!(
        s.contains(r#""Chapitre \"n\"""#),
        "the label is a JS string literal, quotes escaped"
    );
}

#[test]
fn wheel_messages_are_read() {
    assert_eq!(parse_wheel_event(&json!("tick")), Some(WheelEvent::Tick));
    assert_eq!(parse_wheel_event(&json!("down")), Some(WheelEvent::Down));
    assert_eq!(parse_wheel_event(&json!("done")), Some(WheelEvent::Done));
    assert_eq!(
        parse_wheel_event(&json!({ "pick": null })),
        Some(WheelEvent::Pick(None))
    );
    assert_eq!(
        parse_wheel_event(&json!({ "pick": 4 })),
        Some(WheelEvent::Pick(Some(Spot::Chapter(4))))
    );
    assert_eq!(
        parse_wheel_event(&json!({ "pick": -1 })),
        Some(WheelEvent::Pick(Some(Spot::Top)))
    );
    assert_eq!(
        parse_wheel_event(&json!({ "pick": -2 })),
        Some(WheelEvent::Pick(Some(Spot::End)))
    );
}

#[test]
fn unknown_wheel_messages_are_dropped() {
    assert_eq!(parse_wheel_event(&json!("grab")), None);
    assert_eq!(parse_wheel_event(&json!({ "pick": -3 })), None);
    assert_eq!(parse_wheel_event(&json!({ "pick": "2" })), None);
    assert_eq!(parse_wheel_event(&json!(7)), None);
}
