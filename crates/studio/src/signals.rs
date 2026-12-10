//! What the audience already picked, beside the video: the clips its viewers made on Twitch
//! (`<video>.clips.json`, `[{"t", "duration", "views", "title"}]`, as Clipdeck writes it) and
//! the parts most watched again on YouTube (`"heatmap"` in `<video>.meta.json`, as yt-dlp
//! gives it). Written into the transcript like the chat, so the LLM starts from them.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::words::clock;

/// A clip a viewer made of the stream.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ViewerClip {
    /// Where it starts in the video, seconds.
    pub t: f64,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub views: u64,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Heat {
    start_time: f64,
    end_time: f64,
    value: f64,
}

/// A part of a YouTube video watched again more than the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Replayed {
    pub start: f64,
    pub end: f64,
    /// Against the most watched part, 0 to 1.
    pub share: f64,
}

pub fn viewer_clips(video: &Path) -> Vec<ViewerClip> {
    let Ok(text) = fs::read_to_string(video.with_extension("clips.json")) else {
        return vec![];
    };
    let mut clips: Vec<ViewerClip> = serde_json::from_str(&text).unwrap_or_default();
    clips.retain(|c| c.t >= 0.0);
    clips.sort_by(|a, b| a.t.total_cmp(&b.t));
    clips
}

/// The few parts most watched again: well above the video's usual, at most `MOST_REPLAYED`.
pub fn replayed(video: &Path) -> Vec<Replayed> {
    #[derive(Deserialize)]
    struct Meta {
        #[serde(default)]
        heatmap: Option<Vec<Heat>>,
    }
    let Ok(text) = fs::read_to_string(video.with_extension("meta.json")) else {
        return vec![];
    };
    let heat = serde_json::from_str::<Meta>(&text)
        .ok()
        .and_then(|m| m.heatmap)
        .unwrap_or_default();
    peaks(&heat)
}

const MOST_REPLAYED: usize = 8;

fn peaks(heat: &[Heat]) -> Vec<Replayed> {
    let top = heat.iter().map(|h| h.value).fold(0.0, f64::max);
    if top <= 0.0 || heat.len() < 5 {
        return vec![];
    }
    let mut sorted: Vec<f64> = heat.iter().map(|h| h.value).collect();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2];
    // the very start is always replayed (people skip back): it says nothing about a moment
    let mut out: Vec<Replayed> = heat
        .iter()
        .enumerate()
        .filter(|(i, h)| {
            let before = if *i > 0 { heat[i - 1].value } else { 0.0 };
            let after = heat.get(i + 1).map_or(0.0, |n| n.value);
            h.start_time > 20.0
                && h.value >= before
                && h.value >= after
                && h.value >= usual * 1.3
                && h.value >= top * 0.5
        })
        .map(|(_, h)| Replayed {
            start: h.start_time,
            end: h.end_time,
            share: h.value / top,
        })
        .collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out.truncate(MOST_REPLAYED);
    out.sort_by(|a, b| a.start.total_cmp(&b.start));
    out
}

/// The lines put into the transcript.
pub fn lines(clips: &[ViewerClip], replayed: &[Replayed]) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = clips
        .iter()
        .map(|c| {
            (
                c.t,
                format!(
                    "{} [viewers] a viewer clipped from here ({:.0} s, {} views){}\n",
                    clock(c.t),
                    c.duration,
                    c.views,
                    if c.title.trim().is_empty() {
                        String::new()
                    } else {
                        format!(": \"{}\"", c.title.trim())
                    }
                ),
            )
        })
        .collect();
    out.extend(replayed.iter().map(|r| {
        (
            r.start,
            format!(
                "{} [replayed] watched again more than the rest until {} ({:.0} % of the most replayed part)\n",
                clock(r.start),
                clock(r.end),
                r.share * 100.0
            ),
        )
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heat(values: &[f64]) -> Vec<Heat> {
        values
            .iter()
            .enumerate()
            .map(|(i, v)| Heat {
                start_time: i as f64 * 30.0,
                end_time: (i + 1) as f64 * 30.0,
                value: *v,
            })
            .collect()
    }

    #[test]
    fn the_parts_watched_again_are_its_peaks_not_its_start() {
        let p = peaks(&heat(&[1.0, 0.3, 0.2, 0.9, 0.3, 0.2, 0.2, 0.6, 0.2, 0.25]));
        let starts: Vec<f64> = p.iter().map(|r| r.start).collect();
        assert_eq!(starts, [90.0, 210.0], "{p:?}");
        assert!((p[0].share - 0.9).abs() < 1e-9);
        assert!(
            peaks(&heat(&[0.5; 10])).is_empty(),
            "flat: nothing stands out"
        );
        assert!(peaks(&[]).is_empty());
    }

    #[test]
    fn viewer_clips_and_replays_are_lines_at_their_time() {
        let dir = std::env::temp_dir().join(format!("hive-signals-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let video = dir.join("v.mp4");
        fs::write(
            dir.join("v.clips.json"),
            r#"[{"t": 300, "duration": 28, "views": 1200, "title": "il hurle"}, {"t": 12.5, "views": 3}]"#,
        )
        .unwrap();
        let clips = viewer_clips(&video);
        assert_eq!(clips.iter().map(|c| c.t).collect::<Vec<_>>(), [12.5, 300.0]);
        let l = lines(&clips, &[]);
        assert_eq!(
            l[1].1,
            "05:00.0 [viewers] a viewer clipped from here (28 s, 1200 views): \"il hurle\"\n"
        );
        assert!(replayed(&video).is_empty(), "no meta, no heatmap");
        fs::remove_dir_all(&dir).unwrap();
    }
}
