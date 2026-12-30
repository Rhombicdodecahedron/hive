//! A moment worth a clip: which parts of the video, the hook written on top, the post's
//! description, and why it should work.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::words::{clock, parse_clock};
use crate::{Error, Result};

/// A part of the source video, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
}

impl Segment {
    pub fn len(&self) -> f64 {
        self.end - self.start
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }
}

impl std::fmt::Display for Segment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", clock(self.start), clock(self.end))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    /// Its number among the moments proposed for a video, from 1; 0: not numbered (made by
    /// hand). Steps in `events.jsonl` name it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u32,
    /// One to four parts, in order; the clip plays them back to back.
    pub segments: Vec<Segment>,
    /// The line written on top of the clip.
    pub hook: String,
    /// The post's description, hashtags included.
    pub caption: String,
    /// fail, surprise, comparison, secret, funny, tip… (free text)
    #[serde(default)]
    pub kind: String,
    /// Why it should work, in a sentence.
    #[serde(default)]
    pub why: String,
    /// How sure the LLM is, 1 to 10.
    #[serde(default)]
    pub score: f64,
    /// What the edit does at its high points, a template's clips only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// The second of the video where the peak is, when the clip opens on it (a scream, a
    /// crash) before going back to the setup; None: it plays in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tease: Option<f64>,
    /// The line that makes the clip (the punchline, the cry), shown big when it is said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punch: Option<Punch>,
    /// Words of the clip that carry it (a name, a number, the key word): in colour in the
    /// captions whenever they show.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A line said in the clip, written big on screen as it is said: the key point a viewer
/// remembers, as the clip edits that make people stop on a statement do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Punch {
    /// When it starts being said, a time of the video.
    pub at: f64,
    pub text: String,
}

/// Words in colour in a clip's captions, at most: more and none stands out.
pub const KEYWORDS: usize = 4;

/// The longest punch line shown: past it, it is a sentence, not a punch.
pub const PUNCH_WORDS: usize = 8;

/// A punch line kept: said inside the clip, short, with something to show.
pub fn keep_punch(p: Option<Punch>, segments: &[Segment]) -> Option<Punch> {
    let p = p?;
    let text = p
        .text
        .trim()
        .trim_matches(['"', '«', '»', '“', '”'])
        .trim()
        .to_owned();
    let words = text.split_whitespace().count();
    let inside = segments
        .iter()
        .any(|s| p.at >= s.start && p.at <= s.end - 0.5);
    (inside && (1..=PUNCH_WORDS).contains(&words)).then_some(Punch { at: p.at, text })
}

/// An effect at a time of the source: "zoom" (a slow push in on the peak), "cam" (the
/// streamer's camera big while they react) or "scare" (a shake and a flash, on a jump scare).
/// The director's ("fast", "replay", "freeze", "note", "wide") are played by `stage.rs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    pub kind: String,
    pub at: f64,
    /// Where it ends; None: as long as its kind lasts by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<f64>,
    /// A face shown big: how tall, as a share of the screen (0.35 to 0.95); None: 0.75.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// A "note": what is written on the picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A "fast" stretch: how many times faster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// A "replay": where across the picture the instant is, 0 left to 1 right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
}

/// The effects kept: known kinds, inside the clip's parts, four at most, and a camera shown big
/// or a face pushed in on only twice each (more is a different clip).
pub fn keep_effects(effects: Vec<Effect>, segments: &[Segment]) -> Vec<Effect> {
    let inside = |t: f64| {
        segments
            .iter()
            .any(|s| t >= s.start - 0.3 && t <= s.end + 0.3)
    };
    let mut out: Vec<Effect> = Vec::new();
    for e in effects {
        let kind = e.kind.trim().to_lowercase();
        if !matches!(kind.as_str(), "zoom" | "cam" | "scare" | "face" | "payoff") || !inside(e.at) {
            continue;
        }
        // where the story lands: the edit's sound on it, once
        if kind == "payoff" {
            if !out.iter().any(|x| x.kind == "payoff") {
                out.push(Effect { kind, ..e });
            }
            continue;
        }
        if matches!(kind.as_str(), "cam" | "face")
            && out.iter().filter(|x| x.kind == kind).count() >= 2
        {
            continue;
        }
        out.push(Effect {
            kind,
            until: e.until.filter(|&u| u > e.at),
            size: e.size.map(|s| s.clamp(0.35, 0.95)),
            ..e
        });
        if out.iter().filter(|x| x.kind != "payoff").count() == 4 {
            break;
        }
    }
    out
}

/// Parts this close play through: a jump of a second or two looks like a glitch.
const PLAY_THROUGH: f64 = 4.0;

/// Parts a few seconds apart played through: a jump of a second or two looks like a glitch.
pub fn played_through(segments: &[Segment]) -> Vec<Segment> {
    let mut merged: Vec<Segment> = Vec::new();
    for s in segments {
        match merged.last_mut() {
            Some(last) if s.start - last.end <= PLAY_THROUGH => last.end = last.end.max(s.end),
            _ => merged.push(*s),
        }
    }
    merged
}

