// Chapters of a note read without timings, cut on its text paragraphs. A
// cache each device fills for itself, never synced: kept with the
// fingerprint of the text, so an edited note gets fresh ones.

use crate::domain::reading::Chapter;
use crate::infrastructure::persistence::Database;

pub(super) const V36_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS note_text_chapters (
    note_id TEXT PRIMARY KEY REFERENCES notes(id) ON DELETE CASCADE,
    source_hash TEXT NOT NULL,
    chapters_json TEXT NOT NULL
);
";

impl Database {
    /// The note's text chapters, when made from the text `source_hash`
    /// fingerprints.
    pub fn text_chapters(
        &self,
        note_id: &str,
        source_hash: &str,
    ) -> Option<Vec<Chapter>> {
        let json: String = self
            .conn()
            .query_row(
                "SELECT chapters_json FROM note_text_chapters
                 WHERE note_id = ?1 AND source_hash = ?2",
                [note_id, source_hash],
                |row| row.get(0),
            )
            .ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn set_text_chapters(
        &self,
        note_id: &str,
        source_hash: &str,
        chapters: &[Chapter],
    ) -> Result<(), String> {
        let json = serde_json::to_string(chapters)
            .map_err(|e| format!("Serialize text chapters: {e}"))?;
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO note_text_chapters
                    (note_id, source_hash, chapters_json)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![note_id, source_hash, json],
            )
            .map_err(|e| format!("Set text chapters: {e}"))?;
        Ok(())
    }
}
