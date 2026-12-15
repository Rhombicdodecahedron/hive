//! The edit on top of the cut, as clippers and OpusClip make it: the frame punching in and out
//! on the cuts so a shot never sits still, a push in on the peak, the streamer's face big on a
//! reaction, and a sound under each of these.
//!
//! The sounds come from a kit: a folder with a `sounds.json` giving, for each, its file, the
//! instant that meets the moment (`sync.at`) and how loud it sits under a voice. That is the
//! format of the SFX Kit (CC0, github.com/wyzowl/sfx-kit), which `hive clips` looks for in
//! `<data>/sounds` by default.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::template::Beat;

/// A sound of the kit.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub id: String,
    pub file: PathBuf,
    /// Seconds into the file of the instant that meets the moment (a whoosh's crack, a hit).
    pub sync: f64,
    /// Its gain under a voice, in dB.
    pub gain: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Kit {
    sounds: Vec<Sound>,
}

impl Kit {
    /// The kit in `dir`; None when it has no `sounds.json` or none of its files.
    pub fn load(dir: &Path) -> Option<Kit> {
        let v: Value =
            serde_json::from_str(&fs::read_to_string(dir.join("sounds.json")).ok()?).ok()?;
        let list = v
            .get("sounds")
            .and_then(Value::as_array)
            .or_else(|| v.as_array())?;
        let sounds: Vec<Sound> = list
            .iter()
            .filter_map(|s| {
                let file = dir.join(s.get("file")?.as_str()?);
                if !file.is_file() {
                    return None;
                }
                Some(Sound {
                    id: s.get("id")?.as_str()?.to_owned(),
                    file,
                    sync: s.pointer("/sync/at").and_then(Value::as_f64).unwrap_or(0.0),
                    gain: s
                        .get("under_voiceover_db")
                        .and_then(Value::as_f64)
                        .unwrap_or(-6.0),
                })
            })
            .collect();
        (!sounds.is_empty()).then_some(Kit { sounds })
    }

    pub fn of(sounds: Vec<Sound>) -> Kit {
        Kit { sounds }
    }

    /// One of `ids` the kit has, varied by `seed` so clips don't all sound the same.
    fn one_of(&self, ids: &[&str], seed: usize) -> Option<&Sound> {
        let have: Vec<&Sound> = ids
            .iter()
            .filter_map(|id| self.sounds.iter().find(|s| s.id == *id))
            .collect();
        (!have.is_empty()).then(|| have[seed % have.len()])
    }
}

/// What a sound marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// The hook appearing, at the start.
    Open,
    /// Two parts of the story meeting.
    Cut,
    /// The punch line popping in.
    Punch,
    /// The game's peak, pushed in on.
    Peak,
    /// The face coming in big.
    Face,
    /// A jump scare.
    Scare,
    /// Where the story lands.
    Payoff,
    /// The card to follow the channel.
    End,
}

impl Cue {
    fn sounds(self) -> &'static [&'static str] {
        match self {
            Cue::Open => &["swish-medium", "zip-in-medium"],
            Cue::Cut => &["whoosh-fast-soft", "whoosh-fast-medium", "swipe-fast-soft"],
            Cue::Punch => &["pop-large-in", "pop-large-bubble"],
            Cue::Peak => &["impact-heavy-firm", "boom-hit-medium", "impact-deep-firm"],
            Cue::Face => &["move-zoom-in", "zip-in-soft"],
            Cue::Scare => &["cinematic-slam-big", "cinematic-metal-big"],
            Cue::Payoff => &["bass-808-medium", "boom-drop-soft"],
            Cue::End => &["shimmer-short-bright", "notification-success-soft"],
        }
    }

    /// Which one stays when two fall together: the stronger moment.
    fn rank(self) -> u8 {
        match self {
            Cue::Scare => 0,
            Cue::Peak => 1,
            Cue::Payoff => 2,
            Cue::Punch => 3,
            Cue::Face => 4,
            Cue::Cut => 5,
            Cue::Open => 6,
            Cue::End => 7,
        }
    }
}