impl Moment {
    pub fn length(&self) -> f64 {
        self.segments.iter().map(Segment::len).sum()
    }

    pub fn span(&self) -> Segment {
        Segment {
            start: self.segments.first().map_or(0.0, |s| s.start),
            end: self.segments.last().map_or(0.0, |s| s.end),
        }
    }

    /// The parts as `12:03.4-12:20.0,12:31.0-12:40.5`.
    pub fn segments_text(&self) -> String {
        self.segments
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Put the parts in order, inside the video, without overlaps or crumbs, and check the
    /// clip lands near the wanted length.
    pub fn validated(mut self, duration: f64, min: f64, max: f64) -> Result<Self, String> {
        self.segments
            .retain(|s| s.start.is_finite() && s.end.is_finite());
        for s in &mut self.segments {
            s.start = s.start.clamp(0.0, duration);
            s.end = s.end.clamp(0.0, duration);
        }
        self.segments.retain(|s| s.len() >= 0.5);
        self.segments.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut merged: Vec<Segment> = Vec::new();
        for s in self.segments {
            match merged.last_mut() {
                Some(last) if s.start <= last.end + 0.3 => last.end = last.end.max(s.end),
                _ => merged.push(s),
            }
        }
        self.segments = merged;
        if self.segments.is_empty() {
            return Err("no usable part".into());
        }
        if self.segments.len() > 4 {
            return Err(format!("{} parts, too choppy", self.segments.len()));
        }
        let len = self.length();
        if len < min - 3.0 || len > max + 8.0 {
            return Err(format!("{len:.0} s long, wanted {min:.0} to {max:.0} s"));
        }
        self.hook = self.hook.trim().to_owned();
        self.caption = self.caption.trim().to_owned();
        if self.hook.is_empty() {
            return Err("no hook".into());
        }
        self.effects = keep_effects(std::mem::take(&mut self.effects), &self.segments);
        Ok(self)
    }

    /// Two moments that share most of their time are the same moment.
    pub fn overlaps(&self, other: &Moment) -> bool {
        let shared: f64 = self
            .segments
            .iter()
            .flat_map(|a| other.segments.iter().map(move |b| (a, b)))
            .map(|(a, b)| (a.end.min(b.end) - a.start.max(b.start)).max(0.0))
            .sum();
        shared > 0.4 * self.length().min(other.length())
    }
}

/// What the second look, with the frames, decided about a moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Story {
    pub keep: bool,
    /// Where to cut it now that its beats are seen; empty: as first proposed.
    pub segments: Vec<Segment>,
    pub hook: String,
    /// hook, story, emotion, alone: 0 to 10 each; None: not scored.
    pub scores: Option<[f64; 4]>,
    pub why: String,
    /// The edit's effects, placed from what the frames show; None: left as proposed.
    pub effects: Option<Vec<Effect>>,
    /// The peak to open the clip on, when it should open on it.
    pub tease: Option<f64>,
    /// The line that makes the clip, to show big.
    pub punch: Option<Punch>,
    pub keywords: Vec<String>,
}

impl Story {
    /// The four scores averaged, 0 to 10.
    pub fn score(&self) -> Option<f64> {
        self.scores.map(|s| s.iter().sum::<f64>() / 4.0)
    }
}

/// The answer of the second look. Unreadable: kept as it was, so a confused answer never
/// loses a moment the first pass liked.
pub fn parse_story(answer: &str) -> Option<Story> {
    let v = extract_json(answer)?;
    let num = |k: &str| {
        v.get("scores")
            .and_then(|s| s.get(k))
            .and_then(time)
            .unwrap_or(5.0)
            .clamp(0.0, 10.0)
    };
    Some(Story {
        keep: v.get("keep").and_then(Value::as_bool).unwrap_or(true),
        segments: match v.get("segments") {
            Some(Value::Array(parts)) => parts.iter().filter_map(segment).collect(),
            _ => vec![],
        },
        hook: v
            .get("hook")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        scores: v
            .get("scores")
            .is_some_and(Value::is_object)
            .then(|| [num("hook"), num("story"), num("emotion"), num("alone")]),
        why: v
            .get("why")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        effects: v
            .get("effects")
            .and_then(Value::as_array)
            .map(|l| effects(l))
            .map(|mut l| {
                // the payoff the beats name: where the edit's sound lands
                if let Some(at) = v.get("beats").and_then(|b| b.get("payoff")).and_then(time) {
                    l.push(Effect {
                        kind: "payoff".into(),
                        at,
                        until: None,
                        size: None,
                        text: None,
                        speed: None,
                        x: None,
                    });
                }
                l
            }),
        tease: v
            .get("open_on_peak")
            .and_then(Value::as_bool)
            .filter(|&open| open)
            .and_then(|_| v.get("beats")?.get("payoff"))
            .and_then(time),
        keywords: v
            .get("keywords")
            .and_then(Value::as_array)
            .map(|l| {
                l.iter()
                    .filter_map(Value::as_str)
                    .map(|k| k.trim().to_owned())
                    .filter(|k| !k.is_empty() && !k.contains(' '))
                    .take(KEYWORDS)
                    .collect()
            })
            .unwrap_or_default(),
        punch: v.get("punch").and_then(|p| {
            Some(Punch {
                at: time(p.get("at")?)?,
                text: p.get("text")?.as_str()?.to_owned(),
            })
        }),
    })
}

