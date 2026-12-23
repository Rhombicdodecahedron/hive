//! A word-timed transcript: what is said, and when, to the hundredth of a second.
//!
//! Saved next to the video as `<name>.words.json`, `[{"w": "Salut", "s": 0.12, "e": 0.4}, …]`
//! (the format clipkit writes too, so either can read the other's).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::moment::Segment;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub w: String,
    pub s: f64,
    pub e: f64,
    /// Who says it, when the transcriber tells voices apart (ElevenLabs): "speaker_0"…
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker: Option<String>,
}

/// A line of the transcript as the LLM reads it: where it starts, and what is said.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub start: f64,
    pub text: String,
}

/// A run of this many words with this few different ones in it is whisper repeating itself
/// (\"je vais aller à cette dernière salle\" for two minutes), not someone speaking.
const LOOP_WINDOW: usize = 30;
const LOOP_VARIETY: f64 = 0.3;
/// What is written in place of a loop: the LLM knows nothing was understood there.
pub const UNCLEAR: &str = "[speech not understood]";

fn bare(w: &str) -> String {
    w.chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Where the transcript repeats itself: `(first, past_last)` word indexes.
pub fn loops(words: &[Word]) -> Vec<(usize, usize)> {
    let bare: Vec<String> = words.iter().map(|w| bare(&w.w)).collect();
    let mut looped = vec![false; words.len()];
    for i in 0..words.len().saturating_sub(LOOP_WINDOW) {
        let window: Vec<&String> = bare[i..i + LOOP_WINDOW]
            .iter()
            .filter(|w| !w.is_empty())
            .collect();
        let different: std::collections::HashSet<&&String> = window.iter().collect();
        if !window.is_empty() && (different.len() as f64) / (window.len() as f64) < LOOP_VARIETY {
            looped[i..i + LOOP_WINDOW]
                .iter_mut()
                .for_each(|l| *l = true);
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if looped[i] {
            let start = i;
            while i < words.len() && looped[i] {
                i += 1;
            }
            out.push((start, i));
        } else {
            i += 1;
        }
    }
    out
}

/// The share of the words that are whisper repeating itself (0 to 1).
pub fn looped_share(words: &[Word]) -> f64 {
    if words.is_empty() {
        return 0.0;
    }
    let n: usize = loops(words).iter().map(|(a, b)| b - a).sum();
    n as f64 / words.len() as f64
}

/// The words with each loop cut down to its first few words and an [`UNCLEAR`] mark over the
/// rest: what the LLM reads, so it doesn't build a story on a sentence nobody said ten times.
pub fn unlooped(words: &[Word]) -> Vec<Word> {
    const KEPT: usize = 8;
    let mut out = Vec::with_capacity(words.len());
    let mut last = 0;
    for (a, b) in loops(words) {
        out.extend_from_slice(&words[last..a]);
        let keep = (a + KEPT).min(b);
        out.extend_from_slice(&words[a..keep]);
        if keep < b {
            out.push(Word {
                w: UNCLEAR.into(),
                s: words[keep].s,
                e: words[b - 1].e,
                speaker: None,
            });
        }
        last = b;
    }
    out.extend_from_slice(&words[last..]);
    out
}

/// Words that open a sentence without saying anything: a clip never starts on one.
const FILLERS: &[&str] = &[
    "euh", "heu", "hum", "hm", "hmm", "bon", "alors", "donc", "ok", "okay", "voilà", "hein", "ben",
    "bah", "ouais", "et", "so", "uh", "um", "well", "like", "and",
];

pub fn path_for(video: &Path) -> PathBuf {
    video.with_extension("words.json")
}

pub fn load(path: &Path) -> Result<Vec<Word>> {
    let text = fs::read_to_string(path).map_err(|e| Error::read(path, e))?;
    serde_json::from_str(&text).map_err(|e| Error::read(path, e))
}

pub fn save(path: &Path, words: &[Word]) -> Result<()> {
    let text = serde_json::to_string(words).map_err(|e| Error::write(path, e))?;
    fs::write(path, text).map_err(|e| Error::write(path, e))
}

/// Group words into short lines: a new line after a pause, a sentence's end or 28 words.
pub fn lines(words: &[Word]) -> Vec<Line> {
    let mut out = Vec::new();
    let mut cur: Vec<&Word> = Vec::new();
    for w in words {
        if let Some(last) = cur.last()
            && (w.s - last.e > 0.9 || cur.len() >= 28)
        {
            out.push(join(&cur));
            cur.clear();
        }
        cur.push(w);
        if cur.len() > 8 && w.w.ends_with(['.', '?', '!']) {
            out.push(join(&cur));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(join(&cur));
    }
    out
}

fn join(words: &[&Word]) -> Line {
    Line {
        start: words[0].s,
        text: words
            .iter()
            .map(|w| w.w.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// The transcript as text, one timed line per line: `12:03.4 what is said`.
pub fn transcript(words: &[Word]) -> String {
    lines(words)
        .iter()
        .map(|l| format!("{} {}\n", clock(l.start), l.text))
        .collect()
}

/// `723.4` → `12:03.4`; past an hour, `1:02:03.0`.
pub fn clock(t: f64) -> String {
    let t = t.max(0.0);
    let tenths = (t * 10.0).round() as u64;
    let (h, m, s, d) = (
        tenths / 36000,
        tenths / 600 % 60,
        tenths / 10 % 60,
        tenths % 10,
    );
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{d}")
    } else {
        format!("{m:02}:{s:02}.{d}")
    }
}

/// `12:03.4`, `1:02:03`, `723.4` → seconds.
pub fn parse_clock(text: &str) -> Option<f64> {
    let parts: Vec<f64> = text
        .trim()
        .split(':')
        .map(|p| p.trim().replace(',', ".").parse::<f64>())
        .collect::<Result<_, _>>()
        .ok()?;
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|p| *p < 0.0) {
        return None;
    }
    Some(parts.iter().fold(0.0, |acc, p| acc * 60.0 + p))
}

/// How far back a part's start goes to take in the beginning of its sentence.
const SENTENCE_BACK: f64 = 6.0;
/// Under this, two words belong to one breath.
const SENTENCE_GAP: f64 = 0.6;

/// A part never starts in the middle of a sentence: the viewer hears "…infiltré la prison"
/// and is lost. Its start goes back to where the sentence began (a pause, or a word ending in
/// . ? !), up to [`SENTENCE_BACK`] seconds and never into the part before.
pub fn from_sentence_start(segments: &[Segment], words: &[Word]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());
    for seg in segments {
        let floor = out
            .last()
            .map_or(0.0, |p| p.end)
            .max(seg.start - SENTENCE_BACK);
        let Some(mut i) = words.iter().position(|w| w.s >= seg.start - 0.05) else {
            out.push(*seg);
            continue;
        };
        while i > 0 {
            let (prev, cur) = (&words[i - 1], &words[i]);
            let ends = prev.w.trim_end().ends_with(['.', '?', '!', '…']);
            if cur.s - prev.e >= SENTENCE_GAP || ends || prev.s < floor {
                break;
            }
            i -= 1;
        }
        let start = words[i].s.min(seg.start).max(floor);
        out.push(Segment {
            start,
            end: seg.end,
        });
    }
    out
}

/// What is said from `from` to `to`, a line every pause or sentence, each with its second.
pub fn timed(words: &[Word], from: f64, to: f64) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut last: Option<&Word> = None;
    for w in words.iter().filter(|w| w.s >= from - 0.05 && w.s < to) {
        let new =
            last.is_none_or(|l| w.s - l.e > 0.5 || l.w.trim_end().ends_with(['.', '?', '!', '…']));
        match lines.last_mut() {
            Some(l) if !new => {
                l.push(' ');
                l.push_str(w.w.trim());
            }
            _ => lines.push(format!("{} {}", clock(w.s), w.w.trim())),
        }
        last = Some(w);
    }
    lines.join("\n")
}

/// A word no sentence ends on: a pause after it is someone looking for the next one.
fn dangling(word: &str) -> bool {
    const OPEN: [&str; 43] = [
        "a", "au", "aux", "avec", "ce", "ces", "dans", "de", "des", "donc", "du", "elle", "en",
        "est", "et", "il", "ils", "je", "la", "le", "les", "leur", "ma", "mais", "mon", "ou",
        "par", "pour", "que", "qui", "sa", "ses", "si", "son", "sur", "un", "une", "the", "to",
        "of", "and", "for", "with",
    ];
    OPEN.contains(&plain(word).as_str())
}

/// Where a word is really over: a transcript often holds it until the next one starts, over the
/// silence between the two.
pub fn spoken_end(w: &Word) -> f64 {
    let letters = w.w.chars().filter(|c| c.is_alphanumeric()).count();
    (w.s + 0.045 * letters.max(3) as f64).min(w.e)
}

/// How far past its end a part may run to finish the sentence it cuts.
const SENTENCE_ON: f64 = 3.0;
/// How far back a part's end goes when the sentence it cuts is too long to finish.
const SENTENCE_OFF: f64 = 6.0;
/// A sentence only this much into a part is the next idea starting, not the clip's last line.
const JUST_BEGUN: f64 = 1.6;

/// A part never ends in the middle of a sentence. One that just began before the end is the
/// video's next idea: the part ends before it. One well under way is finished when that takes
/// little, else left out whole. Never past the next part, nor back to under half of the part.
pub fn to_sentence_end(segments: &[Segment], words: &[Word]) -> Vec<Segment> {
    let closes = |i: usize| {
        words[i].w.trim_end().ends_with(['.', '?', '!', '…'])
            || words
                .get(i + 1)
                .is_none_or(|n| n.s - words[i].e >= SENTENCE_GAP && !dangling(&words[i].w))
    };
    let n = segments.len();
    (0..n)
        .map(|k| {
            let seg = segments[k];
            let same = seg;
            let Some(last) = words
                .iter()
                .rposition(|w| w.s >= seg.start - 0.05 && w.s < seg.end - 0.05)
            else {
                return same;
            };
            if closes(last) {
                return same;
            }
            let ceiling = segments.get(k + 1).map_or(f64::MAX, |s| s.start);
            let on = (last + 1..words.len())
                .take_while(|&i| words[i].e <= (seg.end + SENTENCE_ON).min(ceiling))
                .find(|&i| closes(i));
            let off = (0..last)
                .rev()
                .take_while(|&i| {
                    words[i].e >= seg.end - SENTENCE_OFF
                        && words[i].e - seg.start >= seg.len() / 2.0
                })
                .find(|&i| closes(i));
            let begun = off.map_or(f64::MAX, |i| seg.end - words[i + 1].s);
            let end = match (off, on) {
                (Some(i), _) if begun <= JUST_BEGUN => words[i].e,
                (_, Some(i)) => words[i].e,
                (Some(i), None) => words[i].e,
                (None, None) => return same,
            };
            Segment {
                start: seg.start,
                end,
            }
        })
        .collect()
}

/// Start every part on its first real word: silence and fillers ("euh", "alors"…) go, since
/// viewers decide in the first second. Ends stay: the payoff often comes after the voice.
pub fn tighten(segments: &[Segment], words: &[Word], lead: f64) -> Vec<Segment> {
    segments
        .iter()
        .filter_map(|seg| {
            let mut start = seg.start;
            let first = words
                .iter()
                .filter(|w| w.s >= seg.start - 0.05 && w.s < seg.end)
                .find(|w| {
                    let core =
                        w.w.trim_matches(|c: char| !c.is_alphanumeric())
                            .to_lowercase();
                    !core.is_empty() && !FILLERS.contains(&core.as_str())
                });
            if let Some(w) = first {
                start = start.max(w.s - lead);
            }
            (seg.end - start > 0.5).then_some(Segment {
                start,
                end: seg.end,
            })
        })
        .collect()
}

/// A pause between two lines worth cutting: nobody speaks for this long.
pub const PAUSE: f64 = 0.8;
/// Kept on each side of a cut pause, so the lines don't run into each other.
const BREATH: f64 = 0.18;
/// Cuts in one part at most: past that it stutters.
const MOST_PAUSES: usize = 6;

/// The part without its dead air, as clippers and OpusClip cut it: where nobody speaks for
/// `PAUSE` seconds and `quiet(from, to)` says the game is calm too, the silence goes, a breath
/// kept on each side. Never within a second of a `keep` time (a peak, the punch line, the
/// payoff): there the silence is the moment. The longest pauses go first; no piece under 0.6 s.
pub fn without_pauses(
    seg: &Segment,
    words: &[Word],
    keep: &[f64],
    quiet: impl Fn(f64, f64) -> bool,
) -> Vec<Segment> {
    let said: Vec<&Word> = words
        .iter()
        .filter(|w| w.s >= seg.start && w.e <= seg.end)
        .collect();
    let mut gaps: Vec<(f64, f64)> = said
        .windows(2)
        .filter(|p| p[1].s - p[0].e >= PAUSE)
        .map(|p| (p[0].e + BREATH, p[1].s - BREATH))
        .filter(|&(a, b)| b - a >= 0.4)
        .filter(|&(a, b)| !keep.iter().any(|&k| k > a - 1.0 && k < b + 1.0))
        .filter(|&(a, b)| quiet(a, b))
        .collect();
    gaps.sort_by(|x, y| (y.1 - y.0).total_cmp(&(x.1 - x.0)));
    gaps.truncate(MOST_PAUSES);
    gaps.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut pieces: Vec<Segment> = Vec::new();
    let mut start = seg.start;
    for (a, b) in gaps {
        if a - start < 0.6 || seg.end - b < 0.6 {
            continue;
        }
        pieces.push(Segment { start, end: a });
        start = b;
    }
    pieces.push(Segment {
        start,
        end: seg.end,
    });
    pieces
}

/// Never cut in the middle of a word: a part that ends while one is said ends just after it.
/// The last part runs `tail` seconds more, so the reaction plays out and the clip ends on
/// it rather than on its last syllable. Within the video (`duration`).
pub fn settle(segments: &[Segment], words: &[Word], tail: f64, duration: f64) -> Vec<Segment> {
    let n = segments.len();
    segments
        .iter()
        .enumerate()
        .map(|(i, seg)| {
            let last = words
                .iter()
                .rposition(|w| w.s >= seg.start - 0.05 && w.s < seg.end - 0.05);
            let mut end = seg.end;
            if let Some(w) = last.map(|k| &words[k])
                && w.e > end
            {
                end = w.e + 0.15;
            }
            if i + 1 == n {
                // counted from the last word: a clip made again doesn't grow each time
                end = end.max(last.map_or(seg.end, |k| words[k].e) + tail);
            }
            // the reaction plays out in the silence after the last word, never into the next
            // sentence: an edited video has none, and its clips ended on another scene
            let next = words
                .iter()
                .skip(last.map_or(0, |k| k + 1))
                .find(|w| w.s >= seg.end - 0.05);
            if let Some(next) = next {
                let over = last.map_or(seg.start, |k| spoken_end(&words[k]));
                end = end.min((next.s - 0.08).max(over));
            }
            // a part never runs into the next one
            let ceiling = segments.get(i + 1).map_or(duration, |s| s.start);
            Segment {
                start: seg.start,
                end: end.min(ceiling.max(seg.end)).min(duration),
            }
        })
        .collect()
}

/// Hesitations that carry nothing: not shown in the captions (the voice keeps them).
const HESITATIONS: &[&str] = &[
    "euh", "heu", "euuh", "heuu", "hum", "hmm", "mmh", "uh", "um", "uhm", "erm",
];

/// A word as compared: lower case, no accents, no punctuation around it.
pub fn plain(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            c => c,
        })
        .collect()
}

