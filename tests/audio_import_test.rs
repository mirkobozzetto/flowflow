use flowflow::application::audio_import::keep_imported_audio;
use flowflow::domain::{NewTextNote, Transcript, Word};
use flowflow::infrastructure::persistence::Database;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

const SAMPLE_RATE: u32 = 16_000;
const WAV_SECONDS: u32 = 2;

fn open_db(dir: &Path) -> Database {
    Database::open_at(dir.join("flowflow.db")).expect("open_at")
}

fn note(db: &Database) -> String {
    db.create_text_note(&NewTextNote {
        title: Some("Réunion importée".into()),
        content: String::new(),
        tags: vec![],
    })
    .expect("note")
    .id
}

fn wav(dir: &Path) -> PathBuf {
    let path = dir.join("meeting.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for _ in 0..SAMPLE_RATE * WAV_SECONDS {
        writer.write_sample(0i16).expect("sample");
    }
    writer.finalize().expect("finalize");
    path
}

#[test]
fn an_imported_file_becomes_a_kept_clip_of_the_note() {
    let tmp = tempdir().unwrap();
    let audio_dir = tmp.path().join("audio");
    std::fs::create_dir_all(&audio_dir).unwrap();
    let db = open_db(tmp.path());
    let note_id = note(&db);
    let picked = wav(tmp.path());

    let (clip, kept) =
        keep_imported_audio(&db, &note_id, &picked, false, &audio_dir)
            .expect("kept");

    assert!(kept.starts_with(&audio_dir), "{kept:?}");
    assert!(kept.exists());
    assert!(
        picked.exists(),
        "a file picked on the Mac stays where it was"
    );
    let clips = db.list_audios(&note_id).unwrap();
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].id, clip.id);
    assert_eq!(Path::new(&clips[0].file_path).file_name(), kept.file_name());
    assert_eq!(clips[0].duration_secs, Some(f64::from(WAV_SECONDS)));
}

#[test]
fn a_copy_the_app_owns_is_moved_not_duplicated() {
    let tmp = tempdir().unwrap();
    let audio_dir = tmp.path().join("audio");
    std::fs::create_dir_all(&audio_dir).unwrap();
    let db = open_db(tmp.path());
    let note_id = note(&db);
    let picked = wav(tmp.path());

    let (_, kept) =
        keep_imported_audio(&db, &note_id, &picked, true, &audio_dir)
            .expect("kept");

    assert!(kept.exists());
    assert!(!picked.exists());
}

#[test]
fn a_clip_of_unknown_length_takes_it_from_its_words() {
    let tmp = tempdir().unwrap();
    let db = open_db(tmp.path());
    let note_id = note(&db);
    let clip = db.add_audio(&note_id, "import.m4a", 0.0).unwrap();
    let words = vec![
        Word::new("Bonjour", 0, 400, 0.9),
        Word::new("tout", 5_000, 5_300, 0.9),
        Word::new("le monde", 5_400, 5_400_000, 0.9),
    ];

    db.set_audio_transcript(&clip.id, &Transcript::new(words))
        .unwrap();

    let clips = db.list_audios(&note_id).unwrap();
    assert_eq!(clips[0].duration_secs, Some(5_400.0));
    assert!(db.words_for_audio(&clip.id).is_some());
}

#[test]
fn a_known_length_is_kept() {
    let tmp = tempdir().unwrap();
    let db = open_db(tmp.path());
    let note_id = note(&db);
    let clip = db.add_audio(&note_id, "recording.wav", 12.5).unwrap();

    db.set_audio_transcript(
        &clip.id,
        &Transcript::new(vec![Word::new("Salut", 0, 9_000, 0.9)]),
    )
    .unwrap();

    assert_eq!(
        db.list_audios(&note_id).unwrap()[0].duration_secs,
        Some(12.5)
    );
}
