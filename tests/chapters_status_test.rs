use flowflow::domain::reading::{
    letter_motion, ChaptersAttempt, ChaptersStatus,
};

const LETTERS: usize = 40;

#[test]
fn every_letter_breathes_between_two_and_four_percent() {
    for i in 0..LETTERS {
        let m = letter_motion(i);
        assert!((1.02..=1.04).contains(&m.scale), "{i}: {}", m.scale);
        assert!((0.98..=1.82).contains(&m.breathe_s), "{i}: {}", m.breathe_s);
        assert!((0.68..=0.90).contains(&m.ink), "{i}: {}", m.ink);
        assert!((0.77..=1.75).contains(&m.ink_s), "{i}: {}", m.ink_s);
        assert!((0.0..=1.4).contains(&m.breathe_offset_s));
        assert!((0.0..=1.4).contains(&m.ink_offset_s));
    }
}

#[test]
fn a_letter_keeps_its_pace_and_letters_differ() {
    assert_eq!(letter_motion(3), letter_motion(3));
    assert_ne!(letter_motion(3).breathe_s, letter_motion(4).breathe_s);
}

const TEXT: &str = "hash-of-the-text";
const EDITED: &str = "hash-of-the-edited-text";

#[test]
fn chapters_not_kept_yet_are_being_made() {
    let attempt = ChaptersAttempt::default();
    assert_eq!(attempt.status(TEXT, false), ChaptersStatus::Making);
}

#[test]
fn kept_chapters_are_ready() {
    let attempt = ChaptersAttempt::default();
    assert_eq!(attempt.status(TEXT, true), ChaptersStatus::Ready);
}

#[test]
fn a_failed_try_shows_until_a_retry() {
    let mut attempt = ChaptersAttempt::default();
    attempt.failed(TEXT);
    assert_eq!(attempt.status(TEXT, false), ChaptersStatus::Failed);
    attempt.retry();
    assert_eq!(attempt.status(TEXT, false), ChaptersStatus::Making);
}

#[test]
fn chapters_arriving_after_a_failure_are_ready() {
    let mut attempt = ChaptersAttempt::default();
    attempt.failed(TEXT);
    assert_eq!(attempt.status(TEXT, true), ChaptersStatus::Ready);
}

#[test]
fn an_edited_text_tries_again() {
    let mut attempt = ChaptersAttempt::default();
    attempt.failed(TEXT);
    assert_eq!(attempt.status(EDITED, false), ChaptersStatus::Making);
}