/// The captions leave out "euh", "hum" and the like.
pub fn drop_fillers(words: &mut Vec<Word>) {
    words.retain(|w| !HESITATIONS.contains(&plain(&w.w).as_str()));
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != b[j]))
                .min(row[j] + 1)
                .min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// Names a transcriber can't know (a streamer's, a game's, a city's) spelt as the account
/// wants them: a word one letter off, two on a word of six ("skisox" for "skeesox"), takes the
/// spelling, the punctuation around it kept.
pub fn spell(words: &mut [Word], vocabulary: &[String]) {
    if vocabulary.is_empty() {
        return;
    }
    let known: Vec<(String, &str)> = vocabulary
        .iter()
        .flat_map(|v| v.split_whitespace())
        .map(|v| (plain(v), v))
        .collect();
    for w in words.iter_mut() {
        let p = plain(&w.w);
        let n = p.chars().count();
        if n < 4 {
            continue;
        }
        let most = match n {
            10.. => 3,
            6.. => 2,
            _ => 1,
        };
        if let Some((_, right)) = known
            .iter()
            .filter(|(k, _)| k.chars().count().abs_diff(n) <= most)
            .map(|(k, v)| (edits(&p, k), v))
            .filter(|(d, _)| *d <= most)
            .min_by_key(|(d, _)| *d)
        {
            let start = w.w.find(|c: char| c.is_alphanumeric()).unwrap_or(0);
            let end =
                w.w.rfind(|c: char| c.is_alphanumeric())
                    .map_or(w.w.len(), |i| {
                        i + w.w[i..].chars().next().map_or(1, char::len_utf8)
                    });
            w.w = format!("{}{}{}", &w.w[..start], right, &w.w[end..]);
        }
    }
}

