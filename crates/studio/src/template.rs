//! A clip's look drawn by hand (Clipdeck's zoning): where each picture goes on the 9:16 frame.
//! Video zones take a box of the source (a webcam, a guest's camera, the game) and fill their
//! place; pictures (a logo) sit on top; the hook and the captions go where they are put; the
//! chat's messages of the moment show in their zone and go; a banner slides in at the start and
//! a card ends the clip; a short sound opens it. Everything is optional but the frame.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Segment;
use crate::render::{Layout, escape_path};

/// x, y, w, h as fractions (0 to 1): of the frame for a place, of the video for a source.
pub type Rect = [f64; 4];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    /// "blur" (the video itself, blurred and darkened, the default) or a colour "#101418".
    pub background: String,
    /// Drawn in order: the last on top.
    pub zones: Vec<Zone>,
    pub hook: Option<HookStyle>,
    pub captions: Option<CaptionStyle>,
    pub chat: Option<ChatZone>,
    pub intro: Option<Intro>,
    pub outro: Option<Outro>,
    pub sound: Option<Sound>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    /// "cam", "guest", "game", "logo"…: for people, and for `auto`.
    pub name: String,
    /// Where on the frame.
    pub at: Rect,
    /// A box of the video shown there. None with no picture: the whole video.
    #[serde(default)]
    pub source: Option<Rect>,
    /// The camera found by the LLM goes there (`find_cams`: the first for "cam", the second
    /// for "guest"); none found, the zone isn't drawn.
    #[serde(default)]
    pub auto: bool,
    /// A picture (PNG, with its transparency) instead of video.
    #[serde(default)]
    pub picture: Option<PathBuf>,
    /// Rounded look: a thin border around the place, as a hex colour.
    #[serde(default)]
    pub border: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookStyle {
    /// The top of the hook, as a fraction of the frame's height.
    pub y: f64,
    pub size: u32,
    pub color: String,
    pub box_color: String,
    pub show: bool,
}

impl Default for HookStyle {
    fn default() -> Self {
        Self {
            y: 0.08,
            size: 62,
            color: "#000000".into(),
            box_color: "#FFFFFF".into(),
            show: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionStyle {
    /// The bottom of the captions, as a fraction of the frame's height.
    pub y: f64,
    pub size: u32,
    /// The word being said.
    pub highlight: String,
    pub uppercase: bool,
    pub show: bool,
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            y: 0.82,
            size: 76,
            highlight: "#FFD60A".into(),
            uppercase: true,
            show: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatZone {
    pub at: Rect,
    /// Lines at once, newest at the bottom.
    #[serde(default = "four")]
    pub lines: usize,
    #[serde(default = "chat_size")]
    pub size: u32,
}

fn four() -> usize {
    4
}
fn chat_size() -> u32 {
    40
}

/// A picture sliding in from the left at the start, staying, sliding out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Intro {
    pub picture: PathBuf,
    pub at: Rect,
    #[serde(default = "intro_seconds")]
    pub seconds: f64,
}

fn intro_seconds() -> f64 {
    2.6
}

/// A full-frame card after the clip, its last picture held under it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outro {
    pub picture: PathBuf,
    #[serde(default = "outro_seconds")]
    pub seconds: f64,
}

fn outro_seconds() -> f64 {
    2.0
}

/// A short sound at the very start: a preset or a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    /// "pop", "whoosh", "ding", or a path to a sound file.
    pub play: String,
    #[serde(default = "volume")]
    pub volume: f64,
}

fn volume() -> f64 {
    0.6
}

/// A chat message shown in the clip, at its time in the clip.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownMessage {
    pub t: f64,
    pub text: String,
}

const ZONES_MOST: usize = 8;

fn check_rect(r: Rect, what: &str) -> Result<(), String> {
    let [x, y, w, h] = r;
    let ok = (0.0..=1.0).contains(&x)
        && (0.0..=1.0).contains(&y)
        && w >= 0.02
        && h >= 0.02
        && x + w <= 1.001
        && y + h <= 1.001;
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{what}: a place is x,y,w,h as fractions inside the frame"
        ))
    }
}

/// "#RRGGBB" for ffmpeg ("0xRRGGBB"), or None.
fn hex(c: &str) -> Option<String> {
    let c = c.trim().trim_start_matches('#');
    (c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit())).then(|| format!("0x{c}"))
}

