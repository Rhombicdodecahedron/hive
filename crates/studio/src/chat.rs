//! A stream's chat replay beside the video (`<name>.chat.json`, `[{"t", "user", "text"}]`): where
//! the viewers reacted, written into the transcript the LLM reads, so it sees the moments the
//! stream lived as well as what was said.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::words::clock;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// Seconds into the video.
    pub t: f64,
    #[serde(default)]
    pub user: String,
    pub text: String,
}

pub fn path_for(video: &Path) -> PathBuf {
    video.with_extension("chat.json")
}

/// The chat beside the video, if there is one that reads.
pub fn load(video: &Path) -> Option<Vec<Message>> {
    let text = fs::read_to_string(path_for(video)).ok()?;
    let mut m: Vec<Message> = serde_json::from_str(&text).ok()?;
    m.sort_by(|a, b| a.t.total_cmp(&b.t));
    (!m.is_empty()).then_some(m)
}

/// How long a stretch of chat is counted together.
const STEP: f64 = 10.0;

/// A stretch where the chat reacted: when, how many messages, the words most repeated.
#[derive(Debug, Clone, PartialEq)]
pub struct Burst {
    pub t: f64,
    pub messages: usize,
    pub top: Vec<(String, usize)>,
}

/// Stretches with at least three times the usual number of messages (and five at least), with
/// what was typed most: laughs and emotes ("MDR", "KEKW", "😂") say what kind of moment it was.
pub fn bursts(msgs: &[Message]) -> Vec<Burst> {
    let Some(last) = msgs.last() else {
        return vec![];
    };
    let n = (last.t / STEP) as usize + 1;
    let mut counts = vec![0usize; n];
    for m in msgs {
        counts[(m.t.max(0.0) / STEP) as usize] += 1;
    }
    let mut sorted = counts.clone();
    sorted.sort_unstable();
    let usual = sorted[sorted.len() / 2].max(1);
    let bar = (usual * 3).max(5);
    let mut out = Vec::new();
    for (i, &c) in counts.iter().enumerate() {
        if c < bar {
            continue;
        }
        let (a, b) = (i as f64 * STEP, (i + 1) as f64 * STEP);
        let mut words: HashMap<String, usize> = HashMap::new();
        for m in msgs.iter().filter(|m| m.t >= a && m.t < b) {
            // a word counts once per message: one spammer isn't the chat
            let mut seen = std::collections::HashSet::new();
            for w in m.text.split_whitespace() {
                let w = w
                    .trim_matches(|c: char| c.is_ascii_punctuation())
                    .to_lowercase();
                if w.chars().count() >= 2 && seen.insert(w.clone()) {
                    *words.entry(w).or_default() += 1;
                }
            }
        }
        let mut top: Vec<(String, usize)> = words.into_iter().filter(|(_, n)| *n >= 2).collect();
        top.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
        top.truncate(4);
        out.push(Burst {
            t: a,
            messages: c,
            top,
        });
    }
    out
}

/// The transcript with a `[chat]` line where the chat reacted, in time order.
pub fn annotate(transcript: &str, bursts: &[Burst]) -> String {
    insert(
        transcript,
        bursts.iter().map(|b| (b.t, chat_line(b))).collect(),
    )
}

/// The transcript with lines of its own (each ending with a newline) where their time falls.
pub fn insert(transcript: &str, mut extra: Vec<(f64, String)>) -> String {
    if extra.is_empty() {
        return transcript.to_owned();
    }
    extra.sort_by(|a, b| a.0.total_cmp(&b.0));
    let line_time = |l: &str| {
        l.split_whitespace()
            .next()
            .and_then(crate::words::parse_clock)
    };
    let mut out = String::with_capacity(transcript.len() + extra.len() * 60);
    let mut pending = extra.into_iter().peekable();
    for line in transcript.lines() {
        if let Some(t) = line_time(line) {
            while let Some((_, l)) = pending.next_if(|e| e.0 <= t) {
                out.push_str(&l);
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    for (_, l) in pending {
        out.push_str(&l);
    }
    out
}

fn chat_line(b: &Burst) -> String {
    let top: Vec<String> = b.top.iter().map(|(w, n)| format!("{w} ×{n}")).collect();
    format!(
        "{} [chat] {} messages in 10 s{}\n",
        clock(b.t),
        b.messages,
        if top.is_empty() {
            String::new()
        } else {
            format!(": {}", top.join(", "))
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(t: f64, text: &str) -> Message {
        Message {
            t,
            user: "u".into(),
            text: text.into(),
        }
    }

    #[test]
    fn bursts_stand_out_from_the_usual_chat_and_land_in_the_transcript() {
        let mut m: Vec<Message> = (0..60).map(|i| msg(i as f64 * 5.0, "salut")).collect();
        for i in 0..14 {
            m.push(msg(
                121.0 + i as f64 * 0.5,
                if i % 2 == 0 { "MDR mdr" } else { "KEKW" },
            ));
        }
        m.sort_by(|a, b| a.t.total_cmp(&b.t));
        let b = bursts(&m);
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!((b[0].t, b[0].messages), (120.0, 16));
        assert_eq!(b[0].top[0], ("kekw".to_string(), 7));
        assert_eq!(b[0].top[1], ("mdr".to_string(), 7));

        let t = "01:58.0 il saute\n02:05.3 et là il tombe\n";
        let a = annotate(t, &b);
        assert_eq!(
            a,
            "01:58.0 il saute\n02:00.0 [chat] 16 messages in 10 s: kekw ×7, mdr ×7, salut ×2\n02:05.3 et là il tombe\n"
        );
        assert_eq!(annotate(t, &[]), t);
    }
}