/// A story told over two clips: part 1 stops right before its outcome, part 2 shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Teaser {
    pub part1: Vec<Segment>,
    pub part2: Vec<Segment>,
    pub hook1: String,
    pub hook2: String,
    pub caption: String,
    pub why: String,
    pub score: f64,
}

impl Teaser {
    /// Its two parts as moments, each cut to the wanted length.
    pub fn moments(&self, duration: f64, min: f64, max: f64) -> Result<(Moment, Moment), String> {
        let part = |segments: &[Segment], hook: &str| {
            Moment {
                id: 0,
                segments: segments.to_vec(),
                hook: hook.to_owned(),
                caption: self.caption.clone(),
                kind: "teaser".into(),
                why: self.why.clone(),
                score: self.score,
                effects: vec![],
                tease: None,
                punch: None,
                keywords: vec![],
            }
            .validated(duration, min, max)
        };
        let one = part(&self.part1, &self.hook1)?;
        let mut part2 = self.part2.clone();
        let end1 = one.segments.last().map_or(0.0, |s| s.end);
        // part 2 opens on the last seconds of part 1, for whoever saw it to know where they are
        if let Some(first) = part2.first_mut()
            && first.start > end1 - RECAP + 1.0
            && first.start < end1 + 30.0
        {
            first.start = (end1 - RECAP).max(one.segments[0].start);
        }
        let two = part(&part2, &self.hook2)?;
        if two.segments[0].start < one.segments[0].start {
            return Err("part 2 starts before part 1".into());
        }
        Ok((one, two))
    }
}

/// Seconds of part 1 that part 2 opens on.
pub const RECAP: f64 = 3.0;

/// The look at a teaser's frames: keep it or not, and where part 1 must stop instead.
pub fn parse_teaser_check(answer: &str) -> Option<(bool, Option<f64>, String)> {
    let v = extract_json(answer)?;
    Some((
        v.get("keep").and_then(Value::as_bool)?,
        v.get("cliff").and_then(time),
        v.get("why")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
    ))
}

/// The teasers in an answer, unreadable ones left out.
pub fn parse_teasers(answer: &str) -> Vec<Teaser> {
    let Some(Value::Array(list)) = extract_json(answer) else {
        return vec![];
    };
    let parts = |v: Option<&Value>| match v {
        Some(Value::Array(p)) => p.iter().filter_map(segment).collect::<Vec<_>>(),
        _ => vec![],
    };
    let text = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    list.iter()
        .filter_map(|v| {
            let t = Teaser {
                part1: parts(v.get("part1")),
                part2: parts(v.get("part2")),
                hook1: text(v, "hook1"),
                hook2: text(v, "hook2"),
                caption: text(v, "caption"),
                why: text(v, "why"),
                score: v.get("score").and_then(time).unwrap_or(5.0),
            };
            (!t.part1.is_empty() && !t.part2.is_empty() && !t.hook1.is_empty()).then_some(t)
        })
        .collect()
}

/// The camera check's answer: whether each picture shows a webcam. None: unreadable.
pub fn parse_webcam_seen(answer: &str) -> Option<Vec<bool>> {
    let v = extract_json(answer)?;
    let seen: Vec<bool> = v
        .get("webcam")?
        .as_array()?
        .iter()
        .filter_map(Value::as_bool)
        .collect();
    (!seen.is_empty()).then_some(seen)
}

/// What the last look, from the clip's words, found about its thread.
#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub ok: bool,
    /// The lines that refer to something the clip lacks.
    pub loose: Vec<String>,
    /// The cut that ties them; empty: none given.
    pub segments: Vec<Segment>,
    pub drop: bool,
    pub story: String,
}