/// "#RRGGBB" as an ASS colour (&HBBGGRR&).
pub fn ass_colour(c: &str) -> Option<String> {
    let c = c.trim().trim_start_matches('#');
    if c.len() != 6 || !c.chars().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("&H{}{}{}&", &c[4..6], &c[2..4], &c[0..2]).to_uppercase())
}

impl Template {
    pub fn checked(self) -> Result<Self, String> {
        if self.zones.len() > ZONES_MOST {
            return Err(format!("{ZONES_MOST} zones at most"));
        }
        if !self.background.is_empty()
            && self.background != "blur"
            && hex(&self.background).is_none()
        {
            return Err("background is \"blur\" or a colour like #101418".into());
        }
        for z in &self.zones {
            check_rect(z.at, &z.name)?;
            if let Some(s) = z.source {
                check_rect(s, &format!("{} (its source)", z.name))?;
            }
            if let Some(p) = &z.picture
                && !p.is_file()
            {
                return Err(format!("{}: no picture at {}", z.name, p.display()));
            }
        }
        if let Some(c) = &self.chat {
            check_rect(c.at, "chat")?;
        }
        for p in self
            .intro
            .iter()
            .map(|i| &i.picture)
            .chain(self.outro.iter().map(|o| &o.picture))
        {
            if !p.is_file() {
                return Err(format!("no picture at {}", p.display()));
            }
        }
        if let Some(i) = &self.intro {
            check_rect(i.at, "intro")?;
        }
        Ok(self)
    }

    /// The zones waiting for a camera found by the LLM get it, in order: the first for "cam",
    /// the second for "guest" (or the next auto zone). Without one, the zone goes.
    pub fn place_cams(&mut self, cams: &[[f64; 4]]) {
        let mut found = cams.iter();
        self.zones.retain_mut(|z| {
            if !z.auto {
                return true;
            }
            match found.next() {
                Some(c) => {
                    z.source = Some(*c);
                    true
                }
                None => false,
            }
        });
    }

    pub fn wants_cams(&self) -> bool {
        self.zones.iter().any(|z| z.auto)
    }

    pub fn outro_seconds(&self) -> f64 {
        self.outro
            .as_ref()
            .map_or(0.0, |o| o.seconds.clamp(0.5, 6.0))
    }

    /// Where the captions' bottom sits, for the ASS file's MarginV.
    pub fn caption_margin(&self, layout: &Layout) -> u32 {
        let y = self.captions.as_ref().map_or(0.82, |c| c.y).clamp(0.1, 1.0);
        (f64::from(layout.height) * (1.0 - y)) as u32
    }
}

fn px(f: f64, of: u32) -> u32 {
    ((f * f64::from(of)) as u32) / 2 * 2
}

/// The sound's ffmpeg source for a preset, or its file.
fn sound_source(s: &Sound) -> String {
    let v = s.volume.clamp(0.0, 2.0);
    match s.play.as_str() {
        "pop" => format!("sine=f=880:d=0.14,afade=t=out:st=0.04:d=0.1,volume={v}"),
        "ding" => format!("sine=f=1320:d=0.5,afade=t=out:st=0.05:d=0.45,volume={v}"),
        "whoosh" => format!(
            "anoisesrc=d=0.45:c=pink:a=0.5,highpass=f=600,lowpass=f=5000,afade=t=in:d=0.2,afade=t=out:st=0.2:d=0.25,volume={v}"
        ),
        path => format!("amovie='{}',volume={v}", escape_path(Path::new(path))),
    }
}

