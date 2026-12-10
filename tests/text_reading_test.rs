use flowflow::application::chapters::parse_text_chapters;
use flowflow::application::word_repair::clips_missing_words;
use flowflow::domain::reading::{
    align_timings, text_paragraphs, Chapter, TEXT_PARAGRAPH_WORDS,
};
use flowflow::domain::summary::source_hash;
use flowflow::domain::{NewTextNote, Transcript, Word};
use flowflow::infrastructure::persistence::Database;
use std::path::Path;
use tempfile::tempdir;

fn open_db(dir: &Path) -> Database {
    Database::open_at(dir.join("flowflow.db")).expect("open_at")
}

fn note(db: &Database, content: &str) -> String {
    db.create_text_note(&NewTextNote {
        title: Some("Réunion".into()),
        content: content.into(),
        tags: vec![],
    })
    .expect("note")
    .id
}

fn sentence(n: usize) -> String {
    format!("{} fin.", "mot ".repeat(n - 1).trim_end())
}

#[test]
fn one_long_line_is_cut_at_sentence_ends() {
    let text = (0..20).map(|_| sentence(10)).collect::<Vec<_>>().join(" ");
    let paragraphs = text_paragraphs(&text);
    assert!(paragraphs.len() >= 2, "{}", paragraphs.len());
    for p in &paragraphs[..paragraphs.len() - 1] {
        let words = p.split_whitespace().count();
        assert!(words >= TEXT_PARAGRAPH_WORDS, "{words}");
        assert!(p.ends_with("fin."), "{p}");
    }
    assert_eq!(paragraphs.join(" "), text);
}

#[test]
fn a_text_without_sentence_ends_is_still_cut() {
    let text = "mot ".repeat(TEXT_PARAGRAPH_WORDS * 5);
    let paragraphs = text_paragraphs(text.trim());
    assert!(paragraphs.len() >= 2);
    for p in &paragraphs {
        assert!(p.split_whitespace().count() <= TEXT_PARAGRAPH_WORDS * 2);
    }
}

#[test]
fn written_paragraphs_are_kept() {
    let text =
        "Premier paragraphe.\n\nDeuxième paragraphe.\n\n- une liste\n- de deux";
    assert_eq!(
        text_paragraphs(text),
        vec![
            "Premier paragraphe.".to_string(),
            "Deuxième paragraphe.".to_string(),
            "- une liste\n- de deux".to_string(),
        ]
    );
}

#[test]
fn a_chapter_starts_on_the_paragraph_the_model_names() {
    let reply = r#"{"chapters":[{"start":1,"title":"Accueil","summary":"On commence."},{"start":4,"title":"Budget","summary":"Le budget."},{"start":9,"title":"Hors texte","summary":""}]}"#;
    let chapters = parse_text_chapters(reply, 5).unwrap();
    assert_eq!(
        chapters,
        vec![
            Chapter {
                start_word: 0,
                title: "Accueil".into(),
                summary: "On commence.".into()
            },
            Chapter {
                start_word: 3,
                title: "Budget".into(),
                summary: "Le budget.".into()
            },
        ]
    );
}

#[test]
fn text_chapters_are_kept_for_the_text_they_were_made_from() {
    let tmp = tempdir().unwrap();
    let db = open_db(tmp.path());
    let id = note(&db, "Bonjour.");
    let chapters = vec![Chapter {
        start_word: 0,
        title: "Accueil".into(),
        summary: String::new(),
    }];
    let hash = source_hash("Bonjour.");
    db.set_text_chapters(&id, &hash, &chapters).unwrap();
    assert_eq!(db.text_chapters(&id, &hash), Some(chapters));
    assert_eq!(db.text_chapters(&id, &source_hash("Autre texte.")), None);
}

#[test]
fn timings_land_on_the_note_s_own_words() {
    let body = ["Bonjour", "à", "tous,", "on", "commence", "maintenant."];
    let heard = vec![
        Word::new("bonjour", 0, 400, 0.9),
        Word::new("a", 450, 500, 0.9),
        Word::new("tous", 550, 900, 0.9),
        Word::new("euh", 950, 1_000, 0.5),
        Word::new("on", 1_100, 1_200, 0.9),
        Word::new("commence", 1_250, 1_800, 0.9),
        Word::new("maintenant", 1_850, 2_400, 0.9),
    ];
    let words = align_timings(&body, &heard);
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(texts, body);
    assert_eq!(words[0].start_ms, 0);
    assert_eq!(words[2].end_ms, 900);
    assert_eq!(words[3].start_ms, 1_100);
    assert_eq!(words[5].end_ms, 2_400);
}

#[test]
fn a_typed_word_takes_its_time_between_its_neighbours() {
    let body = ["on", "livre", "VENDREDI", "matin"];
    let heard = vec![
        Word::new("on", 0, 200, 0.9),
        Word::new("livre", 300, 600, 0.9),
        Word::new("matin", 2_000, 2_400, 0.9),
    ];
    let words = align_timings(&body, &heard);
    assert!(words[2].start_ms >= 600 && words[2].end_ms <= 2_000);
    assert!(words.windows(2).all(|w| w[0].start_ms <= w[1].start_ms));
}

#[test]
fn a_clip_that_never_got_its_transcript_is_found() {
    let tmp = tempdir().unwrap();
    let db = open_db(tmp.path());
    let id = note(&db, "Texte de la réunion.");
    let lost = db.add_audio(&id, "lost.wav", 60.0).unwrap();
    let fine = db.add_audio(&id, "fine.wav", 60.0).unwrap();
    db.set_audio_transcript(
        &fine.id,
        &Transcript::new(vec![Word::new("Texte", 0, 300, 0.9)]),
    )
    .unwrap();

    let found = clips_missing_words(&db, "9999-01-01T00:00:00Z");
    assert_eq!(
        found.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        [lost.id.as_str()]
    );
    assert!(clips_missing_words(&db, "2000-01-01T00:00:00Z").is_empty());
}
