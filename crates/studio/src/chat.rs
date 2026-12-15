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

/// A stretch where the chat reacted: when, how many messages from how many people, how far
/// above the usual, what kind of reaction, the words most repeated.
#[derive(Debug, Clone, PartialEq)]
pub struct Burst {
    pub t: f64,
    pub messages: usize,
    pub chatters: usize,
    /// People writing, over the usual around that time.
    pub times: f64,
    /// laughing, hype, shock, cringe, sad, rage, asking for a clip: what most messages were.
    pub kind: Option<&'static str>,
    pub top: Vec<(String, usize)>,
}

/// Around a stretch, how far the chat's usual is taken: five minutes each side, as a stream's
/// chat livens up and calms down over hours.
const AROUND: usize = 30;
/// People writing over the usual for a stretch to count: one spammer can't make it.
const SPIKE: f64 = 2.5;
const FEWEST: usize = 5;

/// What chat words say about a moment, French and English, emotes included. A message counts
/// for each kind it has a word of.
const KINDS: &[(&str, &[&str])] = &[
    (
        "laughing",
        &[
            "mdr",
            "ptdr",
            "jpp",
            "xptdr",
            "lol",
            "lul",
            "lulw",
            "kekw",
            "kek",
            "omegalul",
            "icant",
            "lmao",
            "lmfao",
            "xd",
            "haha",
            "hahaha",
            "pepelaugh",
            "😂",
            "🤣",
            "💀",
        ],
    ),
    (
        "asking for a clip",
        &[
            "clip", "clippe", "clipper", "clipez", "clipé", "clipit", "📎",
        ],
    ),
    (
        "shock",
        &[
            "wtf", "omg", "quoi", "what", "monkas", "monkaw", "noway", "nan", "hein", "😳", "😱",
            "🤯", "😮",
        ],
    ),
    (
        "hype",
        &[
            "pog",
            "pogchamp",
            "poggers",
            "pogu",
            "gg",
            "ez",
            "clutch",
            "letsgo",
            "incroyable",
            "insane",
            "masterclass",
            "🔥",
            "🐐",
        ],
    ),
    (
        "cringe",
        &["cringe", "malaise", "gênant", "genant", "yikes", "😬"],
    ),
    ("sad", &["sadge", "rip", "pepehands", "😭", "💔"]),
    ("rage", &["madge", "😡", "🤬"]),
];

fn kinds_of(text: &str) -> Vec<&'static str> {
    let low = text.to_lowercase();
    let words: Vec<&str> = low
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .collect();
    KINDS
        .iter()
        .filter(|(_, tokens)| {
            tokens.iter().any(|t| {
                if t.is_ascii() {
                    words.contains(t) || (t.len() >= 4 && words.iter().any(|w| w.starts_with(t)))
                } else {
                    low.contains(t)
                }
            })
        })
        .map(|(k, _)| *k)
        .collect()
}

fn median(mut v: Vec<usize>) -> usize {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[v.len() / 2]
}

