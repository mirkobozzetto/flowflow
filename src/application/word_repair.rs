//! Clips whose words were lost. The 2.1.1 Mac app, run on a database
//! migrated past it, wrote them to a column the table no longer had and
//! dropped the error: the note kept its text, the clip got no transcript.
//! Where the audio is still on this device, it is transcribed again and the
//! new timings are laid on the note's own words, which stay as they are.
use crate::application::transcribe_audio::transcribe_file;
use crate::domain::reading::align_timings;
use crate::domain::{NoteAudio, Transcript};
use crate::infrastructure::audio;
use crate::infrastructure::persistence::Database;
use crate::infrastructure::platform::device_log;
use std::sync::Arc;

/// A clip this recent may still have its first transcription running.
const REPAIR_AFTER_SECS: i64 = 3_600;

/// Clips created before `before` (ISO time) that never got a transcript.
pub fn clips_missing_words(db: &Database, before: &str) -> Vec<NoteAudio> {
    db.clips_without_transcript(before)
}

/// Repairs, one after the other, off the boot path.
pub fn spawn_repair(db: Arc<Database>) {
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Runtime::new() else {
            return;
        };
        rt.block_on(repair_lost_words(&db));
    });
}

async fn repair_lost_words(db: &Database) {
    let before = (chrono::Utc::now()
        - chrono::Duration::seconds(REPAIR_AFTER_SECS))
    .format("%Y-%m-%dT%H:%M:%S%.3fZ")
    .to_string();
    for clip in clips_missing_words(db, &before) {
        if let Err(e) = repair(db, &clip).await {
            device_log(&format!("[words] {}: not repaired: {e}", clip.id));
        }
    }
}

async fn repair(db: &Database, clip: &NoteAudio) -> Result<(), String> {
    let path = audio::resolve_audio_path(&clip.file_path);
    if !std::path::Path::new(&path).exists() {
        return Err("audio not on this device".into());
    }
    // ponytail: one clip per note only; with several, the body mixes their
    // texts and a single transcript cannot place them.
    if db.list_audios(&clip.note_id)?.len() != 1 {
        return Err("note has several clips".into());
    }
    let body = db
        .get_note(&clip.note_id)?
        .map(|n| n.content)
        .filter(|c| !c.trim().is_empty())
        .ok_or("note has no text")?;
    device_log(&format!("[words] {}: transcribing again", clip.id));
    let heard = transcribe_file(db, std::path::Path::new(&path), false).await?;
    if !heard.has_timings() {
        return Err("transcript without timings".into());
    }
    let tokens: Vec<&str> = body.split_whitespace().collect();
    let words = align_timings(&tokens, &heard.words);
    db.set_audio_transcript(&clip.id, &Transcript::new(words))?;
    device_log(&format!(
        "[words] {}: {} words timed on the note's text",
        clip.id,
        tokens.len()
    ));
    Ok(())
}