/// The edges the thread check saw an action under way at, as "part 1 start: a monster running at
/// him". Any of them makes a clip loose, whatever its `ok` says.
fn under_way(v: &Value) -> Vec<String> {
    v.get("edges")
        .and_then(Value::as_array)
        .map(|edges| {
            edges
                .iter()
                .filter(|e| e.get("under_way").and_then(Value::as_bool) == Some(true))
                .map(|e| {
                    format!(
                        "part {} {}: {}",
                        e.get("part").and_then(Value::as_u64).unwrap_or(0),
                        e.get("at").and_then(Value::as_str).unwrap_or(""),
                        e.get("screen")
                            .and_then(Value::as_str)
                            .unwrap_or("an action under way")
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The answer of the thread check. Unreadable: None, and the clip stays as the second look cut
/// it.
/// A viewer's look at a finished clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Viewing {
    pub story: String,
    pub missing: Vec<String>,
    /// "good", "fix" or "drop".
    pub verdict: String,
    pub watch: f64,
    pub why: String,
    /// A title the clip delivers, when its own promises what isn't shown; empty: it holds.
    pub title: String,
}

impl Viewing {
    pub fn good(&self) -> bool {
        self.verdict == "good"
    }
}

/// The viewer's answer. Unreadable: None, and the clip stays as made.
pub fn parse_viewing(answer: &str) -> Option<Viewing> {
    let v = extract_json(answer)?;
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let missing: Vec<String> = v
        .get("missing")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let verdict = match text("verdict").to_lowercase().as_str() {
        "drop" => "drop",
        "fix" => "fix",
        _ if !missing.is_empty() => "fix",
        _ => "good",
    }
    .to_owned();
    Some(Viewing {
        story: text("story"),
        missing,
        verdict,
        watch: v.get("watch").and_then(Value::as_f64).unwrap_or(5.0),
        why: text("why"),
        title: text("title").chars().take(80).collect(),
    })
}

pub fn parse_thread(answer: &str) -> Option<Thread> {
    let v = extract_json(answer)?;
    let mut loose: Vec<String> = v
        .get("loose")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    // an action cut at a part's edge is loose even when the answer calls the clip ok
    let actions = under_way(&v);
    let cut_action = !actions.is_empty();
    loose.extend(
        actions
            .into_iter()
            .map(|a| format!("cut during an action, {a}")),
    );
    Some(Thread {
        ok: !cut_action
            && v.get("ok")
                .and_then(Value::as_bool)
                .unwrap_or(loose.is_empty()),
        segments: match v.get("segments") {
            Some(Value::Array(parts)) => parts.iter().filter_map(segment).collect(),
            _ => vec![],
        },
        drop: v.get("drop").and_then(Value::as_bool).unwrap_or(false),
        story: v
            .get("story")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned(),
        loose,
    })
}

/// Tags that say nothing about a clip: TikTok sorts videos with hashtags, these sort nothing.
const EMPTY_TAGS: &[&str] = &[
    "fyp",
    "foryou",
    "foryoupage",
    "fy",
    "pourtoi",
    "pt",
    "viral",
    "xyzbca",
    "trending",
    "tiktok",
    "explore",
    "explorepage",
];

/// The most hashtags a post keeps, the account's own aside.
const MOST_TAGS: usize = 5;

/// What a word of a text is as a hashtag, lowercase and without what surrounds it.
fn hashtag(w: &str) -> Option<String> {
    let w = w.trim_start_matches(['(', '"', '«']);
    let t = w
        .trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_')
        .trim_start_matches('#')
        .to_lowercase();
    (w.starts_with('#') && !t.is_empty()).then_some(t)
}

/// The hashtags an account's rules want on every post. Rules also name tags to choose from
/// ("one of (#police, #avion)") and tags never to use: those between brackets and those of a
/// sentence that forbids are left to the LLM, which reads the rules too.
fn own_tags(rules: &str) -> Vec<String> {
    let mut own: Vec<String> = Vec::new();
    let mut depth = 0u32;
    let mut sentence: Vec<String> = Vec::new();
    let mut forbids = false;
    let mut close = |sentence: &mut Vec<String>, forbids: &mut bool| {
        let found = std::mem::take(sentence);
        if !std::mem::take(forbids) {
            for t in found {
                if !own.contains(&t) && !EMPTY_TAGS.contains(&t.as_str()) {
                    own.push(t);
                }
            }
        }
    };
    for line in rules.lines() {
        for w in line.split_whitespace() {
            let opened = w.starts_with('(');
            depth += u32::from(opened);
            if depth == 0 {
                sentence.extend(hashtag(w));
            }
            let plain = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            forbids |= matches!(
                plain.as_str(),
                "jamais" | "never" | "évite" | "éviter" | "avoid" | "don't"
            );
            if w.contains(')') {
                depth = depth.saturating_sub(1);
            }
            if depth == 0 && w.ends_with(['.', ';', '!']) {
                close(&mut sentence, &mut forbids);
            }
        }
        depth = 0;
        close(&mut sentence, &mut forbids);
    }
    own
}

/// The description with its hashtags put in order: the empty ones and the doubles out, the
/// account's own (see [`own_tags`]) always in, where the LLM wrote them or else at the end, and
/// the rest cut to five tags in all. The words before the hashtags stay as written.
pub fn tidy_tags(caption: &str, rules: &str) -> String {
    let own = own_tags(rules);
    let words: Vec<&str> = caption.split_whitespace().collect();
    // the hashtags at the end are the post's tags; one inside a sentence stays in it
    let tail = words
        .iter()
        .rposition(|w| hashtag(w).is_none())
        .map_or(0, |i| i + 1);
    let text: Vec<&str> = words[..tail]
        .iter()
        .copied()
        .filter(|w| hashtag(w).is_none_or(|t| !EMPTY_TAGS.contains(&t.as_str())))
        .collect();
    let mut seen: Vec<String> = text.iter().filter_map(|w| hashtag(w)).collect();
    let must = own.iter().filter(|t| !seen.contains(t)).count();
    let mut room = MOST_TAGS.saturating_sub(must + seen.len());
    let mut tags: Vec<String> = Vec::new();
    for t in words[tail..].iter().filter_map(|w| hashtag(w)) {
        let mine = own.contains(&t);
        if EMPTY_TAGS.contains(&t.as_str()) || seen.contains(&t) || (!mine && room == 0) {
            continue;
        }
        room -= usize::from(!mine);
        seen.push(t.clone());
        tags.push(t);
    }
    tags.extend(own.into_iter().filter(|t| !seen.contains(t)));
    let mut out = text.join(" ");
    for t in tags {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push('#');
        out.push_str(&t);
    }
    out
}

/// Whether a title is told by the player ("Je vole leur hélico", "À moto, j'arrête de
/// réfléchir", "I steal it"): a page of clips isn't the player, and its viewers pass on.
pub fn first_person(title: &str) -> bool {
    title
        .to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .any(|w| {
            matches!(
                w,
                "je" | "moi" | "mon" | "ma" | "mes" | "me" | "i" | "i'm" | "i've" | "i'll" | "my"
            ) || w.starts_with("j'")
                || w.starts_with("m'")
        })
}

/// Parts written by a person: `12:03-12:30,13:10.5-13:20`.
pub fn parse_segments(text: &str) -> Result<Vec<Segment>> {
    let segs: Option<Vec<Segment>> = text
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| segment(&Value::String(p.trim().to_owned())))
        .collect();
    match segs {
        Some(s) if !s.is_empty() && s.iter().all(|s| s.end > s.start) => Ok(s),
        _ => Err(Error::Input(format!(
            "\"{text}\" isn't a list of parts: write them like 12:03-12:30,13:10.5-13:20"
        ))),
    }
}

/// Read the moments out of an LLM's answer: a JSON list, or `{"moments": [...]}`, possibly
/// inside a ```json fence or after some talk. Times may be seconds or "mm:ss.s"; a part may be
/// `{"start", "end"}` or `[start, end]`.
/// Moments by their number in the conductor's list, each with why.
pub type Picks = Vec<(u32, String)>;

/// The conductor's choice: the ids to make in order, and the ones left out, each with why.
/// None when the answer has no usable "keep".
pub fn parse_choice(answer: &str) -> Option<(Picks, Picks)> {
    let v = extract_json(answer)?;
    let list = |key: &str| -> Vec<(u32, String)> {
        v.get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| {
                        let id = x.get("id")?.as_u64()? as u32;
                        let why = x.get("why").and_then(Value::as_str).unwrap_or("").trim();
                        Some((id, why.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let keep = list("keep");
    (!keep.is_empty()).then(|| (keep, list("drop")))
}

pub fn parse(answer: &str) -> Result<Vec<Moment>> {
    let value =
        extract_json(answer).ok_or_else(|| Error::Input("the answer has no JSON in it".into()))?;
    let list = match &value {
        Value::Array(a) => a.clone(),
        Value::Object(o) => o
            .get("moments")
            .and_then(Value::as_array)
            .cloned()
            .ok_or_else(|| Error::Input("the JSON has no \"moments\" list".into()))?,
        _ => return Err(Error::Input("the JSON isn't a list of moments".into())),
    };
    Ok(list.iter().filter_map(moment).collect())
}

fn moment(v: &Value) -> Option<Moment> {
    let segments = match v.get("segments").or_else(|| v.get("parts")) {
        Some(Value::Array(parts)) => parts.iter().filter_map(segment).collect(),
        _ => vec![segment(v)?],
    };
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    Some(Moment {
        id: 0,
        segments,
        hook: text("hook"),
        caption: text("caption"),
        kind: text("kind"),
        why: text("why"),
        score: v.get("score").and_then(time).unwrap_or(0.0),
        effects: v
            .get("effects")
            .and_then(Value::as_array)
            .map(|list| effects(list))
            .unwrap_or_default(),
        tease: None,
        punch: None,
        keywords: vec![],
    })
}

fn effects(list: &[Value]) -> Vec<Effect> {
    list.iter()
        .filter_map(|e| {
            Some(Effect {
                kind: e.get("kind")?.as_str()?.to_owned(),
                at: time(e.get("at")?)?,
                until: e.get("until").and_then(time),
                size: e.get("size").and_then(Value::as_f64),
                text: None,
                speed: None,
                x: None,
            })
        })
        .collect()
}

fn segment(v: &Value) -> Option<Segment> {
    let (start, end) = match v {
        Value::Array(pair) if pair.len() == 2 => (time(&pair[0])?, time(&pair[1])?),
        Value::Object(o) => (time(o.get("start")?)?, time(o.get("end")?)?),
        Value::String(s) => {
            let (a, b) = s.split_once('-')?;
            (parse_clock(a)?, parse_clock(b)?)
        }
        _ => return None,
    };
    Some(Segment { start, end })
}

pub(crate) fn time(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => parse_clock(s),
        _ => None,
    }
}

/// The first JSON value in a text: inside a fence if there is one, else from the first
/// `[` or `{` to its matching end.
pub(crate) fn extract_json(text: &str) -> Option<Value> {
    if let Some(start) = text.find("```") {
        let after = &text[start + 3..];
        let body = after.split_once('\n').map_or(after, |(_, b)| b);
        if let Some(end) = body.find("```")
            && let Ok(v) = serde_json::from_str(body[..end].trim())
        {
            return Some(v);
        }
    }
    let start = text.find(['[', '{'])?;
    let mut stream = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>();
    stream.next()?.ok()
}

#[cfg(test)]
mod viewing {
    use super::*;

    #[test]
    fn a_viewer_who_missed_something_asks_for_a_fix() {
        let v = parse_viewing(r#"{"story": "il conduit", "missing": ["l'arrestation promise par le titre"], "verdict": "good", "watch": 4}"#).unwrap();
        assert_eq!(v.verdict, "fix", "something missing is never good");
        assert!(!v.good());
        let v = parse_viewing(r#"{"story": "x", "missing": [], "verdict": "good", "watch": 8}"#)
            .unwrap();
        assert!(v.good());
        assert_eq!(
            parse_viewing(r#"{"verdict": "DROP"}"#).unwrap().verdict,
            "drop"
        );
    }
}

#[cfg(test)]
mod continuity {
    use super::*;

    #[test]
    fn parts_a_few_seconds_apart_play_through() {
        let s = |start: f64, end: f64| Segment { start, end };
        assert_eq!(
            played_through(&[s(154.0, 168.0), s(178.0, 194.0), s(196.0, 222.0)]),
            vec![s(154.0, 168.0), s(178.0, 222.0)]
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_second_look_says_where_the_story_is_and_how_good() {
        let s = super::parse_story(
            r#"Here: {"keep": true, "segments": [["12:01.5", "12:20"], [740, 752.5]], "hook": "Il croyait la porte fermée…",
               "scores": {"hook": 8, "story": 9, "emotion": 7, "alone": 6}, "why": "setup, scare, scream"}"#,
        )
        .unwrap();
        assert!(s.keep);
        assert_eq!(s.segments.len(), 2);
        assert_eq!(s.segments[0].start, 721.5);
        assert_eq!(s.score(), Some(7.5));
        let dropped = super::parse_story(r#"{"keep": false, "why": "a menu"}"#).unwrap();
        assert!(!dropped.keep && dropped.segments.is_empty() && dropped.score().is_none());
        assert!(super::parse_story("no idea").is_none());
    }

    use super::*;

    #[test]
    fn the_camera_check_reads_one_answer_per_picture() {
        assert_eq!(
            super::parse_webcam_seen(r#"{"webcam": [true, false, true, true]}"#),
            Some(vec![true, false, true, true])
        );
        assert_eq!(super::parse_webcam_seen("no idea"), None);
        assert_eq!(super::parse_webcam_seen(r#"{"webcam": []}"#), None);
    }

    #[test]
    fn the_thread_check_says_what_is_loose_and_how_to_tie_it() {
        let t = super::parse_thread(
            r#"{"ok": false, "loose": ["\"ce que je viens de voir\": not in the clip", " "],
                "segments": [["12:01.0", "12:40.0"]], "drop": false, "story": "it starts too late"}"#,
        )
        .unwrap();
        assert!(!t.ok && !t.drop);
        assert_eq!(t.loose.len(), 1, "blank lines aren't threads");
        assert_eq!((t.segments[0].start, t.segments[0].end), (721.0, 760.0));
        let chase = super::parse_thread(
            r#"{"edges": [{"part": 1, "at": "start", "screen": "a Santa monster running at him", "under_way": true},
                          {"part": 1, "at": "end", "screen": "an empty corridor", "under_way": false}],
                "ok": true, "loose": [], "segments": [], "story": "fine"}"#,
        )
        .unwrap();
        assert!(
            !chase.ok,
            "an action cut at an edge is loose, whatever ok says"
        );
        assert_eq!(chase.loose.len(), 1);
        assert!(
            chase.loose[0].contains("part 1 start: a Santa monster"),
            "{:?}",
            chase.loose
        );
        let fine = super::parse_thread(r#"{"loose": [], "story": "it holds"}"#).unwrap();
        assert!(fine.ok, "nothing loose: ok even unsaid");
        assert!(super::parse_thread("no idea").is_none());
    }

    #[test]
    fn reads_a_fenced_answer_with_clock_times() {
        let answer = r#"Here you go:
```json
{"moments": [{"segments": [["31:23", "31:43.5"], {"start": "32:12.5", "end": 1944}],
  "hook": "6 étoiles", "caption": "L'armée débarque #gta6", "kind": "payoff", "score": 9}]}
```"#;
        let m = parse(answer).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(
            m[0].segments[0],
            Segment {
                start: 1883.0,
                end: 1903.5
            }
        );
        assert_eq!(m[0].segments[1].end, 1944.0);
        assert_eq!(m[0].score, 9.0);
    }

    #[test]
    fn reads_parts_written_by_a_person() {
        let s = parse_segments("12:03-12:30, 13:10.5-13:20").unwrap();
        assert_eq!(
            s[1],
            Segment {
                start: 790.5,
                end: 800.0
            }
        );
        assert!(parse_segments("12:30-12:03").is_err());
        assert!(parse_segments("soon").is_err());
    }

    #[test]
    fn reads_a_bare_list_after_some_talk() {
        let m = parse(r#"Sure. [{"start": 10, "end": "00:30", "hook": "x"}] done"#).unwrap();
        assert_eq!(
            m[0].segments,
            vec![Segment {
                start: 10.0,
                end: 30.0
            }]
        );
    }

    #[test]
    fn hashtags_are_put_in_order() {
        let rules = "Hashtags: #skeesox #twitchfr. Tutoie.";
        assert_eq!(
            tidy_tags(
                "Backrooms jumpscare : il pensait être seul 😱 #Backrooms #jumpscare #fyp #backrooms #horreur #gaming #viral #pourtoi",
                rules
            ),
            "Backrooms jumpscare : il pensait être seul 😱 #backrooms #jumpscare #horreur #skeesox #twitchfr"
        );
        // a tag inside a sentence stays there and counts; the account's own are never doubled
        assert_eq!(
            tidy_tags("On teste #gta6 ce soir #gta6 #twitchfr #crash", rules),
            "On teste #gta6 ce soir #twitchfr #crash #skeesox"
        );
        assert_eq!(tidy_tags("Juste du texte", ""), "Juste du texte");
        assert_eq!(tidy_tags("#a #b #c #d #e #f #g", ""), "#a #b #c #d #e");
    }

    #[test]
    fn tags_the_rules_offer_or_forbid_are_not_added() {
        let rules = "Moments à éviter : les menus.\n\
            Exactement 5 hashtags, dans cet ordre : #gta6 #gtavi #gta, puis UN seul tag de sujet \
            (#6etoiles, #braquage, #police, #avion…), puis #gta6fr. Plus de 12 hashtags fait \
            perdre des vues. Jamais #lasalle, #gta6funny, #gaming, #fyp, ni un tag sans rapport \
            avec la vidéo (#avion sans avion, #course sans course).";
        assert_eq!(
            tidy_tags("Il fuit… 😱 #gta6 #gtavi #gta #police #gta6fr", rules),
            "Il fuit… 😱 #gta6 #gtavi #gta #police #gta6fr"
        );
        assert_eq!(
            tidy_tags("Il fuit #police #course #fyp", rules),
            "Il fuit #police #gta6 #gtavi #gta #gta6fr"
        );
    }

    #[test]
    fn a_title_told_by_the_player_is_known() {
        for t in [
            "Je vole leur hélico",
            "À moto, j’arrête de réfléchir",
            "Ma moto meurt",
            "I steal it",
        ] {
            assert!(first_person(t), "{t}");
        }
        for t in [
            "Il veut voler la drogue gardée par un tigre…",
            "Porte fermée",
            "Que cache ce jeu ?",
        ] {
            assert!(!first_person(t), "{t}");
        }
    }

    #[test]
    fn a_teaser_is_two_parts_the_second_going_on_from_the_first() {
        let t = parse_teasers(
            r#"[{"part1": [["10:00.0", "10:25.0"]], "part2": [["10:21.0", "10:45.0"]],
                "hook1": "Il tente de semer 6 étoiles", "hook2": "Partie 2 : va-t-il s'en sortir ?",
                "caption": "La suite en partie 2 #gta6", "why": "chase", "score": 7},
               {"part1": [], "hook1": "rien"}]"#,
        );
        assert_eq!(t.len(), 1);
        let (one, two) = t[0].moments(3600.0, 18.0, 55.0).unwrap();
        assert_eq!(
            (one.segments[0].start, two.segments[0].start),
            (600.0, 621.0)
        );
        assert_eq!(two.hook, "Partie 2 : va-t-il s'en sortir ?");
        assert_eq!(one.kind, "teaser");
        let backwards = Teaser {
            part2: vec![Segment {
                start: 500.0,
                end: 530.0,
            }],
            ..t[0].clone()
        };
        assert!(backwards.moments(3600.0, 18.0, 55.0).is_err());
        // a part 2 starting after part 1's end opens on its last seconds
        let later = Teaser {
            part2: vec![Segment {
                start: 631.0,
                end: 655.0,
            }],
            ..t[0].clone()
        };
        let (_, two) = later.moments(3600.0, 18.0, 55.0).unwrap();
        assert_eq!(two.segments[0].start, 625.0 - RECAP);
        assert_eq!(
            parse_teaser_check(r#"{"keep": true, "cliff": "10:20.0", "why": "ok"}"#),
            Some((true, Some(620.0), "ok".into()))
        );
    }

    #[test]
    fn the_punch_line_is_kept_short_and_inside_the_clip() {
        let s =
            parse_story(r#"{"keep": true, "punch": {"at": "01:05.2", "text": "« Il m'a vu ! »"}}"#)
                .unwrap();
        let p = s.punch.clone().unwrap();
        assert_eq!((p.at, p.text.as_str()), (65.2, "« Il m'a vu ! »"));
        let parts = [Segment {
            start: 60.0,
            end: 80.0,
        }];
        assert_eq!(keep_punch(s.punch, &parts).unwrap().text, "Il m'a vu !");
        let outside = Punch {
            at: 90.0,
            text: "trop tard".into(),
        };
        assert!(keep_punch(Some(outside), &parts).is_none());
        let long = Punch {
            at: 61.0,
            text: "un deux trois quatre cinq six sept huit neuf".into(),
        };
        assert!(keep_punch(Some(long), &parts).is_none());
        let none = parse_story(r#"{"keep": true, "punch": null}"#).unwrap();
        assert!(none.punch.is_none());
    }

    #[test]
    fn the_second_look_opens_on_the_peak_only_when_asked() {
        let s =
            parse_story(r#"{"keep": true, "open_on_peak": true, "beats": {"payoff": "01:02.5"}}"#)
                .unwrap();
        assert_eq!(s.tease, Some(62.5));
        let s =
            parse_story(r#"{"keep": true, "open_on_peak": false, "beats": {"payoff": "01:02.5"}}"#)
                .unwrap();
        assert_eq!(s.tease, None);
    }

    #[test]
    fn validation_orders_merges_and_checks_length() {
        let m = Moment {
            id: 0,
            tease: None,
            punch: None,
            keywords: vec![],
            segments: vec![
                Segment {
                    start: 40.0,
                    end: 50.0,
                },
                Segment {
                    start: 10.0,
                    end: 20.0,
                },
                Segment {
                    start: 19.9,
                    end: 25.0,
                },
                Segment {
                    start: 60.0,
                    end: 60.2,
                },
            ],
            hook: " Hook ".into(),
            caption: String::new(),
            kind: String::new(),
            why: String::new(),
            score: 0.0,
            effects: Vec::new(),
        };
        let v = m.clone().validated(100.0, 15.0, 40.0).unwrap();
        assert_eq!(
            v.segments,
            vec![
                Segment {
                    start: 10.0,
                    end: 25.0
                },
                Segment {
                    start: 40.0,
                    end: 50.0
                }
            ]
        );
        assert_eq!(v.hook, "Hook");
        assert!(m.validated(100.0, 40.0, 60.0).is_err());
    }

    #[test]
    fn overlapping_moments_are_the_same_moment() {
        let a = Moment {
            id: 0,
            tease: None,
            punch: None,
            keywords: vec![],
            segments: vec![Segment {
                start: 0.0,
                end: 30.0,
            }],
            hook: "a".into(),
            caption: String::new(),
            kind: String::new(),
            why: String::new(),
            score: 0.0,
            effects: Vec::new(),
        };
        let mut b = a.clone();
        b.segments = vec![Segment {
            start: 10.0,
            end: 35.0,
        }];
        let mut c = a.clone();
        c.segments = vec![Segment {
            start: 28.0,
            end: 50.0,
        }];
        assert!(a.overlaps(&b));
        assert!(!a.overlaps(&c));
    }

    #[test]
    fn the_conductors_choice_is_read_in_its_order() {
        let (keep, drop) = parse_choice(
            "Voici :\n```json\n{\"keep\": [{\"id\": 4, \"why\": \"le plus fort\"}, {\"id\": 1}], \"drop\": [{\"id\": 2, \"why\": \"même scène\"}]}\n```",
        )
        .unwrap();
        assert_eq!(keep, [(4, "le plus fort".to_owned()), (1, String::new())]);
        assert_eq!(drop, [(2, "même scène".to_owned())]);
        assert!(parse_choice("{\"keep\": []}").is_none());
        assert!(parse_choice("rien").is_none());
    }
}
