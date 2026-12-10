use flowflow::application::error::LlmError;
use flowflow::application::summary_jobs::{SummaryJobs, SummaryRun};
use flowflow::domain::summary::{
    worth_summarizing, NoteSummary, Summary, SummaryItem,
};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const NOTE: &str = "50d7816e";

fn kept() -> NoteSummary {
    NoteSummary {
        note_id: NOTE.into(),
        body: Summary {
            key_points: vec![SummaryItem {
                text: "We ship on Friday.".into(),
                at: None,
            }],
            ..Summary::default()
        },
        lang: "fr".into(),
        model: "gpt-6.1-sol".into(),
        source_hash: String::new(),
    }
}

/// Waits for the background thread to leave the note in `want`.
fn wait_for(jobs: &SummaryJobs, want: Option<SummaryRun>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while jobs.snapshot().get(NOTE).cloned() != want {
        assert!(Instant::now() < deadline, "still {:?}", jobs.snapshot());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_note_runs_one_summary_at_a_time() {
    let jobs = SummaryJobs::new();
    let (release, held) = oneshot::channel::<()>();
    assert!(jobs.run_with(NOTE, async move {
        let _ = held.await;
        Ok(kept())
    }));
    assert_eq!(jobs.snapshot().get(NOTE), Some(&SummaryRun::Running));
    assert!(!jobs.run_with(NOTE, async { Ok(kept()) }));
    release.send(()).unwrap();
    wait_for(&jobs, None);
}

#[test]
fn a_finished_summary_leaves_no_run_behind() {
    let jobs = SummaryJobs::new();
    let mut seen = jobs.subscribe();
    assert!(jobs.run_with(NOTE, async { Ok(kept()) }));
    wait_for(&jobs, None);
    assert!(seen.has_changed().unwrap());
    seen.borrow_and_update();
}

#[test]
fn a_failure_stays_shown_until_the_next_try() {
    let jobs = SummaryJobs::new();
    assert!(jobs
        .run_with(NOTE, async { Err(LlmError::Completion("offline".into())) }));
    wait_for(
        &jobs,
        Some(SummaryRun::Failed("Completion error: offline".into())),
    );
    assert!(jobs.run_with(NOTE, async { Ok(kept()) }));
    wait_for(&jobs, None);
}

#[test]
fn a_long_typed_note_is_worth_a_summary() {
    let typed = "mot ".repeat(2_000);
    assert!(worth_summarizing(&typed, false));
}

#[test]
fn a_short_typed_note_is_not() {
    assert!(!worth_summarizing("Acheter du pain.", false));
}

#[test]
fn a_recorded_note_with_text_is_whatever_its_length() {
    assert!(worth_summarizing("On livre vendredi.", true));
    assert!(!worth_summarizing("   ", true));
}