/// A sound in the clip: it starts at `start` (clip seconds), so its sync point meets the moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub file: PathBuf,
    pub start: f64,
    pub gain: f64,
}

/// Sounds closer than this are noise, not an edit: the stronger moment's stays.
const APART: f64 = 0.7;
/// One sound every this many seconds at most, on average: an edit, not a soundboard.
const EVERY: f64 = 2.5;
/// The kit's levels are set under a voice-over at -16 LUFS; a little lower over a game's
/// sound too.
const UNDER: f64 = -2.0;

/// The sounds for `cues` (clip seconds), within `until` (the clip and its end card).
pub fn place(kit: &Kit, cues: &[(f64, Cue)], until: f64, seed: usize) -> Vec<Placed> {
    let mut by_rank = cues.to_vec();
    by_rank.sort_by_key(|c| c.1.rank());
    let most = ((until / EVERY).ceil() as usize).max(2);
    let mut kept: Vec<(f64, Cue)> = Vec::new();
    for (t, c) in by_rank {
        if !(0.0..until).contains(&t) || kept.iter().any(|k| (k.0 - t).abs() < APART) {
            continue;
        }
        if kept.len() < most {
            kept.push((t, c));
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    kept.iter()
        .enumerate()
        .filter_map(|(i, &(t, c))| {
            let s = kit.one_of(c.sounds(), seed + i)?;
            Some(Placed {
                file: s.file.clone(),
                start: (t - s.sync).max(0.0),
                gain: s.gain + UNDER,
            })
        })
        .collect()
}

/// How much closer a punch in is.
pub const PUNCH_IN: f64 = 1.15;
/// A shot held longer than this without a change reads as static: it gets one in the middle.
const HOLD: f64 = 4.5;

/// Where the frame is pushed in, as (from, to) in clip seconds: every other stretch between
/// two cuts, a long stretch split so the frame changes every few seconds (at a `breaks`
/// between two words), wide first (the hook reads on the whole picture), and never over a
/// stretch `busy` with a beat of its own.
pub fn punch_ins(
    cuts: &[f64],
    length: f64,
    busy: &[(f64, f64)],
    breaks: &[f64],
) -> Vec<(f64, f64)> {
    // a change of framing falls between two words, never in one: the break nearest the even
    // split, within a second and a half
    let snap = |t: f64| {
        breaks
            .iter()
            .copied()
            .filter(|b| (b - t).abs() <= 1.5)
            .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
            .unwrap_or(t)
    };
    let mut points: Vec<f64> = vec![0.0];
    points.extend(
        cuts.iter()
            .copied()
            .filter(|&c| c > 0.5 && c < length - 0.5),
    );
    points.push(length);
    points.sort_by(f64::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    let mut stretches: Vec<(f64, f64)> = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let n = ((b - a) / HOLD).floor().max(1.0) as usize;
        let step = (b - a) / n as f64;
        let mut from = a;
        for k in 1..=n {
            let to = if k == n { b } else { snap(a + step * k as f64) };
            if to > from + 0.5 {
                stretches.push((from, to));
                from = to;
            }
        }
    }
    stretches
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s)
        .filter(|&(a, b)| b - a >= 0.8)
        .filter(|&(a, b)| !busy.iter().any(|&(x, y)| x < b && y > a))
        .collect()
}

/// A reaction seen on the webcam: how much the face moves from one frame to the next, as
/// (clip second, mean difference). The moments it jumps well over its usual, at least 5 s
/// apart, two at most: where the face goes big when the LLM named none near.
pub fn reactions(motion: &[(f64, f64)], beats: &[Beat]) -> Vec<Beat> {
    if motion.len() < 10 {
        return Vec::new();
    }
    let mut sorted: Vec<f64> = motion.iter().map(|m| m.1).collect();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2].max(0.5);
    let mut peaks: Vec<(f64, f64)> = motion
        .iter()
        .copied()
        .filter(|&(_, v)| v >= usual * 3.0 && v >= 4.0)
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    let faces: Vec<f64> = beats
        .iter()
        .filter(|b| b.kind == "face" || b.kind == "cam")
        .map(|b| b.from)
        .collect();
    let mut out: Vec<Beat> = Vec::new();
    for (t, _) in peaks {
        if out.len() + faces.len() >= 2 {
            break;
        }
        let near = |x: &f64| (x - t).abs() < 5.0;
        if faces.iter().any(near) || out.iter().any(|b| near(&b.from)) {
            continue;
        }
        out.push(Beat {
            kind: "face".into(),
            from: (t - 0.2).max(0.0),
            to: t + 2.0,
            size: 0.6,
        });
    }
    out
}