/// Stretches where at least 2.5 times as many people wrote as usual around then (and five
/// at least): unique people, so one spammer is not the chat, and the usual of that hour, so a
/// quiet stream's spike counts as much as a busy one's. With what was typed most and the kind
/// of reaction it says (a laugh, a shock, a clip asked for).
pub fn bursts(msgs: &[Message]) -> Vec<Burst> {
    let Some(last) = msgs.last() else {
        return vec![];
    };
    let n = (last.t / STEP) as usize + 1;
    let mut counts = vec![0usize; n];
    let mut people: Vec<std::collections::HashSet<&str>> = vec![Default::default(); n];
    for m in msgs {
        let i = (m.t.max(0.0) / STEP) as usize;
        counts[i] += 1;
        // without a name, the message itself stands for its writer
        let who = if m.user.is_empty() {
            m.text.as_str()
        } else {
            m.user.as_str()
        };
        people[i].insert(who);
    }
    let chatters: Vec<usize> = people.iter().map(|p| p.len()).collect();
    let nonzero: Vec<usize> = chatters.iter().copied().filter(|&c| c > 0).collect();
    let floor = {
        let mut v = nonzero.clone();
        v.sort_unstable();
        v.get(v.len() / 4).copied().unwrap_or(0).max(2)
    };
    let mut out = Vec::new();
    for i in 0..n {
        let c = chatters[i];
        let around = chatters[i.saturating_sub(AROUND)..(i + AROUND + 1).min(n)].to_vec();
        let usual = median(around).max(floor);
        if c < FEWEST || (c as f64) < usual as f64 * SPIKE {
            continue;
        }
        let (a, b) = (i as f64 * STEP, (i + 1) as f64 * STEP);
        let mut words: HashMap<String, usize> = HashMap::new();
        let mut kinds: HashMap<&'static str, usize> = HashMap::new();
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
            for k in kinds_of(&m.text) {
                *kinds.entry(k).or_default() += 1;
            }
        }
        let mut top: Vec<(String, usize)> = words.into_iter().filter(|(_, n)| *n >= 2).collect();
        top.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
        top.truncate(4);
        // the kind a good share of the messages share, not one message among fifty
        let kind = kinds
            .into_iter()
            .filter(|(_, k)| *k * 4 >= counts[i])
            .max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(x.0)))
            .map(|(k, _)| k);
        out.push(Burst {
            t: a,
            messages: counts[i],
            chatters: c,
            times: c as f64 / usual as f64,
            kind,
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
        "{} [chat] {} people wrote in 10 s, {:.1}× the usual{}{}\n",
        clock(b.t),
        b.chatters,
        b.times,
        b.kind.map(|k| format!(", {k}")).unwrap_or_default(),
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

    fn msg(t: f64, user: &str, text: &str) -> Message {
        Message {
            t,
            user: user.into(),
            text: text.into(),
        }
    }

    #[test]
    fn bursts_stand_out_from_the_usual_chat_and_land_in_the_transcript() {
        // two regulars, every 5 s
        let mut m: Vec<Message> = (0..60)
            .map(|i| msg(i as f64 * 5.0, if i % 2 == 0 { "a" } else { "b" }, "salut"))
            .collect();
        for i in 0..14 {
            m.push(msg(
                121.0 + i as f64 * 0.5,
                &format!("viewer{i}"),
                if i % 2 == 0 { "MDR mdr" } else { "KEKW" },
            ));
        }
        m.sort_by(|a, b| a.t.total_cmp(&b.t));
        let b = bursts(&m);
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!((b[0].t, b[0].messages, b[0].chatters), (120.0, 16, 16));
        assert_eq!(b[0].kind, Some("laughing"));
        assert_eq!(b[0].top[0], ("kekw".to_string(), 7));

        let t = "01:58.0 il saute\n02:05.3 et là il tombe\n";
        let a = annotate(t, &b);
        assert_eq!(
            a,
            "01:58.0 il saute\n02:00.0 [chat] 16 people wrote in 10 s, 8.0× the usual, laughing: kekw ×7, mdr ×7, salut ×2\n02:05.3 et là il tombe\n"
        );
        assert_eq!(annotate(t, &[]), t);
    }

    #[test]
    fn one_spammer_is_not_the_chat() {
        let mut m: Vec<Message> = (0..60).map(|i| msg(i as f64 * 5.0, "a", "salut")).collect();
        for i in 0..30 {
            m.push(msg(121.0 + i as f64 * 0.2, "spam", "CLIP CLIP"));
        }
        m.sort_by(|a, b| a.t.total_cmp(&b.t));
        assert!(bursts(&m).is_empty());
    }

    #[test]
    fn the_kind_of_reaction_is_read_in_french_and_english() {
        assert_eq!(kinds_of("PTDR il est mort 😂"), vec!["laughing"]);
        assert_eq!(kinds_of("clip ça vite"), vec!["asking for a clip"]);
        assert_eq!(kinds_of("WTF quoi ?!"), vec!["shock"]);
        assert!(kinds_of("bonne soirée").is_empty());
    }
}
