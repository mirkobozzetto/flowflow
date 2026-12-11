//! An imported audio file is kept as a clip of its note, like a recording:
//! without its `note_audios` row the word timings had nowhere to land, so a
//! long imported meeting got no paragraphs, chapters or player.
use crate::domain::NoteAudio;
use crate::infrastructure::persistence::Database;
use std::path::{Path, PathBuf};

const IMPORT_PREFIX: &str = "import_";
const DEFAULT_EXTENSION: &str = "m4a";

/// Stores `picked` in `audio_dir` and adds it to the note. `owned` is a copy
/// the app made for itself (the iOS picker): it is moved. Anything else, a
/// file picked on the Mac, is copied and left where it was.
pub fn keep_imported_audio(
    db: &Database,
    note_id: &str,
    picked: &Path,
    owned: bool,
    audio_dir: &Path,
) -> Result<(NoteAudio, PathBuf), String> {
    let extension = picked
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(DEFAULT_EXTENSION);
    let filename =
        format!("{IMPORT_PREFIX}{}.{extension}", uuid::Uuid::new_v4());
    let kept = audio_dir.join(&filename);
    let moved = owned && std::fs::rename(picked, &kept).is_ok();
    if !moved {
        std::fs::copy(picked, &kept)
            .map_err(|e| format!("Keep imported audio: {e}"))?;
        if owned {
            let _ = std::fs::remove_file(picked);
        }
    }
    let clip = db
        .add_audio(note_id, &filename, wav_seconds(&kept).unwrap_or(0.0))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&kept);
        })?;
    Ok((clip, kept))
}

/// The length of a WAV file. Other formats get theirs from the last word
/// once transcribed (`set_audio_transcript`).
fn wav_seconds(path: &Path) -> Option<f64> {
    let reader = hound::WavReader::open(path).ok()?;
    let spec = reader.spec();
    Some(f64::from(reader.duration()) / f64::from(spec.sample_rate))
}