/// The edit of one clip, beyond its beats.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Montage {
    /// (from, to) in clip seconds where the frame is a cut closer.
    pub punch_ins: Vec<(f64, f64)>,
    pub sounds: Vec<Placed>,
    /// The game too dark to see on a phone: brightened.
    pub lift: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beat(kind: &str, from: f64, to: f64) -> Beat {
        Beat {
            kind: kind.into(),
            from,
            to,
            size: 0.6,
        }
    }

    #[test]
    fn the_frame_changes_every_few_seconds_wide_first() {
        let p = punch_ins(&[6.0], 16.0, &[], &[]);
        // 0-6 is one stretch (wide), 6-16 is split in two: 6-11 closer
        assert_eq!(p, vec![(6.0, 11.0)]);
        let p = punch_ins(&[6.0], 16.0, &[], &[3.0, 10.2, 14.0]);
        assert_eq!(p, vec![(6.0, 10.2)], "between two words");
        let p = punch_ins(&[3.0, 6.0, 9.0], 12.0, &[], &[]);
        assert_eq!(p, vec![(3.0, 6.0), (9.0, 12.0)]);
        let p = punch_ins(&[3.0, 6.0, 9.0], 12.0, &[(4.0, 5.0)], &[]);
        assert_eq!(p, vec![(9.0, 12.0)], "a beat moves the frame there already");
    }

    #[test]
    fn sounds_meet_their_moment_and_never_pile_up() {
        let kit = Kit::of(vec![
            Sound {
                id: "whoosh-fast-soft".into(),
                file: "w.wav".into(),
                sync: 0.1,
                gain: -2.0,
            },
            Sound {
                id: "impact-heavy-firm".into(),
                file: "i.wav".into(),
                sync: 0.01,
                gain: -4.0,
            },
        ]);
        let cues = [
            (5.0, Cue::Cut),
            (5.3, Cue::Peak),
            (9.0, Cue::Cut),
            (12.0, Cue::Punch),
        ];
        let s = place(&kit, &cues, 20.0, 0);
        assert_eq!(
            s.len(),
            2,
            "the peak wins over the cut next to it; no pop in the kit"
        );
        assert_eq!(s[0].file, PathBuf::from("i.wav"));
        assert!((s[0].start - 5.29).abs() < 1e-9 && (s[0].gain + 6.0).abs() < 1e-9);
        assert!((s[1].start - 8.9).abs() < 1e-9);
    }

    #[test]
    fn a_face_goes_big_where_it_moves_unless_the_llm_put_one_near() {
        let mut motion: Vec<(f64, f64)> = (0..60).map(|i| (f64::from(i) * 0.25, 1.0)).collect();
        motion[20].1 = 9.0; // 5 s
        motion[48].1 = 12.0; // 12 s
        let r = reactions(&motion, &[]);
        assert_eq!(r.len(), 2);
        assert!((r[0].from - 11.8).abs() < 1e-9, "{r:?}");
        let r = reactions(&motion, &[beat("face", 11.0, 13.0)]);
        assert_eq!(r.len(), 1);
        assert!((r[0].from - 4.8).abs() < 1e-9);
    }
}
