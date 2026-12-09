//! Where the sound jumps: screams, bursts of laughter, a jump scare. A stream's best moments are
//! often heard before they are said, and a transcript barely shows them ("AAAH"). The video's
//! loudness, second by second, is kept beside it (`<name>.loud.json`) and its peaks written into
//! the transcript the LLM reads, as `[loud]` lines.

use std::fs;
use std::path::{Path, PathBuf};

use crate::words::clock;

pub fn path_for(video: &Path) -> PathBuf {
    video.with_extension("loud.json")
}

/// The loudness kept beside the video, if any: (second, dB).
pub fn load(video: &Path) -> Option<Vec<(f64, f64)>> {
    serde_json::from_str(&fs::read_to_string(path_for(video)).ok()?).ok()
}

pub fn save(video: &Path, levels: &[(f64, f64)]) {
    // a cache: without it the levels are measured again next time
    let _ = serde_json::to_string(levels).map(|t| fs::write(path_for(video), t));
}

/// ffmpeg's `ametadata=print` lines (`frame:… pts_time:12`, then
/// `lavfi.astats.Overall.RMS_level=-23.4`) as (second, dB). Silence (-inf) reads as -90.
pub fn parse(text: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at = None;
    for line in text.lines() {
        if let Some(t) = line.split("pts_time:").nth(1) {
            at = t
                .split_whitespace()
                .next()
                .and_then(|t| t.parse::<f64>().ok());
        } else if let (Some(t), Some(v)) = (at, line.split("RMS_level=").nth(1)) {
            let db = v.trim().parse::<f64>().unwrap_or(-90.0);
            out.push((t, if db.is_finite() { db.max(-90.0) } else { -90.0 }));
            at = None;
        }
    }
    out
}

/// A jump in the sound: when, how far over the stream's usual level, how long it stays up.
#[derive(Debug, Clone, PartialEq)]
pub struct Peak {
    pub t: f64,
    pub over: f64,
    pub seconds: u32,
}

/// How far over the usual level a second must be to count: a raised voice is about +6 dB, a
/// scream or a room laughing +10 and more.
const OVER: f64 = 9.0;
/// Peaks closer than this are one moment.
const GAP: f64 = 20.0;

/// The loudest jumps, at most one per `GAP` seconds, one every two minutes of video on average
/// and 60 at most: enough to point at the moments, not so many that they say nothing.
pub fn peaks(levels: &[(f64, f64)]) -> Vec<Peak> {
    let mut heard: Vec<f64> = levels.iter().map(|l| l.1).filter(|&v| v > -60.0).collect();
    if heard.len() < 30 {
        return Vec::new();
    }
    heard.sort_by(f64::total_cmp);
    let usual = heard[heard.len() / 2];
    let mut found: Vec<Peak> = Vec::new();
    for (i, &(t, v)) in levels.iter().enumerate() {
        if v < usual + OVER {
            continue;
        }
        let near = &levels[i.saturating_sub(4)..(i + 5).min(levels.len())];
        if near.iter().any(|&(_, w)| w > v) {
            continue;
        }
        let up = |r: &mut dyn Iterator<Item = &(f64, f64)>| {
            r.take_while(|l| l.1 >= usual + OVER - 3.0).count() as u32
        };
        let seconds = 1 + up(&mut levels[i + 1..].iter()) + up(&mut levels[..i].iter().rev());
        found.push(Peak {
            t,
            over: v - usual,
            seconds,
        });
    }
    found.sort_by(|a, b| b.over.total_cmp(&a.over));
    let most = ((levels.len() as f64 / 120.0).ceil() as usize).clamp(3, 60);
    let mut kept: Vec<Peak> = Vec::new();
    for p in found {
        if kept.len() >= most {
            break;
        }
        if kept.iter().all(|k| (k.t - p.t).abs() >= GAP) {
            kept.push(p);
        }
    }
    kept.sort_by(|a, b| a.t.total_cmp(&b.t));
    kept
}

pub fn lines(peaks: &[Peak]) -> Vec<(f64, String)> {
    peaks
        .iter()
        .map(|p| {
            (
                p.t,
                format!(
                    "{} [loud] +{:.0} dB over the stream's usual sound, {} s\n",
                    clock(p.t),
                    p.over,
                    p.seconds
                ),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_levels_are_read_and_silence_counts_as_quiet() {
        let out = "frame:0    pts:0       pts_time:0\nlavfi.astats.Overall.RMS_level=-28.5\n\
                   frame:1    pts:16000   pts_time:1\nlavfi.astats.Overall.RMS_level=-inf\n";
        assert_eq!(parse(out), vec![(0.0, -28.5), (1.0, -90.0)]);
    }

    #[test]
    fn a_scream_stands_out_from_the_talk_and_one_peak_is_one_moment() {
        // three minutes of talk around -30 dB, a scream at 100 s for 2 s, a shout at 102 s
        let mut l: Vec<(f64, f64)> = (0..180)
            .map(|i| (f64::from(i), -30.0 + f64::from(i % 3)))
            .collect();
        l[100].1 = -12.0;
        l[101].1 = -14.0;
        l[102].1 = -16.0;
        l[150].1 = -25.0;
        let p = peaks(&l);
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!((p[0].t, p[0].seconds), (100.0, 3));
        assert!(p[0].over > 15.0);
        assert_eq!(
            lines(&p)[0].1,
            "01:40.0 [loud] +17 dB over the stream's usual sound, 3 s\n"
        );
        assert!(peaks(&l[..10]).is_empty(), "too short to know the usual");
    }
}