/// The graph after the parts are joined into [vc][ac]: the template drawn, then [v] and [aout].
#[allow(clippy::too_many_arguments)]
pub fn graph(
    g: &mut String,
    t: &Template,
    layout: &Layout,
    length: f64,
    hook_files: &[impl AsRef<Path>],
    subtitles: Option<&Path>,
    font: &Path,
    chat_files: &[(f64, PathBuf)],
) {
    let (w, h) = (layout.width, layout.height);
    let videos: Vec<&Zone> = t.zones.iter().filter(|z| z.picture.is_none()).collect();
    let blur = t.background.is_empty() || t.background == "blur";
    let splits = videos.len() + usize::from(blur);
    g.push_str(&format!("[vc]split={}", splits.max(1)));
    for i in 0..videos.len() {
        g.push_str(&format!("[z{i}src]"));
    }
    if blur {
        g.push_str("[bgsrc]");
    }
    if splits == 0 {
        g.push_str("[unused]");
    }
    g.push(';');
    if blur {
        g.push_str(&format!(
            "[bgsrc]scale={q}:{qh}:force_original_aspect_ratio=increase,crop={q}:{qh},boxblur=8:2,eq=brightness=-0.12,scale={w}:{h}[base];",
            q = w / 4,
            qh = h / 4,
        ));
    } else {
        let c = hex(&t.background).unwrap_or_else(|| "0x000000".into());
        g.push_str(&format!("color=c={c}:s={w}x{h}:r=30:d={length:.3}[base];"));
        if splits == 0 {
            g.push_str("[unused]nullsink;");
        }
    }
    for (i, z) in videos.iter().enumerate() {
        let [x, y, zw, zh] = z.at;
        let (pw, ph) = (px(zw, w).max(2), px(zh, h).max(2));
        let crop = match z.source {
            Some([sx, sy, sw, sh]) => {
                format!("crop=iw*{sw:.4}:ih*{sh:.4}:iw*{sx:.4}:ih*{sy:.4},")
            }
            None => String::new(),
        };
        let border = z
            .border
            .as_deref()
            .and_then(hex)
            .map(|c| format!(",drawbox=x=0:y=0:w=iw:h=ih:color={c}:t=6"))
            .unwrap_or_default();
        g.push_str(&format!(
            "[z{i}src]{crop}scale={pw}:{ph}:force_original_aspect_ratio=increase,crop={pw}:{ph}{border}[z{i}];"
        ));
        let prev = if i == 0 {
            "base".to_owned()
        } else {
            format!("l{}", i - 1)
        };
        g.push_str(&format!(
            "[{prev}][z{i}]overlay={}:{}[l{i}];",
            px(x, w),
            px(y, h)
        ));
    }
    let mut last = if videos.is_empty() {
        "base".to_owned()
    } else {
        format!("l{}", videos.len() - 1)
    };
    for (k, z) in t
        .zones
        .iter()
        .filter_map(|z| z.picture.as_ref().map(|p| (z, p)))
        .enumerate()
    {
        let [x, y, zw, zh] = z.0.at;
        g.push_str(&format!(
            "movie='{}',format=rgba,scale={}:{}:force_original_aspect_ratio=decrease[p{k}];[{last}][p{k}]overlay={}:{}:eof_action=repeat[pl{k}];",
            escape_path(z.1),
            px(zw, w).max(2),
            px(zh, h).max(2),
            px(x, w),
            px(y, h),
        ));
        last = format!("pl{k}");
    }
    if let Some(i) = &t.intro {
        let [x, y, iw, ih] = i.at;
        let (x, y) = (px(x, w), px(y, h));
        let s = i.seconds.clamp(0.8, 8.0);
        // in from the left for 0.35 s, out to the left in the last 0.35 s
        g.push_str(&format!(
            "movie='{}',format=rgba,scale={}:{}:force_original_aspect_ratio=decrease[intro];\
             [{last}][intro]overlay=x='if(lt(t,0.35),-overlay_w+({x}+overlay_w)*t/0.35,if(gt(t,{out:.2}),{x}-({x}+overlay_w)*(t-{out:.2})/0.35,{x}))':y={y}:eof_action=repeat:enable='lt(t,{s:.2})'[li];",
            escape_path(&i.picture),
            px(iw, w).max(2),
            px(ih, h).max(2),
            out = s - 0.35,
        ));
        last = "li".to_owned();
    }
    g.push_str(&format!("[{last}]null"));

    let fonts_dir = escape_path(font.parent().unwrap_or(Path::new(".")));
    let font_e = escape_path(font);
    let hs = t.hook.clone().unwrap_or_default();
    if hs.show {
        let top = px(hs.y.clamp(0.0, 0.95), h);
        let line = hs.size * 155 / 100;
        for (i, f) in hook_files.iter().enumerate() {
            g.push_str(&format!(
                ",drawtext=fontfile='{font_e}':textfile='{}':fontsize={}:fontcolor={}:box=1:boxcolor={}:boxborderw=18:x=(w-text_w)/2:y={}",
                escape_path(f.as_ref()),
                hs.size,
                hex(&hs.color).unwrap_or_else(|| "black".into()),
                hex(&hs.box_color).unwrap_or_else(|| "white".into()),
                top + i as u32 * line
            ));
        }
    }
    if let (Some(ass), true) = (subtitles, t.captions.as_ref().is_none_or(|c| c.show)) {
        g.push_str(&format!(
            ",subtitles='{}':fontsdir='{fonts_dir}'",
            escape_path(ass)
        ));
    }
    if let Some(c) = &t.chat {
        let [x, y, _, ch] = c.at;
        let lines = c.lines.clamp(1, 8) as u32;
        let step = px(ch, h) / lines;
        let times: Vec<f64> = chat_files.iter().map(|(at, _)| *at).collect();
        for (k, (_, file)) in chat_files.iter().enumerate() {
            for (from, to, above) in chat_rows(&times, k, lines as usize) {
                g.push_str(&format!(
                    ",drawtext=fontfile='{font_e}':textfile='{}':fontsize={}:fontcolor=white:box=1:boxcolor=black@0.55:boxborderw=12:x={}:y={}:enable='between(t,{from:.2},{to:.2})'",
                    escape_path(file),
                    c.size,
                    px(x, w) + 12,
                    px(y, h) + (lines - 1 - above as u32) * step,
                ));
            }
        }
    }
    let end = t.outro_seconds();
    if let Some(o) = &t.outro {
        g.push_str(&format!(
            ",tpad=stop_mode=clone:stop_duration={end:.2}[pre];movie='{}',format=rgba,scale={w}:{h}:force_original_aspect_ratio=decrease[outro];\
             [pre][outro]overlay=(W-w)/2:(H-h)/2:eof_action=repeat:enable='gte(t,{length:.2})'",
            escape_path(&o.picture)
        ));
    }
    g.push_str(",fps=30,format=yuv420p[v];");
    let pad = if end > 0.0 {
        format!("apad=pad_dur={end:.2},")
    } else {
        String::new()
    };
    match &t.sound {
        Some(s) => g.push_str(&format!(
            "{src}[fx];[ac]{pad}aresample=48000[main];[main][fx]amix=inputs=2:duration=first:normalize=0,loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,asetpts=N/SR/TB[aout]",
            src = sound_source(s)
        )),
        None => g.push_str(&format!(
            "[ac]{pad}loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,asetpts=N/SR/TB[aout]"
        )),
    }
}

