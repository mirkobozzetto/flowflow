use flowflow::domain::reading::{ChaptersAttempt, ChaptersStatus};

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
