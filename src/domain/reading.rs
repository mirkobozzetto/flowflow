use crate::domain::Word;
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// A part of one recording on a single topic. It opens at the first word of a
/// pause paragraph, so its heading lands right above that paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    pub start_word: usize,
    pub title: String,
    pub summary: String,
}

/// A silence at least this long between two words starts a new paragraph.
/// Measured on three real meetings: 72 to 82 words per paragraph.
pub const PAUSE_PARAGRAPH_MS: u32 = 2000;

/// A paragraph shorter than this is only matched where the previous one ended:
/// a few words ("Yeah. Okay.") recur anywhere, and a match found further down
/// would skip every real paragraph in between.
const MIN_WORDS_TO_SEARCH: usize = 8;

/// One piece of a note body, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    /// Text that is not a transcript paragraph as spoken: typed text, or a
    /// paragraph corrected by hand.
    Text(String),
    /// A paragraph found verbatim in the body: `words` indexes the words of
    /// the `audio`-th transcript.
    Paragraph { audio: usize, words: Range<usize> },
}

/// Word index ranges, a new one starting at each pause of `pause_ms` or more.
pub fn paragraph_ranges(words: &[Word], pause_ms: u32) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for i in 1..words.len() {
        let gap = words[i].start_ms.saturating_sub(words[i - 1].end_ms);
        if gap >= pause_ms {
            ranges.push(start..i);
            start = i;
        }
    }
    if start < words.len() {
        ranges.push(start..words.len());
    }
    ranges
}

/// Split a note body into transcript paragraphs and the text around them.
///
/// The body is the transcripts appended in order, each stored as its words
/// joined by a space, so every paragraph untouched since is found verbatim.
/// A paragraph edited by hand is not found and stays in the surrounding text:
/// only that paragraph loses its timings.
pub fn locate_paragraphs(
    content: &str,
    transcripts: &[&[Word]],
    pause_ms: u32,
) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut cursor = 0;
    for (audio, words) in transcripts.iter().enumerate() {
        for range in paragraph_ranges(words, pause_ms) {
            let text = join(&words[range.clone()]);
            let may_skip = range.len() >= MIN_WORDS_TO_SEARCH;
            let Some(at) = find_paragraph(&content[cursor..], &text, may_skip)
            else {
                continue;
            };
            let start = cursor + at;
            push_text(&mut segments, &content[cursor..start]);
            segments.push(Segment::Paragraph {
                audio,
                words: range,
            });
            cursor = start + text.len();
        }
    }
    push_text(&mut segments, &content[cursor..]);
    segments
}

fn join(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn find_paragraph(rest: &str, text: &str, may_skip: bool) -> Option<usize> {
    if may_skip {
        return rest
            .match_indices(text)
            .map(|(at, _)| at)
            .find(|&at| on_word_bounds(rest, at, text.len()));
    }
    let lead = rest.len() - rest.trim_start().len();
    (rest[lead..].starts_with(text) && on_word_bounds(rest, lead, text.len()))
        .then_some(lead)
}

fn on_word_bounds(rest: &str, at: usize, len: usize) -> bool {
    let before = rest[..at].chars().next_back();
    let after = rest[at + len..].chars().next();
    before.is_none_or(char::is_whitespace)
        && after.is_none_or(char::is_whitespace)
}

fn push_text(segments: &mut Vec<Segment>, text: &str) {
    let text = text.trim();
    if !text.is_empty() {
        segments.push(Segment::Text(text.to_string()));
    }
}

/// How long each chapter lasts: up to the next chapter of its recording, or
/// to the recording's end for its last one. `marks` are `(clip, start_ms)` in
/// the note's order; `clip_ends_ms[clip]` is where that recording stops.
pub fn chapter_lengths(
    marks: &[(usize, u32)],
    clip_ends_ms: &[u32],
) -> Vec<u32> {
    marks
        .iter()
        .enumerate()
        .map(|(i, &(clip, start))| {
            let end = marks[i + 1..].iter().find(|m| m.0 == clip).map_or_else(
                || clip_ends_ms.get(clip).copied().unwrap_or(start),
                |m| m.1,
            );
            end.saturating_sub(start)
        })
        .collect()
}

/// A text without timings is cut into paragraphs near this many words, the
/// size of a spoken paragraph between two pauses.
pub const TEXT_PARAGRAPH_WORDS: usize = 75;

/// A text at least this long reads in paragraphs and chapters even without a
/// timed recording; a shorter one stays one plain block.
pub const TEXT_READING_MIN_CHARS: usize = 3_000;

const SENTENCE_ENDS: &[char] = &['.', '!', '?', '\u{2026}'];

/// Where a note's chapters stand, for the pill over its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChaptersStatus {
    Making,
    Ready,
    Failed,
}

/// The last failed try, by the fingerprint of the text it was made for: an
/// edited text gets a fresh try instead of the old failure.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChaptersAttempt {
    failed_for: Option<String>,
}

impl ChaptersAttempt {
    pub fn failed(&mut self, source_hash: &str) {
        self.failed_for = Some(source_hash.to_string());
    }

    pub fn retry(&mut self) {
        self.failed_for = None;
    }

    /// `kept`: chapters are stored for the text `source_hash` fingerprints.
    pub fn status(&self, source_hash: &str, kept: bool) -> ChaptersStatus {
        if kept {
            ChaptersStatus::Ready
        } else if self.failed_for.as_deref() == Some(source_hash) {
            ChaptersStatus::Failed
        } else {
            ChaptersStatus::Making
        }
    }
}