/// The chat's messages worth showing in a clip: inside its parts, short, no link or mention,
/// at least 1.5 s apart, at most 10; times in the clip.
/// How long a chat message stays on screen.
const CHAT_SECONDS: f64 = 4.0;

/// Like a real chat: message `k` comes in on the bottom row, each newer one pushes it up a row,
/// and it leaves after `CHAT_SECONDS` or once pushed past the top. (from, to, rows above the
/// bottom) for each stretch of time it stays on one row.
fn chat_rows(times: &[f64], k: usize, lines: usize) -> Vec<(f64, f64, usize)> {
    let start = times[k];
    let end = start + CHAT_SECONDS;
    let mut out = Vec::new();
    let mut from = start;
    let newer = times[k + 1..].iter().copied().filter(|&t| t < end);
    for (above, t) in newer.enumerate() {
        if t > from {
            out.push((from, t, above));
        }
        from = t;
        if above + 1 >= lines {
            return out;
        }
    }
    let above = times[k + 1..].iter().filter(|&&t| t < end).count();
    if above < lines && end > from {
        out.push((from, end, above));
    }
    out
}

pub fn shown_messages(chat: &[crate::chat::Message], segments: &[Segment]) -> Vec<ShownMessage> {
    let mut out: Vec<ShownMessage> = Vec::new();
    let mut offset = 0.0;
    for seg in segments {
        for m in chat.iter().filter(|m| m.t >= seg.start && m.t < seg.end) {
            let text = m.text.trim();
            let low = text.to_lowercase();
            if text.is_empty()
                || text.chars().count() > 42
                || low.contains("http")
                || low.contains("www.")
                || text.contains('@')
            {
                continue;
            }
            let t = m.t - seg.start + offset;
            if out.last().is_some_and(|l| t - l.t < 1.5) {
                continue;
            }
            out.push(ShownMessage {
                t,
                text: format!("{} : {text}", m.user),
            });
            if out.len() == 10 {
                return out;
            }
        }
        offset += seg.len();
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_newer_message_pushes_the_older_ones_up() {
        let t = [1.0, 2.0, 2.5, 9.0];
        assert_eq!(
            chat_rows(&t, 0, 3),
            vec![(1.0, 2.0, 0), (2.0, 2.5, 1), (2.5, 5.0, 2)]
        );
        assert_eq!(chat_rows(&t, 1, 3), vec![(2.0, 2.5, 0), (2.5, 6.0, 1)]);
        // two rows: the first is pushed out by the third
        assert_eq!(chat_rows(&t, 0, 2), vec![(1.0, 2.0, 0), (2.0, 2.5, 1)]);
        assert_eq!(chat_rows(&t, 3, 2), vec![(9.0, 13.0, 0)]);
    }

    use super::*;

    fn zone(name: &str, at: Rect) -> Zone {
        Zone {
            name: name.into(),
            at,
            source: None,
            auto: false,
            picture: None,
            border: None,
        }
    }

    #[test]
    fn places_and_colours_are_checked() {
        let ok = Template {
            zones: vec![zone("game", [0.0, 0.3, 1.0, 0.7])],
            ..Template::default()
        };
        assert!(ok.clone().checked().is_ok());
        let out = Template {
            zones: vec![zone("cam", [0.6, 0.0, 0.6, 0.3])],
            ..Template::default()
        };
        assert!(out.checked().is_err());
        let colour = Template {
            background: "purple".into(),
            ..ok
        };
        assert!(colour.checked().is_err());
        assert_eq!(ass_colour("#FFD60A").as_deref(), Some("&H0AD6FF&"));
    }

    #[test]
    fn cameras_found_fill_the_auto_zones_in_order_and_missing_ones_go() {
        let mut t = Template {
            zones: vec![
                Zone {
                    auto: true,
                    ..zone("cam", [0.0, 0.0, 0.5, 0.3])
                },
                Zone {
                    auto: true,
                    ..zone("guest", [0.5, 0.0, 0.5, 0.3])
                },
                zone("game", [0.0, 0.3, 1.0, 0.7]),
            ],
            ..Template::default()
        };
        t.place_cams(&[[0.7, 0.7, 0.25, 0.25]]);
        let names: Vec<&str> = t.zones.iter().map(|z| z.name.as_str()).collect();
        assert_eq!(names, ["cam", "game"]);
        assert_eq!(t.zones[0].source, Some([0.7, 0.7, 0.25, 0.25]));
    }

    #[test]
    fn the_graph_draws_each_zone_where_it_goes() {
        let t = Template {
            background: "#101418".into(),
            zones: vec![
                zone("game", [0.0, 0.3, 1.0, 0.7]),
                Zone {
                    source: Some([0.75, 0.0, 0.25, 0.3]),
                    border: Some("#9146FF".into()),
                    ..zone("cam", [0.0, 0.0, 1.0, 0.3])
                },
            ],
            sound: Some(Sound {
                play: "pop".into(),
                volume: 0.5,
            }),
            ..Template::default()
        };
        let mut g = String::from("[v0][a0]concat=n=1:v=1:a=1[vc][ac];");
        graph(
            &mut g,
            &t,
            &Layout::default(),
            12.0,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/f.ttf"),
            &[],
        );
        assert!(g.contains("color=c=0x101418:s=1080x1920"), "{g}");
        assert!(
            g.contains("[z0src]scale=1080:1344"),
            "the game fills its place: {g}"
        );
        assert!(
            g.contains("crop=iw*0.2500:ih*0.3000:iw*0.7500:ih*0.0000,scale=1080:576"),
            "{g}"
        );
        assert!(g.contains("[l0][z1]overlay=0:0[l1]"), "{g}");
        assert!(g.contains("drawbox=x=0:y=0:w=iw:h=ih:color=0x9146FF"));
        assert!(g.contains("sine=f=880") && g.contains("amix=inputs=2"));
        assert!(g.ends_with("[aout]"));
    }

    #[test]
    fn only_short_clean_messages_of_the_moment_show() {
        use crate::chat::Message;
        let m = |t: f64, text: &str| Message {
            t,
            user: "viewer".into(),
            text: text.into(),
        };
        let chat = [
            m(9.0, "avant"),
            m(10.2, "MDR"),
            m(10.5, "trop proche"),
            m(12.0, "regarde https://x.y"),
            m(13.0, "@skee t'es nul"),
            m(14.0, "OMG le saut"),
        ];
        let segs = [Segment {
            start: 10.0,
            end: 20.0,
        }];
        let shown = shown_messages(&chat, &segs);
        let texts: Vec<&str> = shown.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["viewer : MDR", "viewer : OMG le saut"]);
        assert!((shown[1].t - 4.0).abs() < 1e-9);
    }
}
