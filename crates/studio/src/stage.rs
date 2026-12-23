//! How the story is played: dead stretches sped up, the instant everyone wants to see again
//! played back slowly, the picture held on a surprise, short comments on screen. The cut says
//! which seconds of the video are in the clip; this says how each of them goes by.

use serde_json::Value;

use crate::moment::{Effect, Segment};
use crate::words::Word;

/// How fast a dead stretch goes by.
const FAST: f64 = 4.0;
/// How slowly the instant is played again: under it, a 60 fps video stutters.
const SLOW: f64 = 0.4;
/// How long the picture holds on a surprise.
const HOLD: f64 = 0.7;
/// A stretch shorter than this isn't worth speeding up.
const FAST_MIN: f64 = 2.5;
/// The instant played again, at most.
const REPLAY_MOST: f64 = 2.2;
/// Letters of a comment, at most: read at a glance.
const NOTE_MOST: usize = 34;

/// A stretch of the video as the clip plays it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    /// Its last picture held this long.
    pub hold: f64,
    /// The replay of what was just seen: no words, its sound slowed down.
    pub again: bool,
}

impl Shot {
    pub fn len(&self) -> f64 {
        (self.end - self.start) / self.speed + self.hold
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }

    /// Played as it was filmed.
    pub fn plain(&self) -> bool {
        self.hold == 0.0 && !self.again && (self.speed - 1.0).abs() < 1e-6
    }
}

/// Something written on the picture for a while, in clip time.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub from: f64,
    pub to: f64,
    pub text: String,
}

/// What the render adds for the story, in clip time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stage {
    /// Comments, one at a time.
    pub notes: Vec<Shown>,
    /// "REPLAY", "x4": what is done to time, in a corner.
    pub tags: Vec<Shown>,
    /// Where the whole width of the picture shows, on a full-screen clip.
    pub wide: Vec<(f64, f64)>,
    /// Where the picture looks at one place whatever moves: (from, to, across the width).
    pub looks: Vec<(f64, f64, f64)>,
}

/// `t` moved to the end of the word it falls in, when that is close: time is never bent in the
/// middle of a word.
fn after_word(t: f64, words: &[Word]) -> f64 {
    words
        .iter()
        .find(|w| w.s < t && crate::words::spoken_end(w) > t)
        .map(crate::words::spoken_end)
        .filter(|e| e - t <= 0.6)
        .unwrap_or(t)
}

/// One part of the story as shots.
fn shots_of(part: &Segment, effects: &[Effect], words: &[Word]) -> Vec<Shot> {
    let (a, b) = (part.start, part.end);
    let fast: Vec<(f64, f64, f64)> = effects
        .iter()
        .filter(|e| e.kind == "fast")
        .filter_map(|e| {
            let from = after_word(e.at.max(a), words);
            let to = e.until?.min(b);
            (to - from >= FAST_MIN).then(|| (from, to, e.speed.unwrap_or(FAST).clamp(1.5, 8.0)))
        })
        .collect();
    let holds: Vec<f64> = effects
        .iter()
        .filter(|e| e.kind == "freeze" && e.at > a + 0.2 && e.at <= b)
        .map(|e| e.at)
        .collect();
    // (seen again, from, to)
    let again: Vec<(f64, f64, f64)> = effects
        .iter()
        .filter(|e| e.kind == "replay" && e.at >= a - 0.1)
        .filter_map(|e| {
            let to = e.until?.min(b);
            let from = e.at.max(to - REPLAY_MOST);
            (to - from >= 0.4 && to > a).then(|| (after_word(to, words).min(b), from, to))
        })
        .collect();
    let mut points = vec![a, b];
    points.extend(fast.iter().flat_map(|f| [f.0, f.1]));
    points.extend(&holds);
    points.extend(again.iter().map(|r| r.0));
    points.sort_by(f64::total_cmp);
    points.dedup_by(|x, y| (*x - *y).abs() < 0.04);
    let mut out = Vec::new();
    for w in points.windows(2) {
        let (from, to) = (w[0], w[1]);
        let mid = (from + to) / 2.0;
        let speed = fast
            .iter()
            .find(|f| mid > f.0 && mid < f.1)
            .map_or(1.0, |f| f.2);
        let hold = if holds.iter().any(|h| (h - to).abs() < 0.04) {
            HOLD
        } else {
            0.0
        };
        out.push(Shot {
            start: from,
            end: to,
            speed,
            hold,
            again: false,
        });
        for r in again.iter().filter(|r| (r.0 - to).abs() < 0.04) {
            out.push(Shot {
                start: r.1,
                end: r.2,
                speed: SLOW,
                hold: 0.0,
                again: true,
            });
        }
    }
    out
}