/// How one letter of "Les chapitres arrivent…" moves: how much it grows,
/// how faint its ink gets, and the pace and phase of each, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LetterMotion {
    pub scale: f64,
    pub breathe_s: f64,
    pub breathe_offset_s: f64,
    pub ink: f64,
    pub ink_s: f64,
    pub ink_offset_s: f64,
}

/// A fixed draw per letter, so no two letters move in lockstep and each
/// keeps its pace from one opening to the next. Growth stays at 2 to 4 %.
pub fn letter_motion(index: usize) -> LetterMotion {
    let draw = |k: f64| {
        let x =
            ((index as f64 + 1.0) * 12.9898 + k * 78.233).sin() * 43_758.545_3;
        x - x.floor()
    };
    LetterMotion {
        scale: 1.02 + draw(1.0) * 0.02,
        breathe_s: 0.98 + draw(2.0) * 0.84,
        ink: 0.68 + draw(3.0) * 0.22,
        ink_s: 0.77 + draw(4.0) * 0.98,
        breathe_offset_s: draw(5.0) * 1.4,
        ink_offset_s: draw(6.0) * 1.4,
    }
}

/// The paragraphs of a text without timings: the ones it was written with,
/// a long one cut at the first sentence end past `TEXT_PARAGRAPH_WORDS`
/// words, or at twice that when no sentence ends. A pasted transcript is
/// often one single line.
pub fn text_paragraphs(content: &str) -> Vec<String> {
    content
        .split("\n\n")
        .map(str::trim)
        .filter(|block| !block.is_empty())
        .flat_map(|block| {
            if block.contains('\n')
                || block.split_whitespace().count() <= TEXT_PARAGRAPH_WORDS * 2
            {
                vec![block.to_string()]
            } else {
                cut_line(block)
            }
        })
        .collect()
}

fn cut_line(line: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for word in line.split_whitespace() {
        current.push(word);
        let ends = word.ends_with(SENTENCE_ENDS);
        if (current.len() >= TEXT_PARAGRAPH_WORDS && ends)
            || current.len() >= TEXT_PARAGRAPH_WORDS * 2
        {
            paragraphs.push(current.join(" "));
            current.clear();
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join(" "));
    }
    paragraphs
}

/// How far ahead the alignment looks for the two texts to meet again after
/// a word they disagree on.
const ALIGN_WINDOW: usize = 12;

/// The note's own words (`body`), each with the timing of the same word in
/// a fresh transcript of its recording (`heard`). A word the transcript does
/// not have, or hears differently, takes a time between its neighbours, so
/// the text stays exactly as it is.
pub fn align_timings(body: &[&str], heard: &[Word]) -> Vec<Word> {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let b: Vec<String> = body.iter().map(|w| key(w)).collect();
    let h: Vec<String> = heard.iter().map(|w| key(&w.text)).collect();
    let same = |i: usize, j: usize| !b[i].is_empty() && b[i] == h[j];
    let mut matched: Vec<Option<usize>> = vec![None; body.len()];
    let (mut i, mut j) = (0, 0);
    while i < b.len() && j < h.len() {
        if same(i, j) {
            matched[i] = Some(j);
            i += 1;
            j += 1;
            continue;
        }
        let resync = (1..=ALIGN_WINDOW * 2).find_map(|sum| {
            (0..=sum.min(ALIGN_WINDOW)).find_map(|di| {
                let dj = sum - di;
                let (bi, hj) = (i + di, j + dj);
                let fits = dj <= ALIGN_WINDOW && bi < b.len() && hj < h.len();
                let next_agrees = bi + 1 >= b.len()
                    || hj + 1 >= h.len()
                    || b[bi + 1] == h[hj + 1];
                (fits && same(bi, hj) && (next_agrees || di == dj))
                    .then_some((di, dj))
            })
        });
        match resync {
            Some((di, dj)) => {
                i += di;
                j += dj;
            }
            None => {
                i += 1;
                j += 1;
            }
        }
    }
    let mut words: Vec<Word> = body
        .iter()
        .zip(&matched)
        .map(|(text, m)| match m {
            Some(j) => Word::new(
                *text,
                heard[*j].start_ms,
                heard[*j].end_ms,
                heard[*j].confidence,
            ),
            None => Word::new(*text, 0, 0, 0.0),
        })
        .collect();
    interpolate(&mut words, &matched);
    words
}

/// Spreads each run of unmatched words evenly over the gap between the
/// matched words around it.
fn interpolate(words: &mut [Word], matched: &[Option<usize>]) {
    let mut k = 0;
    while k < words.len() {
        if matched[k].is_some() {
            k += 1;
            continue;
        }
        let run_end = (k..words.len())
            .find(|&e| matched[e].is_some())
            .unwrap_or(words.len());
        let from = if k == 0 { 0 } else { words[k - 1].end_ms };
        let to = words.get(run_end).map_or(from, |w| w.start_ms).max(from);
        let step = (to - from) / (run_end - k) as u32;
        for (n, w) in words[k..run_end].iter_mut().enumerate() {
            w.start_ms = from + step * n as u32;
            w.end_ms = w.start_ms + step;
        }
        k = run_end;
    }
}