/// Spoken numbers after a name in capitals become digits: "GTA cinq" → "GTA 5".
pub fn fix_numbers(words: &mut [Word]) {
    const NUMBERS: &[(&str, &str)] = &[
        ("un", "1"),
        ("deux", "2"),
        ("trois", "3"),
        ("quatre", "4"),
        ("cinq", "5"),
        ("six", "6"),
        ("sept", "7"),
        ("v", "5"),
        ("vi", "6"),
        ("five", "5"),
        ("six", "6"),
    ];
    for i in 1..words.len() {
        let prev = &words[i - 1].w;
        let is_name = prev.chars().count() >= 2 && prev.chars().all(|c| c.is_ascii_uppercase());
        if !is_name {
            continue;
        }
        let word = &words[i].w;
        let core_len = word.trim_end_matches(['.', ',', '!', '?']).len();
        let (core, rest) = word.split_at(core_len);
        if let Some((_, digit)) = NUMBERS.iter().find(|(n, _)| core.eq_ignore_ascii_case(n)) {
            words[i].w = format!("{digit}{rest}");
        }
    }
}

#[cfg(test)]
mod sentence_tests {
    use super::*;

    #[test]
    fn a_part_ends_where_its_sentence_does() {
        let mut words = vec![
            w("Il", 1.0),
            w("tire.", 1.4),
            w("C'est", 6.0),
            w("magnifique.", 6.4),
            w("Mais", 6.8),
            w("à", 7.1),
            w("première", 7.4),
            w("vue", 7.7),
            w("on", 8.0),
            w("pourrait", 8.3),
            w("croire.", 8.6),
        ];
        let at = |words: &[Word], end: f64| {
            to_sentence_end(&[Segment { start: 0.5, end }], words)[0].end
        };
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(at(&words, 7.5), 6.7), "the next idea just began: out");
        assert!(near(at(&words, 8.5), 8.9), "nearly said: finished");
        assert!(near(at(&words, 6.75), 6.75), "already on a full stop");
        // the sentence never closes in reach: back to the last one that did
        words.truncate(10);
        for i in 0..20 {
            words.push(w("et", 8.6 + 0.3 * f64::from(i)));
        }
        assert!(near(at(&words, 9.4), 6.7));
    }

    #[test]
    fn a_word_held_until_the_next_lets_none_of_it_in() {
        let mut haut = w("haut.", 9.0);
        haut.e = 10.4;
        let words = [haut, w("Pas", 10.4)];
        let seg = [Segment {
            start: 2.0,
            end: 10.2,
        }];
        assert!((settle(&seg, &words, 1.2, 60.0)[0].end - 10.32).abs() < 1e-6);
    }

    #[test]
    fn a_word_held_over_the_silence_is_over_before_it() {
        let mut held = w("profonde.", 10.0);
        held.e = 11.0;
        assert!((spoken_end(&held) - 10.36).abs() < 1e-6);
        held.e = 10.2;
        assert!((spoken_end(&held) - 10.2).abs() < 1e-6);
    }

    #[test]
    fn a_pause_after_a_little_word_is_not_an_end() {
        let words = [
            w("Il", 1.0),
            w("a", 1.3),
            w("du", 1.6),
            w("mal", 1.9),
            w("à", 2.2),
            w("courir", 3.4),
            w("Bon", 9.0),
        ];
        let end = to_sentence_end(
            &[Segment {
                start: 0.5,
                end: 2.6,
            }],
            &words,
        )[0]
        .end;
        assert!((end - words[5].e).abs() < 1e-6, "{end}");
    }

    #[test]
    fn the_reaction_stops_before_the_next_sentence() {
        let words = [w("Voilà.", 9.0), w("Ensuite", 9.7)];
        let seg = [Segment {
            start: 2.0,
            end: 9.3,
        }];
        assert!((settle(&seg, &words, 1.2, 60.0)[0].end - 9.62).abs() < 1e-6);
        assert!((settle(&seg, &words[..1], 1.2, 60.0)[0].end - 10.5).abs() < 1e-6);
    }

    fn w(w: &str, s: f64) -> Word {
        Word {
            w: w.into(),
            s,
            e: s + 0.3,
            speaker: None,
        }
    }

    #[test]
    fn a_part_starts_where_its_sentence_does() {
        let words = vec![
            w("Bon.", 8.0),
            w("J'ai", 9.0),
            w("infiltré", 9.4),
            w("la", 9.8),
            w("prison", 10.1),
            w("Après", 12.0),
            w("une", 12.4),
        ];
        let at = |start: f64| from_sentence_start(&[Segment { start, end: 20.0 }], &words)[0].start;
        assert_eq!(at(9.8), 9.0, "back to the word after the full stop");
        assert_eq!(at(12.4), 12.0, "back to the word after the pause");
        assert_eq!(at(12.0), 12.0, "already on a sentence's first word");
        let two = from_sentence_start(
            &[
                Segment {
                    start: 2.0,
                    end: 9.5,
                },
                Segment {
                    start: 9.8,
                    end: 15.0,
                },
            ],
            &words,
        );
        assert_eq!(two[1].start, 9.8, "never into the part before");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_clip_ends_after_its_last_word_and_a_little_more() {
        let w = |s: f64, e: f64| Word {
            w: "mot".into(),
            s,
            e,
            speaker: None,
        };
        let words = [w(9.6, 10.4), w(19.7, 20.6)];
        let segs = [
            Segment {
                start: 2.0,
                end: 10.0,
            },
            Segment {
                start: 12.0,
                end: 20.0,
            },
        ];
        let out = settle(&segs, &words, 1.2, 21.0);
        assert_eq!(out[0].end, 10.55, "not cut mid-word");
        assert_eq!(out[1].end, 21.0, "the reaction plays out, within the video");
        let out = settle(&segs, &[], 1.2, 100.0);
        assert_eq!((out[0].end, out[1].end), (10.0, 21.2));
    }

    use super::*;

    fn w(text: &str, s: f64, e: f64) -> Word {
        Word {
            w: text.into(),
            s,
            e,
            speaker: None,
        }
    }

    #[test]
    fn dead_air_goes_but_not_at_a_peak_nor_under_noise() {
        let seg = Segment {
            start: 0.0,
            end: 20.0,
        };
        let words = [
            w("on", 0.2, 1.0),
            w("y", 1.1, 2.0),
            w("va", 4.0, 5.0),
            w("allez", 8.0, 9.0),
            w("go", 9.1, 19.0),
        ];
        let out = without_pauses(&seg, &words, &[], |_, _| true);
        assert_eq!(out.len(), 3, "{out:?}");
        assert!((out[0].end - 2.18).abs() < 1e-9 && (out[1].start - 3.82).abs() < 1e-9);
        assert!((out[2].start - 7.82).abs() < 1e-9 && out[2].end == 20.0);
        let kept = without_pauses(&seg, &words, &[6.0], |_, _| true);
        assert_eq!(kept.len(), 2, "the peak's silence stays: {kept:?}");
        let loud = without_pauses(&seg, &words, &[], |a, _| a > 4.0);
        assert_eq!(
            loud.len(),
            2,
            "the game is loud in the first pause: {loud:?}"
        );
    }

    #[test]
    fn clock_goes_both_ways() {
        assert_eq!(clock(723.44), "12:03.4");
        assert_eq!(clock(3723.0), "1:02:03.0");
        assert_eq!(parse_clock("12:03.4"), Some(723.4));
        assert_eq!(parse_clock("1:02:03"), Some(3723.0));
        assert_eq!(parse_clock("75,5"), Some(75.5));
        assert_eq!(parse_clock("a:b"), None);
        assert_eq!(parse_clock("-3"), None);
    }

    #[test]
    fn lines_break_on_pauses_and_sentences() {
        let words = vec![
            w("Salut", 0.0, 0.3),
            w("à", 0.3, 0.4),
            w("tous.", 0.4, 0.8),
            w("Ensuite", 2.5, 2.9),
        ];
        let l = lines(&words);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].text, "Salut à tous.");
        assert_eq!(l[1].start, 2.5);
        assert_eq!(
            transcript(&words),
            "00:00.0 Salut à tous.\n00:02.5 Ensuite\n"
        );
    }

    #[test]
    fn tighten_skips_silence_and_fillers_but_keeps_the_end() {
        let words = vec![
            w("Euh,", 10.4, 10.6),
            w("alors", 10.7, 10.9),
            w("regardez", 11.2, 11.6),
        ];
        let out = tighten(
            &[Segment {
                start: 10.0,
                end: 20.0,
            }],
            &words,
            0.15,
        );
        assert_eq!(out.len(), 1);
        assert!((out[0].start - 11.05).abs() < 1e-9);
        assert_eq!(out[0].end, 20.0);
    }

    #[test]
    fn numbers_after_a_name_become_digits() {
        let mut words = vec![
            w("GTA", 0.0, 0.2),
            w("cinq,", 0.2, 0.4),
            w("cinq", 0.5, 0.6),
        ];
        fix_numbers(&mut words);
        assert_eq!(words[1].w, "5,");
        assert_eq!(words[2].w, "cinq");
    }
}

