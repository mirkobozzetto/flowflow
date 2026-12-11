//! Summaries run here, not in the note screen: a task spawned by a component
//! dies with it, so leaving the note mid-summary used to drop the result.
use crate::application::error::LlmError;
use crate::application::summary::summarize_note;
use crate::domain::summary::NoteSummary;
use crate::infrastructure::persistence::Database;
use crate::infrastructure::platform::device_log;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::watch;

#[derive(Debug, Clone, PartialEq)]
pub enum SummaryRun {
    Running,
    Failed(String),
}

/// Notes with a summary running or failed, by note id. A finished summary
/// leaves the map: it is in the database.
pub type SummaryRuns = HashMap<String, SummaryRun>;

#[derive(Clone)]
pub struct SummaryJobs {
    runs: watch::Sender<SummaryRuns>,
}

impl Default for SummaryJobs {
    fn default() -> Self {
        Self::new()
    }
}

impl SummaryJobs {
    pub fn new() -> Self {
        Self {
            runs: watch::Sender::new(HashMap::new()),
        }
    }

    pub fn snapshot(&self) -> SummaryRuns {
        self.runs.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<SummaryRuns> {
        self.runs.subscribe()
    }

    /// Summarizes the note as `content` reads now. False when a summary of
    /// this note is already running.
    pub fn start(
        &self,
        db: Arc<Database>,
        note_id: &str,
        content: String,
        lang: String,
    ) -> bool {
        let id = note_id.to_string();
        self.run_with(note_id, async move {
            summarize_note(&db, &id, &content, &lang).await
        })
    }

    /// Runs `work` on its own thread as the summary of `note_id`.
    pub fn run_with<F>(&self, note_id: &str, work: F) -> bool
    where
        F: Future<Output = Result<NoteSummary, LlmError>> + Send + 'static,
    {
        let claimed = self.runs.send_if_modified(|runs| {
            if runs.get(note_id) == Some(&SummaryRun::Running) {
                return false;
            }
            runs.insert(note_id.to_string(), SummaryRun::Running);
            true
        });
        if !claimed {
            device_log(&format!("[summary] {note_id}: already running"));
            return false;
        }
        device_log(&format!("[summary] {note_id}: started"));
        let runs = self.runs.clone();
        let id = note_id.to_string();
        std::thread::spawn(move || {
            let began = Instant::now();
            let outcome = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt.block_on(work),
                Err(e) => Err(LlmError::Completion(e.to_string())),
            };
            let secs = began.elapsed().as_secs();
            runs.send_modify(|runs| match outcome {
                Ok(s) => {
                    device_log(&format!(
                        "[summary] {id}: done in {secs} s, {} points, {} decisions, {} actions, {} questions ({})",
                        s.body.key_points.len(),
                        s.body.decisions.len(),
                        s.body.actions.len(),
                        s.body.questions.len(),
                        s.model
                    ));
                    runs.remove(&id);
                }
                Err(e) => {
                    device_log(&format!(
                        "[summary] {id}: failed after {secs} s: {e}"
                    ));
                    runs.insert(id.clone(), SummaryRun::Failed(e.to_string()));
                }
            });
        });
        true
    }
}
