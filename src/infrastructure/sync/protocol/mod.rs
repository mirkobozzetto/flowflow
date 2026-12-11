mod apply;
mod catalog;
mod collect;
mod heal;
mod session;
mod wire;

pub use session::{
    serve_sync_once, sync_with_peer, sync_with_peer_speaking, ServeOutcome,
};
pub use wire::SyncStats;

pub const DEFAULT_BATCH_ROWS: usize = 100;
// A quarter of the transport's message limit: a batch stops after the row that
// crosses it, so one row of words (under a megabyte for 90 minutes) never
// pushes it near the limit.
pub const MAX_BATCH_BYTES: usize = 16 * 1024 * 1024;
// v3: HELLO carries next_seq + restored; full-state sessions push every row
// by rowid and may author dominating tombstones. A v1/v2 peer half-running
// those semantics could resurrect deleted rows, so the version gate stays
// hard. v4: notes carry author_device in the catalog and HELLO exchanges
// device_name; an older peer would silently drop the author column, so the
// same strict gate applies. v5: notes and folders carry the space columns
// (proposal 0002), which a v4 peer has no schema for - its apply would fail on
// an unknown column, so the gate moves again. v6: note summaries travel as
// their own kind, which a v5 peer refuses as unknown. v7: clip words and
// chapters travel as two kinds, and a v6 peer keys its words table otherwise.
pub const PROTOCOL_VERSION: i64 = 7;
/// Starts every error of two devices on different protocol versions.
pub const OTHER_VERSION: &str =
    "the other device runs another protocol version: update the app on both devices";

/// The applier's entity delete, exposed for the test that guards the vector
/// purge it queues. Nothing in the app calls it directly: a real deletion
/// arrives inside a session, wrapped in meta and conflict handling.
pub fn apply_entity_delete_for_test(
    conn: &rusqlite::Connection,
    kind: &str,
    entity_id: &str,
) -> Result<(), SyncError> {
    let spec = catalog::spec_for(kind)
        .ok_or_else(|| proto_err(format!("unknown kind {kind}")))?;
    apply::delete_entity_for_test(conn, spec, entity_id)
}
/// Apply serialized chunks through the production decoder and guards.
/// This is a narrow integration-test seam for wire compatibility.
#[doc(hidden)]
pub fn apply_chunks_for_test(
    conn: &rusqlite::Connection,
    owner_id: &str,
    owner_kind: &str,
    chunks_json: &str,
) -> Result<(), SyncError> {
    let chunks: Vec<wire::ChunkPayload> = serde_json::from_str(chunks_json)
        .map_err(|e| proto_err(format!("decode test chunks: {e}")))?;
    apply::replace_chunks_for_test(conn, owner_id, owner_kind, &chunks)
}

// Catalog columns per entity kind, for the tests that guard what travels: a
// column absent from the fixed `cols` list never reaches another device.
pub fn synced_columns(
) -> std::collections::HashMap<&'static str, &'static [&'static str]> {
    catalog::KINDS.iter().map(|s| (s.kind, s.cols)).collect()
}

use super::SyncError;

pub(super) fn proto_err(msg: impl Into<String>) -> SyncError {
    SyncError::Protocol(msg.into())
}

/// A peer on another version refuses the session as soon as it reads our
/// HELLO and hangs up without a word: that silence is all the caller gets.
fn hung_up_on_hello(e: SyncError) -> SyncError {
    match e {
        SyncError::Transport(m) if m.contains(super::transport::HUNG_UP) => {
            proto_err(format!("{OTHER_VERSION} (it hung up on our hello)"))
        }
        e => e,
    }
}

pub(super) fn sql_err(ctx: &str, e: rusqlite::Error) -> SyncError {
    SyncError::Protocol(format!("{ctx}: {e}"))
}

pub(super) fn log(msg: &str) {
    eprintln!("[sync] {msg}");
}