#[cfg(test)]
mod loop_tests {
    use super::{UNCLEAR, Word, looped_share, unlooped};

    fn say(text: &str, from: f64) -> Vec<Word> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| Word {
                w: w.into(),
                s: from + i as f64 * 0.3,
                e: from + i as f64 * 0.3 + 0.25,
                speaker: None,
            })
            .collect()
    }

    #[test]
    fn a_line_repeated_for_minutes_is_marked_not_understood() {
        let mut words = say("on a fini le jeu il nous manque juste quatre succès", 0.0);
        let looped = "je vais aller à cette dernière salle ".repeat(12);
        words.extend(say(&looped, 10.0));
        words.extend(say("oh non il a sauté dans le vide Sacha", 40.0));
        assert!(looped_share(&words) > 0.5);
        let read = unlooped(&words);
        let text: Vec<&str> = read.iter().map(|w| w.w.as_str()).collect();
        assert!(text.contains(&UNCLEAR), "{text:?}");
        assert!(read.len() < 40, "{}", read.len());
        assert_eq!(
            read.last().unwrap().w,
            "Sacha",
            "the speech after the loop stays"
        );
        assert_eq!(read[0].w, "on");
    }

    #[test]
    fn ordinary_speech_is_left_alone() {
        let words = say(
            "là il nous manque juste quatre succès c'est faire quinze minutes ici c'est pour ça \
             qu'on est là à rien faire il faut qu'on soit quatre pour faire tout le jeu en \
             cauchemar et puis sinon en multijoueur pour faire deux autres modes",
            0.0,
        );
        assert_eq!(looped_share(&words), 0.0);
        assert_eq!(unlooped(&words), words);
    }
}

#[cfg(test)]
mod spelling_tests {
    use super::{Word, drop_fillers, spell};

    #[test]
    fn hesitations_go_and_names_take_the_accounts_spelling() {
        let w = |t: &str| Word {
            w: t.into(),
            s: 0.0,
            e: 0.1,
            speaker: None,
        };
        let mut words = vec![
            w("Euh,"),
            w("skisox"),
            w("joue"),
            w("à"),
            w("Shedule"),
            w("hum"),
        ];
        drop_fillers(&mut words);
        spell(&mut words, &["skeesox".into(), "Schedule".into()]);
        let said: Vec<&str> = words.iter().map(|w| w.w.as_str()).collect();
        assert_eq!(said, vec!["skeesox", "joue", "à", "Schedule"]);
        let mut close = vec![w("«chose»")];
        spell(&mut close, &["choix".into()]);
        assert_eq!(
            close[0].w, "«chose»",
            "two letters off a short word is another word"
        );
        let mut kept = vec![w("Skisox,")];
        spell(&mut kept, &["skeesox".into()]);
        assert_eq!(kept[0].w, "skeesox,");
    }
}