/// Every part of the clip as shots, in order.
pub fn shots(parts: &[Segment], effects: &[Effect], words: &[Word]) -> Vec<Vec<Shot>> {
    parts.iter().map(|p| shots_of(p, effects, words)).collect()
}

/// When the video's second `t` is seen in the clip, the first time.
pub fn clock(parts: &[Vec<Shot>], t: f64) -> Option<f64> {
    let mut at = 0.0;
    for s in parts.iter().flatten() {
        if !s.again && t < s.end + 0.02 {
            return Some(at + (t - s.start).max(0.0).min(s.end - s.start) / s.speed);
        }
        at += s.len();
    }
    None
}

/// The words as heard in the clip, at the clip's times: those of a stretch sped up or played
/// again can't be made out, and aren't written.
pub fn heard(parts: &[Vec<Shot>], words: &[Word]) -> Vec<Word> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for s in parts.iter().flatten() {
        if !s.again && (s.speed - 1.0).abs() < 1e-6 {
            for w in words
                .iter()
                .filter(|w| w.s >= s.start - 0.05 && w.s < s.end - 0.05)
            {
                let from = at + (w.s - s.start).max(0.0);
                out.push(Word {
                    s: from,
                    e: (at + w.e.min(s.end) - s.start).max(from + 0.05),
                    ..w.clone()
                });
            }
        }
        at += s.len();
    }
    out
}

/// What is written over the clip and where it goes wide.
pub fn stage(parts: &[Vec<Shot>], effects: &[Effect]) -> Stage {
    let length: f64 = parts.iter().flatten().map(Shot::len).sum();
    let mut notes: Vec<Shown> = effects
        .iter()
        .filter(|e| e.kind == "note")
        .filter_map(|e| {
            let text = e.text.as_deref()?.trim();
            let from = clock(parts, e.at)?;
            let words = text.split_whitespace().count() as f64;
            let to = (from + (0.9 + 0.32 * words).clamp(1.5, 3.2)).min(length);
            (!text.is_empty() && to - from > 0.6).then(|| Shown {
                from,
                to,
                text: text.to_owned(),
            })
        })
        .collect();
    notes.sort_by(|a, b| a.from.total_cmp(&b.from));
    for i in 1..notes.len() {
        let next = notes[i].from;
        notes[i - 1].to = notes[i - 1].to.min(next - 0.05);
    }
    notes.retain(|n| n.to - n.from > 0.6);
    let mut tags = Vec::new();
    let mut looks = Vec::new();
    let mut at = 0.0;
    for s in parts.iter().flatten() {
        let text = if s.again {
            Some("REPLAY".to_owned())
        } else if s.speed > 1.0 {
            Some(format!("x{:.0}", s.speed))
        } else {
            None
        };
        if s.again
            && let Some(x) = effects
                .iter()
                .find(|e| e.kind == "replay")
                .and_then(|e| e.x)
        {
            looks.push((at, at + s.len(), x));
        }
        if let Some(text) = text {
            tags.push(Shown {
                from: at,
                to: at + s.len(),
                text,
            });
        }
        at += s.len();
    }
    let wide = effects
        .iter()
        .filter(|e| e.kind == "wide")
        .filter_map(|e| {
            let from = clock(parts, e.at)?;
            let to = clock(parts, e.until?).unwrap_or(length);
            (to - from >= 0.8).then_some((from, to))
        })
        .collect();
    Stage {
        notes,
        tags,
        wide,
        looks,
    }
}

/// What the director asked for, once checked: inside the clip, a few of each (more is noise).
pub fn keep(effects: Vec<Effect>, segments: &[Segment]) -> Vec<Effect> {
    let inside = |t: f64| {
        segments
            .iter()
            .any(|s| t >= s.start - 0.1 && t <= s.end + 0.1)
    };
    let most = |kind: &str| match kind {
        "replay" | "freeze" => 1,
        "fast" | "wide" => 2,
        "note" => 3,
        _ => 0,
    };
    let mut out: Vec<Effect> = Vec::new();
    for e in effects {
        let kind = e.kind.trim().to_lowercase();
        let ranged = matches!(kind.as_str(), "fast" | "replay" | "wide");
        if !inside(e.at)
            || (ranged && e.until.is_none_or(|u| u <= e.at))
            || out.iter().filter(|x| x.kind == kind).count() >= most(&kind)
        {
            continue;
        }
        let text = e.text.as_deref().map(str::trim).unwrap_or_default();
        if kind == "note" && (text.is_empty() || text.chars().count() > NOTE_MOST) {
            continue;
        }
        out.push(Effect {
            kind,
            text: (!text.is_empty()).then(|| text.to_owned()),
            ..e
        });
    }
    out
}

/// The subject's places along the clip, with the picture looking where the stage says for the
/// time it says, cut to and from there rather than gliding.
pub fn looking(aim: Vec<(f64, f64)>, looks: &[(f64, f64, f64)]) -> Vec<(f64, f64)> {
    if looks.is_empty() {
        return aim;
    }
    let place = |t: f64| {
        let next = aim.iter().position(|p| p.0 >= t);
        match next {
            None => aim.last().map_or(0.5, |p| p.1),
            Some(0) => aim[0].1,
            Some(i) => {
                let ((a, xa), (b, xb)) = (aim[i - 1], aim[i]);
                xa + (xb - xa) * (t - a) / (b - a).max(0.01)
            }
        }
    };
    let mut out: Vec<(f64, f64)> = aim
        .iter()
        .copied()
        .filter(|p| !looks.iter().any(|l| p.0 > l.0 - 0.05 && p.0 < l.1 + 0.05))
        .collect();
    for &(from, to, x) in looks {
        out.push(((from - 0.03).max(0.0), place(from - 0.03)));
        out.push((from, x));
        out.push((to, x));
        out.push((to + 0.03, place(to + 0.03)));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The kinds this file plays.
pub fn is_staging(kind: &str) -> bool {
    matches!(kind, "fast" | "replay" | "freeze" | "note" | "wide")
}

/// What the director answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Direction {
    /// The title it would write; empty: as it was.
    pub title: String,
    /// The clip opening later than it was cut, when its start drags.
    pub start: Option<f64>,
    /// And ending earlier, when it drags on past its last good line.
    pub end: Option<f64>,
    pub effects: Vec<Effect>,
    pub why: String,
}

/// The director's JSON. Times as `mm:ss.s` or seconds.
pub fn parse(answer: &str) -> Option<Direction> {
    let (a, b) = (answer.find('{')?, answer.rfind('}')?);
    let v: Value = serde_json::from_str(answer.get(a..=b)?).ok()?;
    let time = crate::moment::time;
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let effects = v
        .get("effects")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(|e| {
                    Some(Effect {
                        kind: e.get("kind")?.as_str()?.to_owned(),
                        at: time(e.get("at")?)?,
                        until: e.get("until").and_then(time),
                        size: None,
                        text: e.get("text").and_then(Value::as_str).map(str::to_owned),
                        speed: e.get("speed").and_then(Value::as_f64),
                        x: None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Direction {
        title: text("title"),
        start: v.get("start").and_then(time),
        end: v.get("end").and_then(time),
        effects,
        why: text("why"),
    })
}

/// The instant to see again: from, to, and where it is across the picture.
pub type Pinned = (f64, f64, Option<f64>);

/// Where exactly the instant is: `Some(None)` when there is nothing to see again there.
pub fn parse_pin(answer: &str) -> Option<Option<Pinned>> {
    let (a, b) = (answer.find('{')?, answer.rfind('}')?);
    let v: Value = serde_json::from_str(answer.get(a..=b)?).ok()?;
    if v.get("seen").and_then(Value::as_bool) == Some(false) {
        return Some(None);
    }
    let time = crate::moment::time;
    let x = v
        .get("x")
        .and_then(Value::as_f64)
        .map(|x| x.clamp(0.0, 1.0));
    Some(Some((time(v.get("from")?)?, time(v.get("to")?)?, x)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(kind: &str, at: f64, until: Option<f64>, text: &str) -> Effect {
        Effect {
            kind: kind.into(),
            at,
            until,
            size: None,
            text: (!text.is_empty()).then(|| text.into()),
            speed: None,
            x: None,
        }
    }

    fn w(text: &str, s: f64, end: f64) -> Word {
        Word {
            w: text.into(),
            s,
            e: end,
            speaker: None,
        }
    }

    #[test]
    fn a_crash_is_sped_to_then_seen_again() {
        // a run of 40 s: 10 to 30 sped up, the crash at 35 seen again
        let part = [Segment {
            start: 0.0,
            end: 40.0,
        }];
        let effects = [
            e("fast", 10.0, Some(30.0), ""),
            e("replay", 34.5, Some(36.0), ""),
            e("note", 36.0, None, "aïe"),
            e("wide", 0.0, Some(5.0), ""),
        ];
        let words = [
            w("go", 1.0, 1.3),
            w("vite", 20.0, 20.4),
            w("pas", 38.0, 38.3),
        ];
        let s = shots(&part, &effects, &words);
        let kinds: Vec<(f64, bool)> = s[0].iter().map(|x| (x.speed, x.again)).collect();
        assert_eq!(
            kinds,
            [
                (1.0, false),
                (4.0, false),
                (1.0, false),
                (0.4, true),
                (1.0, false)
            ]
        );
        // 10 + 5 + 6 + 3.75 + 4
        let length: f64 = s[0].iter().map(Shot::len).sum();
        assert!((length - 28.75).abs() < 1e-6);
        assert!((clock(&s, 35.0).unwrap() - 20.0).abs() < 1e-6);
        assert!((clock(&s, 38.0).unwrap() - 26.75).abs() < 1e-6);
        let h = heard(&s, &words);
        assert_eq!(h.len(), 2, "what is said sped up isn't written");
        assert!((h[1].s - 26.75).abs() < 1e-6);
        let st = stage(&s, &effects);
        assert_eq!(st.wide, [(0.0, 5.0)]);
        assert_eq!(st.tags.len(), 2);
        assert_eq!(st.tags[1].text, "REPLAY");
        assert!((st.notes[0].from - 21.0).abs() < 1e-6);
    }

    #[test]
    fn a_replay_looks_at_the_instant_then_back_at_the_subject() {
        let aim = looking(vec![(0.0, 0.4), (4.0, 0.4), (8.0, 0.4)], &[(3.0, 5.0, 0.8)]);
        let at: Vec<f64> = aim.iter().map(|p| p.1).collect();
        assert_eq!(at, [0.4, 0.4, 0.8, 0.8, 0.4, 0.4]);
        assert!(aim.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn the_picture_holds_on_a_surprise() {
        let part = [Segment {
            start: 0.0,
            end: 10.0,
        }];
        let s = shots(&part, &[e("freeze", 4.0, None, "")], &[]);
        assert_eq!(s[0].len(), 2);
        assert!((s[0][0].len() - 4.7).abs() < 1e-6);
        assert!((clock(&s, 5.0).unwrap() - 5.7).abs() < 1e-6);
    }

    #[test]
    fn a_few_effects_inside_the_clip_are_kept() {
        let seg = [Segment {
            start: 10.0,
            end: 20.0,
        }];
        let kept = keep(
            vec![
                e("replay", 12.0, Some(13.0), ""),
                e("replay", 15.0, Some(16.0), ""),
                e("fast", 14.0, None, ""),
                e("note", 40.0, None, "dehors"),
                e(
                    "note",
                    11.0,
                    None,
                    "un commentaire bien trop long pour être lu d'un coup d'œil",
                ),
                e("note", 11.0, None, " Regarde la jauge "),
                e("explode", 11.0, None, ""),
            ],
            &seg,
        );
        let kinds: Vec<&str> = kept.iter().map(|x| x.kind.as_str()).collect();
        assert_eq!(kinds, ["replay", "note"]);
        assert_eq!(kept[1].text.as_deref(), Some("Regarde la jauge"));
    }

    #[test]
    fn the_directors_answer_is_read() {
        let d = parse(
            r#"ok {"title": "Il freine ?", "start": "09:19.3", "effects": [
            {"kind": "fast", "at": "09:27", "until": "09:39", "speed": 5},
            {"kind": "note", "at": 560, "text": "3 étoiles déjà"}], "why": "x"}"#,
        )
        .unwrap();
        assert_eq!(d.title, "Il freine ?");
        assert_eq!(d.start, Some(559.3));
        assert_eq!(d.effects.len(), 2);
        assert_eq!(d.effects[0].speed, Some(5.0));
    }
}
