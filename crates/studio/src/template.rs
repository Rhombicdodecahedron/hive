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
    /// Where two parts of the video meet: "flash" (a short white flash and a soft whoosh, the
    /// default) or "none".
    pub cuts: String,
    /// The source video's size in pixels, for a camera cut around a face; found by the studio.
    #[serde(skip)]
    pub video_size: Option<(u32, u32)>,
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
    /// Where the person's face is, as fractions of the video: the camera is cut around it. Found
    /// by the studio, never saved.
    #[serde(skip)]
    pub face: Option<[f64; 2]>,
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
    /// "poppins", "inter" or "archivo".
    pub font: String,
    /// How long it stays, from the start; 0: the whole clip.
    pub seconds: f64,
}

impl Default for HookStyle {
    fn default() -> Self {
        Self {
            y: 0.08,
            size: 62,
            color: "#000000".into(),
            box_color: "#FFFFFF".into(),
            show: true,
            font: String::new(),
            seconds: 3.5,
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
    pub font: String,
    /// A plate behind the word being said, in this colour; the word is then `highlight`.
    pub plate: Option<String>,
    /// A thick edge around the plate (a sticker).
    pub plate_edge: Option<String>,
    /// The word being said turned by this many degrees.
    pub tilt: f64,
    /// The word being said comes in a little bigger and settles.
    pub pop: bool,
    /// The colours of the other voices, when the transcriber tells them apart: the one who
    /// speaks most stays white, the next takes the first colour… Empty: cyan, pink, green, yellow
    /// (less the ones close to the highlight).
    pub voices: Vec<String>,
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            y: 0.82,
            size: 76,
            highlight: "#FFD60A".into(),
            uppercase: true,
            show: true,
            font: String::new(),
            plate: None,
            plate_edge: None,
            tilt: 0.0,
            pop: false,
            voices: Vec::new(),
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
    /// "plain" (a dark box), "twitch" (names in colour, no box) or "bubbles" (white bubbles
    /// with a coloured initial, a thick edge and a hard shadow).
    #[serde(default)]
    pub style: String,
    /// The messages' font; the names are bold.
    #[serde(default)]
    pub font: String,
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
    /// "slide" in from the left (the default) or "rise": fades in moving up a little.
    #[serde(default)]
    pub motion: String,
}

fn intro_seconds() -> f64 {
    2.6
}

/// A full-frame card after the clip, its last picture held under it: a picture, or the
/// channel to follow written over the darkened game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outro {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PathBuf>,
    /// Instead of a picture: a line ("Rejoins-nous sur Twitch") and the channel's address in a
    /// pill of the account's colour, over the clip's last frame darkened, as on a stream's clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<Follow>,
    #[serde(default = "outro_seconds")]
    pub seconds: f64,
    /// Fades in rather than cutting in.
    #[serde(default)]
    pub fade: bool,
}

/// The end card's words, over the game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    #[serde(default = "follow_line")]
    pub line: String,
    /// The Twitch login: letters, digits and "_".
    pub channel: String,
    /// The pill's colour (#RRGGBB); empty: Twitch's purple.
    #[serde(default)]
    pub colour: String,
}

fn follow_line() -> String {
    "Rejoins-nous sur Twitch".into()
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
    pub user: String,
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
            .chain(self.outro.iter().filter_map(|o| o.picture.as_ref()))
        {
            if !p.is_file() {
                return Err(format!("no picture at {}", p.display()));
            }
        }
        if let Some(o) = &self.outro {
            match (&o.picture, &o.follow) {
                (None, None) => return Err("the end card needs a picture or a channel".into()),
                (_, Some(f))
                    if f.channel.is_empty()
                        || !f
                            .channel
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                {
                    return Err(format!(
                        "the end card's channel \"{}\" isn't a Twitch login",
                        f.channel
                    ));
                }
                _ => {}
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

    /// The camera zones showing a box of the video (not the game, not a picture): what a clip
    /// checks is really a camera on its own frames.
    pub fn camera_sources(&self) -> Vec<Rect> {
        self.zones
            .iter()
            .filter(|z| z.picture.is_none() && z.name != "game")
            .filter_map(|z| z.source)
            .collect()
    }

    /// Without the camera zones whose box is in `gone` (no camera there in this clip): the game
    /// zone grows over the place they left, so the clip has no empty band.
    pub fn without_cameras(&self, gone: &[Rect]) -> Template {
        let mut t = self.clone();
        let mut freed: Vec<Rect> = Vec::new();
        t.zones.retain(|z| {
            let drop = z.picture.is_none()
                && z.name != "game"
                && z.source.is_some_and(|s| gone.contains(&s));
            if drop {
                freed.push(z.at);
            }
            !drop
        });
        if let Some(game) = t.zones.iter_mut().find(|z| z.name == "game") {
            for f in freed {
                let (x0, y0) = (game.at[0].min(f[0]), game.at[1].min(f[1]));
                let x1 = (game.at[0] + game.at[2]).max(f[0] + f[2]);
                let y1 = (game.at[1] + game.at[3]).max(f[1] + f[3]);
                game.at = [x0, y0, x1 - x0, y1 - y0];
            }
        }
        t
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

/// An effect at a time of the clip (seconds from its start).
#[derive(Debug, Clone, PartialEq)]
pub struct Beat {
    pub kind: String,
    pub from: f64,
    pub to: f64,
    /// A face shown big: its share of the screen's height.
    pub size: f64,
}

/// The moment's effects in the clip's time: its parts (silences cut) played back to back. An
/// effect that falls in a cut silence moves to the next part; past the clip, it goes.
pub fn beats(effects: &[crate::moment::Effect], segments: &[crate::moment::Segment]) -> Vec<Beat> {
    let clip = |t: f64| {
        let mut at = 0.0;
        for s in segments {
            if t < s.end {
                return Some(at + (t - s.start).max(0.0));
            }
            at += s.len();
        }
        None
    };
    let length: f64 = segments.iter().map(|s| s.len()).sum();
    effects
        .iter()
        .filter_map(|e| {
            let from = clip(e.at)?;
            let by_itself = match e.kind.as_str() {
                "scare" => 0.35,
                "cam" => 3.0,
                "face" => 2.5,
                _ => 2.0,
            };
            let to = e
                .until
                .and_then(clip)
                .filter(|&u| u > from + 0.3)
                .unwrap_or(from + by_itself)
                .min(from + 8.0)
                .min(length);
            (to > from).then(|| Beat {
                kind: e.kind.clone(),
                from,
                to,
                size: e.size.unwrap_or(FACE_SIZE),
            })
        })
        .collect()
}

/// The part of `src` (fractions of a video `size` big) to show in a place `aspect` wide (width
/// over height, in pixels): as much of it as fits that shape, the face in the middle when there
/// is one (pushed to an edge rather than out of the box), the middle of the box otherwise.
/// `closer` below 1 cuts tighter around the face: a push in on it.
pub fn fit(src: Rect, face: Option<[f64; 2]>, aspect: f64, size: (u32, u32), closer: f64) -> Rect {
    let (vw, vh) = (f64::from(size.0.max(1)), f64::from(size.1.max(1)));
    let [x, y, w, h] = src;
    let (bw, bh) = (w * vw, h * vh);
    let (mut cw, mut ch) = if bw / bh > aspect {
        (bh * aspect, bh)
    } else {
        (bw, bw / aspect)
    };
    cw *= closer;
    ch *= closer;
    let [fx, fy] = face.unwrap_or([x + w / 2.0, y + h / 2.0]);
    let left = (fx * vw - cw / 2.0).clamp(x * vw, x * vw + bw - cw);
    let top = (fy * vh - ch / 2.0).clamp(y * vh, y * vh + bh - ch);
    [left / vw, top / vh, cw / vw, ch / vh]
}

/// A face shown big without a size given: three quarters of the screen.
const FACE_SIZE: f64 = 0.75;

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
    fonts: &Path,
    cuts: &[f64],
    beats: &[Beat],
    outro_texts: Option<(&Path, &Path)>,
    montage: &crate::edit::Montage,
) {
    let (w, h) = (layout.width, layout.height);
    // the montage's punch ins move the game's place only: the template's own zooms, faces
    // and pictures stay as drawn
    let game_moves = crate::render::Moves {
        beats: &[],
        montage,
        aim: &[],
        ..crate::render::Moves::default()
    };
    let cuts: &[f64] = if t.cuts == "none" { &[] } else { cuts };
    let videos: Vec<&Zone> = t.zones.iter().filter(|z| z.picture.is_none()).collect();
    let blur = t.background.is_empty() || t.background == "blur";
    // the streamer's camera, shown big while they react: only when the template places it
    let cam = videos
        .iter()
        .find(|z| z.name == "cam")
        .and_then(|z| z.source.map(|s| (s, z.border.clone())));
    let bigs: Vec<&Beat> = if cam.is_some() {
        beats.iter().filter(|b| b.kind == "cam").take(2).collect()
    } else {
        Vec::new()
    };
    // a push in on the streamer's face, in the camera's own place, while they react
    let cam_zone = videos
        .iter()
        .find(|z| z.name == "cam" && z.source.is_some());
    let faces: Vec<&Beat> = if cam_zone.is_some() {
        beats.iter().filter(|b| b.kind == "face").take(2).collect()
    } else {
        Vec::new()
    };
    // while the camera is shown big, it leaves its own place: one camera on screen at a time
    let away = bigs
        .iter()
        .chain(&faces)
        .map(|b| format!("between(t,{:.2},{:.2})", b.from, b.to))
        .collect::<Vec<_>>()
        .join("+");
    let size = t.video_size.unwrap_or((1920, 1080));
    let splits = videos.len() + usize::from(blur) + bigs.len() + faces.len();
    g.push_str(&format!(
        "[vc]{}split={}",
        crate::render::lift(&game_moves),
        splits.max(1)
    ));
    for i in 0..videos.len() {
        g.push_str(&format!("[z{i}src]"));
    }
    if blur {
        g.push_str("[bgsrc]");
    }
    for k in 0..bigs.len() {
        g.push_str(&format!("[big{k}src]"));
    }
    for k in 0..faces.len() {
        g.push_str(&format!("[face{k}src]"));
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
            Some(src) => {
                let [sx, sy, sw, sh] = fit(src, z.face, f64::from(pw) / f64::from(ph), size, 1.0);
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
        let moved = if z.name == "cam" {
            String::new()
        } else {
            crate::render::push(&game_moves, pw, ph)
        };
        g.push_str(&format!(
            "[z{i}src]{crop}scale={pw}:{ph}:force_original_aspect_ratio=increase,crop={pw}:{ph}{moved}{border}[z{i}];"
        ));
        let prev = if i == 0 {
            "base".to_owned()
        } else {
            format!("l{}", i - 1)
        };
        let gone = if z.name == "cam" && z.source.is_some() && !away.is_empty() {
            format!(":enable='not({away})'")
        } else {
            String::new()
        };
        g.push_str(&format!(
            "[{prev}][z{i}]overlay={}:{}{gone}[l{i}];",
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
        if i.motion == "rise" {
            // fades in while moving up a little, eased; fades out at the end
            g.push_str(&format!(
                "movie='{}',format=rgba,scale={}:{}:force_original_aspect_ratio=decrease,loop=loop=-1:size=1,setpts=N/30/TB,trim=duration={s:.2},\
                 fade=t=in:st=0:d=0.3:alpha=1,fade=t=out:st={out:.2}:d=0.3:alpha=1[intro];\
                 [{last}][intro]overlay=x={x}:y='{y}+48*pow(max(0,1-t/0.35),3)':eof_action=pass[li];",
                escape_path(&i.picture),
                px(iw, w).max(2),
                px(ih, h).max(2),
                out = s - 0.3,
            ));
        } else {
            // in from the left for 0.35 s, out to the left in the last 0.35 s
            g.push_str(&format!(
            "movie='{}',format=rgba,scale={}:{}:force_original_aspect_ratio=decrease[intro];\
             [{last}][intro]overlay=x='if(lt(t,0.35),-overlay_w+({x}+overlay_w)*t/0.35,if(gt(t,{out:.2}),{x}-({x}+overlay_w)*(t-{out:.2})/0.35,{x}))':y={y}:eof_action=repeat:enable='lt(t,{s:.2})'[li];",
            escape_path(&i.picture),
            px(iw, w).max(2),
            px(ih, h).max(2),
                out = s - 0.35,
            ));
        }
        last = "li".to_owned();
    }
    if let Some(z) = cam_zone {
        // the face big in the middle of the screen, as tall as the moment asks: almost the
        // whole screen for a scream, less for a look into the camera
        let src = z.source.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let border = z
            .border
            .as_deref()
            .and_then(hex)
            .map(|c| format!(",drawbox=x=0:y=0:w=iw:h=ih:color={c}:t=8"))
            .unwrap_or_default();
        for (k, b) in faces.iter().enumerate() {
            let share = b.size.clamp(0.35, 0.95);
            let (fw, fh) = (
                px(if share > 0.6 { 1.0 } else { 0.9 }, w).max(2),
                px(share, h).max(2),
            );
            let [sx, sy, sw, sh] = fit(src, z.face, f64::from(fw) / f64::from(fh), size, 1.0);
            g.push_str(&format!(
                "[face{k}src]crop=iw*{sw:.4}:ih*{sh:.4}:iw*{sx:.4}:ih*{sy:.4},scale={fw}:{fh}{border},format=yuva420p,\
                 fade=t=in:st={a:.2}:d=0.3:alpha=1,fade=t=out:st={o:.2}:d=0.3:alpha=1[face{k}];\
                 [{last}][face{k}]overlay={fx}:{fy}:enable='between(t,{a:.2},{e:.2})'[lf{k}];",
                a = b.from,
                o = (b.to - 0.3).max(b.from),
                e = b.to,
                fx = (w - fw) / 2,
                fy = (h - fh) / 2,
            ));
            last = format!("lf{k}");
        }
    }
    if let Some((src, border)) = &cam {
        // half the screen, in the middle, fading in and out
        let (bw, bh) = (w, px(0.42, h));
        let face = cam_zone.and_then(|z| z.face);
        let [sx, sy, sw, sh] = fit(*src, face, f64::from(bw) / f64::from(bh), size, 1.0);
        let by = (h - bh) / 2;
        let border = border
            .as_deref()
            .and_then(hex)
            .map(|c| format!(",drawbox=x=0:y=0:w=iw:h=ih:color={c}:t=8"))
            .unwrap_or_default();
        for (k, b) in bigs.iter().enumerate() {
            g.push_str(&format!(
                "[big{k}src]crop=iw*{sw:.4}:ih*{sh:.4}:iw*{sx:.4}:ih*{sy:.4},scale={bw}:{bh}:force_original_aspect_ratio=increase,crop={bw}:{bh}{border},format=yuva420p,\
                 fade=t=in:st={a:.2}:d=0.25:alpha=1,fade=t=out:st={z:.2}:d=0.25:alpha=1[big{k}];\
                 [{last}][big{k}]overlay=0:{by}:enable='between(t,{a:.2},{e:.2})'[lb{k}];",
                a = b.from,
                z = (b.to - 0.25).max(b.from),
                e = b.to,
            ));
            last = format!("lb{k}");
        }
    }
    // a push in on the peaks: the frame 12 % closer, faded in and out over it. Not zoompan:
    // it ignores the timestamps it is given and, after an overlay, makes the clip endless
    for (k, b) in beats
        .iter()
        .filter(|b| b.kind == "zoom")
        .take(3)
        .enumerate()
    {
        let (zw, zh) = (px(1.12, w), px(1.12, h));
        g.push_str(&format!(
            "[{last}]split=2[zm{k}][zs{k}];\
             [zs{k}]scale={zw}:{zh},crop={w}:{h},format=yuva420p,fade=t=in:st={a:.2}:d=0.35:alpha=1,fade=t=out:st={z:.2}:d=0.4:alpha=1[zz{k}];\
             [zm{k}][zz{k}]overlay=0:0:enable='between(t,{a:.2},{e:.2})'[lz{k}];",
            a = b.from,
            z = (b.to - 0.4).max(b.from),
            e = b.to,
        ));
        last = format!("lz{k}");
    }
    g.push_str(&format!("[{last}]null"));
    // a jump scare: the picture shakes for a third of a second and flashes
    let scares: Vec<&Beat> = beats.iter().filter(|b| b.kind == "scare").collect();
    if !scares.is_empty() {
        let on = scares
            .iter()
            .map(|b| format!("between(t,{:.2},{:.2})", b.from, b.to))
            .collect::<Vec<_>>()
            .join("+");
        g.push_str(&format!(
            ",crop=w=iw-36:h=ih-36:x='18+if({on},16*sin(t*97),0)':y='18+if({on},16*cos(t*83),0)',scale={w}:{h}"
        ));
        for b in &scares {
            g.push_str(&format!(
                ",drawbox=x=0:y=0:w=iw:h=ih:color=white@0.6:t=fill:enable='between(t,{:.2},{:.2})'",
                b.from,
                b.from + 0.1
            ));
        }
    }
    // where two parts meet: a short white flash, so the jump reads as a cut, not a glitch
    for c in cuts {
        g.push_str(&format!(
            ",drawbox=x=0:y=0:w=iw:h=ih:color=white@0.45:t=fill:enable='between(t,{:.2},{:.2})'",
            (c - 0.04).max(0.0),
            c + 0.08
        ));
    }

    let fonts_dir = escape_path(fonts);
    let hs = t.hook.clone().unwrap_or_default();
    let font_e = escape_path(&fonts.join(crate::media::face(&hs.font).0));
    if hs.show {
        let top = px(hs.y.clamp(0.0, 0.95), h);
        let line = hs.size * 155 / 100;
        // gone after its seconds, fading out the last 0.3 s: the clip speaks for itself then
        let until = if hs.seconds > 0.5 {
            let s = hs.seconds.min(length);
            format!(
                ":alpha='if(lt(t,{a:.2}),1,max(0,({s:.2}-t)/0.3))':enable='lt(t,{s:.2})'",
                a = s - 0.3
            )
        } else {
            String::new()
        };
        for (i, f) in hook_files.iter().enumerate() {
            g.push_str(&format!(
                ",drawtext=fontfile='{font_e}':textfile='{}':fontsize={}:fontcolor={}:box=1:boxcolor={}:boxborderw=18:x=(w-text_w)/2:y={}{until}",
                escape_path(f.as_ref()),
                hs.size,
                hex(&hs.color).unwrap_or_else(|| "black".into()),
                hex(&hs.box_color).unwrap_or_else(|| "white".into()),
                top + i as u32 * line
            ));
        }
    }
    // the captions and the chat, written by `ass`
    if let Some(ass) = subtitles {
        g.push_str(&format!(
            ",subtitles='{}':fontsdir='{fonts_dir}'",
            escape_path(ass)
        ));
    }
    let end = t.outro_seconds();
    let drawn = t
        .outro
        .as_ref()
        .and_then(|o| o.follow.as_ref())
        .zip(outro_texts);
    if let Some((f, (line, address))) = drawn {
        // the game's last frame held and darkened, the line, the channel in its pill
        let pill = hex(&f.colour).unwrap_or_else(|| "0x9146FF".into());
        let font = escape_path(&fonts.join(crate::media::face("").0));
        g.push_str(&format!(
            ",tpad=stop_mode=clone:stop_duration={end:.2},\
             drawbox=x=0:y=0:w=iw:h=ih:color=black@0.72:t=fill:enable='gte(t,{length:.2})',\
             drawtext=fontfile='{font}':textfile='{}':fontsize=70:fontcolor=white:x=(w-text_w)/2:y=h/2-110:enable='gte(t,{length:.2})',\
             drawtext=fontfile='{font}':textfile='{}':fontsize=60:fontcolor=white:box=1:boxcolor={pill}:boxborderw=20:x=(w-text_w)/2:y=h/2+10:enable='gte(t,{length:.2})'",
            escape_path(line),
            escape_path(address),
        ));
    } else if let Some(o) = &t.outro
        && let Some(picture) = &o.picture
    {
        // a fade needs frames: the picture is looped over the clip and the card
        let fade = if o.fade {
            format!(
                ",loop=loop=-1:size=1,setpts=N/30/TB,trim=duration={:.2},fade=t=in:st={length:.2}:d=0.35:alpha=1",
                length + end + 0.5
            )
        } else {
            String::new()
        };
        g.push_str(&format!(
            ",tpad=stop_mode=clone:stop_duration={end:.2}[pre];movie='{}',format=rgba,scale={w}:{h}:force_original_aspect_ratio=decrease{fade}[outro];\
             [pre][outro]overlay=(W-w)/2:(H-h)/2:eof_action=repeat:enable='gte(t,{length:.2})'",
            escape_path(picture)
        ));
    }
    g.push_str(",fps=30,format=yuv420p[v];");
    // the montage's sounds, from a kit, replace the template's synthetic ones
    if !montage.sounds.is_empty() {
        crate::render::mix(g, &game_moves, end);
        return;
    }
    let pad = if end > 0.0 {
        format!("apad=pad_dur={end:.2},")
    } else {
        String::new()
    };
    // the sound at the start, and a soft whoosh under each cut
    let mut fx: Vec<String> = t.sound.iter().map(sound_source).collect();
    for c in cuts {
        let ms = ((c - 0.2).max(0.0) * 1000.0) as u64;
        fx.push(format!(
            "anoisesrc=d=0.4:c=pink:a=0.5,highpass=f=700,lowpass=f=4500,afade=t=in:d=0.18,afade=t=out:st=0.18:d=0.22,volume=0.25,adelay={ms}|{ms}"
        ));
    }
    if fx.is_empty() {
        g.push_str(&format!(
            "[ac]{pad}loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,asetpts=N/SR/TB[aout]"
        ));
    } else {
        let mut ins = String::new();
        for (i, src) in fx.iter().enumerate() {
            g.push_str(&format!("{src},aresample=48000[fx{i}];"));
            ins.push_str(&format!("[fx{i}]"));
        }
        g.push_str(&format!(
            "[ac]{pad}aresample=48000[main];[main]{ins}amix=inputs={}:duration=first:normalize=0,loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,asetpts=N/SR/TB[aout]",
            fx.len() + 1
        ));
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

/// A colour for ASS styles, with its transparency (00 opaque, FF clear): &HAABBGGRR.
fn style_colour(c: &str, alpha: u8) -> Option<String> {
    let c = c.trim().trim_start_matches('#');
    if c.len() != 6 || !c.chars().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("&H{alpha:02X}{}{}{}", &c[4..6], &c[2..4], &c[0..2]).to_uppercase())
}

/// The other voices' colours in the captions, in order.
const VOICES: [&str; 4] = ["#6CF0FF", "#FF8AD8", "#8CFF7A", "#FFE14D"];

/// The colours the other voices take: the template's, else ours less those too close to the
/// word being said, so another voice never looks like the main one's highlighted word.
fn voice_colours(custom: &[String], highlight: &str) -> Vec<String> {
    if !custom.is_empty() {
        return custom.to_vec();
    }
    let rgb = |c: &str| {
        let c = c.trim().trim_start_matches('#');
        (c.len() == 6)
            .then(|| [0, 2, 4].map(|i| i32::from_str_radix(&c[i..i + 2], 16).unwrap_or(0)))
    };
    let near = |c: &str| match (rgb(c), rgb(highlight)) {
        (Some(a), Some(b)) => (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() < 150,
        _ => false,
    };
    VOICES
        .iter()
        .filter(|v| !near(v))
        .map(|v| (*v).to_owned())
        .collect()
}

/// The name colours of the chat, as Twitch picks them, and brighter ones for bubbles' initials.
const NAMES: [&str; 8] = [
    "#FF7F50", "#1E90FF", "#00E676", "#FF69B4", "#B2FF59", "#FFB300", "#40C4FF", "#E040FB",
];

fn name_colour(user: &str) -> &'static str {
    let h = user
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    NAMES[h as usize % NAMES.len()]
}

fn chat_escape(text: &str) -> String {
    text.replace(['{', '}', '\\'], "").replace('\n', " ")
}

/// The template's captions and chat as one ASS file, or None when it would be empty.
pub fn ass(
    t: &Template,
    layout: &Layout,
    steps: &[crate::render::Step],
    chat: &[ShownMessage],
) -> Option<String> {
    use crate::media::face;
    use crate::render::ass_time;
    let (w, h) = (layout.width, layout.height);
    let mut styles = Vec::new();
    let mut events = Vec::new();
    let style = |name: &str,
                 font: &str,
                 size: u32,
                 primary: &str,
                 outline: &str,
                 back: &str,
                 border: u8,
                 out: u32,
                 shadow: u32,
                 align: u8,
                 margin: u32| {
        format!(
            "Style: {name},{font},{size},{primary},{primary},{outline},{back},0,0,0,0,100,100,1,0,{border},{out},{shadow},{align},60,60,{margin},1"
        )
    };

    if let Some(c) = t.captions.as_ref().filter(|c| c.show && !steps.is_empty()) {
        let fam = face(&c.font).1;
        let size = c.size.clamp(20, 160);
        let margin = t.caption_margin(layout);
        let word = style_colour(&c.highlight, 0).unwrap_or_else(|| "&H000AD6FF".into());
        let edge = (size / 11).max(3);
        styles.push(style(
            "Cap",
            fam,
            size,
            "&H00FFFFFF",
            "&H00000000",
            "&H64000000",
            1,
            edge,
            0,
            2,
            margin,
        ));
        let plate = c.plate.as_deref().and_then(|p| style_colour(p, 0));
        let pad = (size / 7).max(6);
        if let Some(p) = &plate {
            styles.push(style("Plate", fam, size, &word, p, p, 3, pad, 0, 2, margin));
            if let Some(e) = c.plate_edge.as_deref().and_then(|e| style_colour(e, 0)) {
                styles.push(style(
                    "Edge",
                    fam,
                    size,
                    "&HFF000000",
                    &e,
                    &e,
                    3,
                    pad + edge.max(5),
                    0,
                    2,
                    margin,
                ));
            }
        }
        let mut now = String::new();
        if c.pop {
            now.push_str("\\fscx116\\fscy116\\t(0,140,\\fscx100\\fscy100)");
        }
        if c.tilt.abs() > 0.1 {
            now.push_str(&format!("\\frz{:.1}", c.tilt.clamp(-12.0, 12.0)));
        }
        let voices = voice_colours(&c.voices, &c.highlight);
        let said = ass_colour(&c.highlight).unwrap_or_else(|| "&H0AD6FF&".into());
        for st in steps {
            let Some((cur, before)) = st.words.split_last() else {
                continue;
            };
            // another voice than the main one: its whole line in its colour, the word being said
            // too, so who speaks shows at a glance
            let other = st
                .voice
                .filter(|&v| v > 0 && !voices.is_empty())
                .and_then(|v| ass_colour(&voices[(v - 1) % voices.len()]));
            let tint = other
                .as_ref()
                .map(|c| format!("{{\\c{c}}}"))
                .unwrap_or_default();
            let word = other.clone().unwrap_or_else(|| said.clone());
            let box_tint = other
                .as_ref()
                .map(|c| format!("\\3c{c}"))
                .unwrap_or_default();
            let before = if before.is_empty() {
                String::new()
            } else {
                format!("{} ", before.join(" "))
            };
            let (t0, t1) = (ass_time(st.t0), ass_time(st.t1));
            match &plate {
                None => events.push(format!(
                    "Dialogue: 0,{t0},{t1},Cap,,0,0,0,,{tint}{before}{{\\c{word}{now}}}{cur}"
                )),
                Some(_) => {
                    // the line as usual with the word hidden, its plate on top: the same text in
                    // every layer keeps them aligned
                    events.push(format!(
                        "Dialogue: 0,{t0},{t1},Cap,,0,0,0,,{tint}{before}{{\\alpha&HFF&{now}}}{cur}"
                    ));
                    let hidden = "{\\1a&HFF&\\3a&HFF&}";
                    if styles.iter().any(|s| s.starts_with("Style: Edge,")) {
                        events.push(format!("Dialogue: 1,{t0},{t1},Edge,,0,0,0,,{hidden}{before}{{\\1a&HFF&\\3a&H00&{now}}}{cur}"));
                    }
                    // another voice's word on a plate of its colour
                    events.push(format!("Dialogue: 2,{t0},{t1},Plate,,0,0,0,,{hidden}{before}{{\\1a&H00&\\3a&H00&{box_tint}{now}}}{cur}"));
                }
            }
        }
    }

    if let Some(z) = t.chat.as_ref().filter(|_| !chat.is_empty()) {
        let size = z.size.clamp(20, 90);
        let lines = z.lines.clamp(1, 8);
        let [x, y, _, ch] = z.at;
        let step = f64::from(px(ch, h)) / lines as f64;
        let x0 = px(x, w) + 12;
        let row = |above: usize| {
            f64::from(px(y, h))
                + (lines - 1 - above) as f64 * step
                + (step - f64::from(size) * 1.25) / 2.0
        };
        let msg = face(if z.font.is_empty() {
            "inter-semibold"
        } else {
            &z.font
        })
        .1;
        let bold = face("inter").1;
        let pad = (size / 4).max(6);
        match z.style.as_str() {
            "twitch" => styles.push(style(
                "Chat",
                msg,
                size,
                "&H00FFFFFF",
                "&H50000000",
                "&H90000000",
                1,
                3,
                2,
                7,
                0,
            )),
            "bubbles" => {
                styles.push(style(
                    "Chat",
                    msg,
                    size,
                    "&H00111111",
                    "&H00FFFFFF",
                    "&H00FFFFFF",
                    3,
                    pad,
                    0,
                    7,
                    0,
                ));
                styles.push(style(
                    "ChatEdge",
                    msg,
                    size,
                    "&HFF000000",
                    "&H00111111",
                    "&H00111111",
                    3,
                    pad + 4,
                    0,
                    7,
                    0,
                ));
            }
            _ => styles.push(style(
                "Chat",
                msg,
                size,
                "&H00FFFFFF",
                "&H70000000",
                "&H70000000",
                3,
                pad,
                0,
                7,
                0,
            )),
        }
        let times: Vec<f64> = chat.iter().map(|m| m.t).collect();
        for (k, m) in chat.iter().enumerate() {
            let user = chat_escape(&m.user);
            let text = chat_escape(&m.text);
            let colour = name_colour(&m.user);
            let line = match z.style.as_str() {
                "twitch" => format!(
                    "{{\\fn{bold}\\c{}}}{user}{{\\c&HFFFFFF&}}: {{\\fn{msg}}}{text}",
                    ass_colour(colour).unwrap_or_default()
                ),
                "bubbles" => {
                    let initial: String = user
                        .chars()
                        .next()
                        .map(|c| c.to_uppercase().collect())
                        .unwrap_or_else(|| "?".into());
                    format!(
                        "{{\\fn{bold}\\3c{}\\1c&H111111&}} {initial} {{\\fn{msg}\\3c&HFFFFFF&\\1c&H111111&}} {text}",
                        ass_colour(colour).unwrap_or_default()
                    )
                }
                _ => format!("{user} : {text}"),
            };
            // the bubbles' edge: the same runs in the same fonts, so the boxes line up
            let edge = (z.style == "bubbles").then(|| {
                let initial: String = user
                    .chars()
                    .next()
                    .map(|c| c.to_uppercase().collect())
                    .unwrap_or_else(|| "?".into());
                format!("{{\\fn{bold}}} {initial} {{\\fn{msg}}} {text}")
            });
            let rows = chat_rows(&times, k, lines);
            for (i, (from, to, above)) in rows.iter().enumerate() {
                let y1 = row(*above);
                let first = i == 0;
                let fade_out = if i + 1 == rows.len() { 220 } else { 0 };
                let (y0, fade_in, grow) = if first {
                    (
                        y1 + step * 0.45,
                        160,
                        "\\fscx88\\fscy88\\t(0,160,\\fscx100\\fscy100)",
                    )
                } else {
                    (row(above - 1), 0, "")
                };
                let anim = format!(
                    "\\move({x0},{y0:.0},{x0},{y1:.0},0,160)\\fad({fade_in},{fade_out}){grow}"
                );
                let (a, b) = (ass_time(*from), ass_time(*to));
                if let Some(edge) = &edge {
                    // a thick edge, and the same block shifted down right: a hard shadow
                    for d in [7.0, 0.0] {
                        let shifted = format!(
                            "\\move({:.0},{:.0},{:.0},{:.0},0,160)\\fad({fade_in},{fade_out}){grow}",
                            f64::from(x0) + d,
                            y0 + d,
                            f64::from(x0) + d,
                            y1 + d
                        );
                        events.push(format!(
                            "Dialogue: 3,{a},{b},ChatEdge,,0,0,0,,{{{shifted}}}{edge}"
                        ));
                    }
                }
                events.push(format!("Dialogue: 4,{a},{b},Chat,,0,0,0,,{{{anim}}}{line}"));
            }
        }
    }

    if events.is_empty() {
        return None;
    }
    Some(format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 2\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         {}\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{}\n",
        styles.join("\n"),
        events.join("\n")
    ))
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
                user: m.user.trim().to_owned(),
                text: text.to_owned(),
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
    fn effects_land_at_their_time_in_the_clip() {
        use crate::moment::{Effect, Segment};
        let parts = [
            Segment {
                start: 100.0,
                end: 110.0,
            },
            Segment {
                start: 200.0,
                end: 205.0,
            },
        ];
        let e = |kind: &str, at: f64, until: Option<f64>| Effect {
            kind: kind.into(),
            at,
            until,
            size: None,
            text: None,
            speed: None,
            x: None,
        };
        let b = super::beats(
            &[
                e("scare", 104.0, None),
                e("cam", 201.0, Some(204.0)),
                e("zoom", 150.0, None),
                e("zoom", 300.0, None),
            ],
            &parts,
        );
        let got: Vec<(&str, f64, f64)> =
            b.iter().map(|b| (b.kind.as_str(), b.from, b.to)).collect();
        // 150 s fell between the parts: it moves to the next one; past the clip, it goes
        assert_eq!(
            got,
            vec![
                ("scare", 4.0, 4.35),
                ("cam", 11.0, 14.0),
                ("zoom", 10.0, 12.0)
            ]
        );
    }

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

    #[test]
    fn a_camera_is_cut_around_the_face_and_closer_for_a_push_in() {
        // a 1920x1080 video, its webcam the right third of the top: 640x324 px
        let src = [2.0 / 3.0, 0.0, 1.0 / 3.0, 0.3];
        let square = |r: Rect| (r[2] * 1920.0 / (r[3] * 1080.0) * 100.0).round() / 100.0;
        // a square place: 324x324 of it, the face at 80 % across stays inside the box
        let r = fit(src, Some([0.94, 0.15]), 1.0, (1920, 1080), 1.0);
        assert_eq!(square(r), 1.0);
        assert!(
            (r[0] * 1920.0 + r[2] * 1920.0 - 1920.0).abs() < 1.0,
            "pushed to the box's edge: {r:?}"
        );
        // the face in the middle: centred on it
        let mid = fit(src, Some([0.8, 0.15]), 1.0, (1920, 1080), 1.0);
        assert!(((mid[0] + mid[2] / 2.0) - 0.8).abs() < 1e-9, "{mid:?}");
        // no face: the middle of the box, as before
        let none = fit(src, None, 1.0, (1920, 1080), 1.0);
        assert!(((none[0] + none[2] / 2.0) - (src[0] + src[2] / 2.0)).abs() < 1e-9);
        let closer = fit(src, Some([0.8, 0.15]), 1.0, (1920, 1080), 0.62);
        assert!(
            (closer[2] - mid[2] * 0.62).abs() < 1e-9
                && ((closer[0] + closer[2] / 2.0) - 0.8).abs() < 1e-9
        );
    }

    fn zone(name: &str, at: Rect) -> Zone {
        Zone {
            name: name.into(),
            at,
            source: None,
            auto: false,
            picture: None,
            border: None,
            face: None,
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
            Path::new("/tmp/fonts"),
            &[10.0],
            &[Beat {
                kind: "zoom".into(),
                from: 4.0,
                to: 6.0,
                size: 0.0,
            }],
            None,
            &crate::edit::Montage::default(),
        );
        assert!(g.contains("color=c=0x101418:s=1080x1920"), "{g}");
        assert!(
            g.contains("[z0src]scale=1080:1344"),
            "the game fills its place: {g}"
        );
        assert!(
            g.contains("crop=iw*0.2500:ih*0.2370:iw*0.7500:ih*0.0315,scale=1080:576"),
            "the camera cut to its place's shape, in the middle without a face: {g}"
        );
        assert!(g.contains("[l0][z1]overlay=0:0[l1]"), "{g}");
        assert!(g.contains("drawbox=x=0:y=0:w=iw:h=ih:color=0x9146FF"));

        // the end card drawn over the game: the line, the channel in the account's colour
        let mut card = t.clone();
        card.outro = Some(Outro {
            picture: None,
            follow: Some(Follow {
                line: "Rejoins-nous sur Twitch".into(),
                channel: "skeesox".into(),
                colour: "#E91E63".into(),
            }),
            seconds: 2.0,
            fade: false,
        });
        let mut g3 = String::from("[v0][a0]concat=n=1:v=1:a=1[vc][ac];");
        graph(
            &mut g3,
            &card,
            &Layout::default(),
            12.0,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/fonts"),
            &[],
            &[],
            Some((Path::new("/tmp/line.txt"), Path::new("/tmp/address.txt"))),
            &crate::edit::Montage::default(),
        );
        assert!(
            g3.contains("tpad=stop_mode=clone:stop_duration=2.00"),
            "{g3}"
        );
        assert!(g3.contains(
            "textfile='/tmp/address.txt':fontsize=60:fontcolor=white:box=1:boxcolor=0xE91E63"
        ));
        assert!(!g3.contains("movie="), "no picture: {g3}");

        // the face found in the camera: cut around it, and pushed in on while they react
        let mut faced = t.clone();
        faced.zones[1].face = Some([0.95, 0.2]);
        let mut g2 = String::from("[v0][a0]concat=n=1:v=1:a=1[vc][ac];");
        graph(
            &mut g2,
            &faced,
            &Layout::default(),
            12.0,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/fonts"),
            &[],
            &[Beat {
                kind: "face".into(),
                from: 7.0,
                to: 9.5,
                size: 0.8,
            }],
            None,
            &crate::edit::Montage::default(),
        );
        assert!(g2.contains("split=3[z0src][z1src][face0src]"), "{g2}");
        assert!(
            g2.contains("[l0][z1]overlay=0:0:enable='not(between(t,7.00,9.50))'[l1]"),
            "the camera leaves its place while its face is shown big: {g2}"
        );
        assert_eq!(
            g2.matches("enable='not(").count(),
            1,
            "the game stays: {g2}"
        );
        assert!(
            g2.contains("crop=iw*0.2500:ih*0.2370:iw*0.7500:ih*0.0630,scale=1080:576"),
            "the face low in the box: the cut follows it down: {g2}"
        );
        assert!(
            g2.contains("[face0src]crop=iw*0.1187:ih*0.3000:iw*0.8813:ih*0.0000,scale=1080:1536"),
            "the face big, at the share asked, cut around it (pushed in from the box's edge): {g2}"
        );
        assert!(
            g2.contains("overlay=0:192:enable='between(t,7.00,9.50)'[lf0]"),
            "{g2}"
        );
        assert!(g.contains("sine=f=880"));
        assert!(g.ends_with("[aout]"));
        assert!(g.contains("fontfile='/tmp/fonts/Poppins-ExtraBold.ttf'"));
        assert!(
            g.contains(
                "drawbox=x=0:y=0:w=iw:h=ih:color=white@0.45:t=fill:enable='between(t,9.96,10.08)'"
            ),
            "a flash at the cut: {g}"
        );
        assert!(
            g.contains("adelay=9800|9800") && g.contains("amix=inputs=3"),
            "the sound and a whoosh: {g}"
        );
        assert!(
            g.contains(":enable='lt(t,3.50)'"),
            "the hook goes after 3.5 s: {g}"
        );
        // zoompan ignores timestamps and, after an overlay, makes an endless clip
        assert!(
            !g.contains("zoompan") && g.contains("overlay=0:0:enable='between(t,4.00,6.00)'"),
            "{g}"
        );
    }

    #[test]
    fn the_word_said_gets_its_plate_and_the_chat_its_bubbles() {
        let t = Template {
            captions: Some(CaptionStyle {
                plate: Some("#FFE14D".into()),
                plate_edge: Some("#111111".into()),
                highlight: "#111111".into(),
                tilt: -3.0,
                pop: true,
                font: "archivo".into(),
                ..CaptionStyle::default()
            }),
            chat: Some(ChatZone {
                at: [0.04, 0.6, 0.6, 0.16],
                lines: 3,
                size: 40,
                style: "bubbles".into(),
                font: "inter".into(),
            }),
            ..Template::default()
        };
        let steps = vec![crate::render::Step {
            t0: 1.0,
            t1: 1.4,
            words: vec!["il".into(), "a".into(), "sauté".into()],
            voice: None,
        }];
        let chat = vec![
            ShownMessage {
                t: 1.0,
                user: "kiki".into(),
                text: "MDR {le} saut".into(),
            },
            ShownMessage {
                t: 2.0,
                user: "zz".into(),
                text: "trop fort".into(),
            },
        ];
        let a = ass(&t, &Layout::default(), &steps, &chat).unwrap();
        assert!(a.contains("Style: Cap,Archivo Black,76,"), "{a}");
        assert!(
            a.contains("Style: Plate,Archivo Black,76,&H00111111,&H00111111,&H004DE1FF"),
            "{a}"
        );
        assert!(
            a.contains("Dialogue: 0,0:00:01.00,0:00:01.40,Cap,,0,0,0,,il a {\\alpha&HFF&\\fscx116"),
            "{a}"
        );
        assert!(a.contains("Dialogue: 2,0:00:01.00,0:00:01.40,Plate,,0,0,0,,{\\1a&HFF&\\3a&HFF&}il a {\\1a&H00&\\3a&H00&"), "{a}");
        assert!(a.contains("\\frz-3.0}sauté"), "{a}");
        // the first message: in on the bottom row, then pushed up by the second
        assert_eq!(a.matches(",Chat,,").count(), 3, "{a}");
        assert_eq!(a.matches(",ChatEdge,,").count(), 6, "{a}");
        assert!(
            a.contains(" K {\\fnInter SemiBold") || a.contains(" K {\\fnInter ExtraBold"),
            "{a}"
        );
        assert!(!a.contains("{le}"), "no override from a message: {a}");
        assert!(ass(&Template::default(), &Layout::default(), &[], &[]).is_none());
    }

    #[test]
    fn another_voice_takes_its_colour_never_the_highlights() {
        // the highlight is yellow: the other voices are cyan, pink, green, never yellow
        let v = voice_colours(&[], "#FFD60A");
        assert_eq!(v, ["#6CF0FF", "#FF8AD8", "#8CFF7A"]);
        assert_eq!(voice_colours(&["#ABCDEF".into()], "#FFD60A"), ["#ABCDEF"]);
        let t = Template {
            captions: Some(CaptionStyle {
                highlight: "#FFD60A".into(),
                ..CaptionStyle::default()
            }),
            ..Template::default()
        };
        let step = |voice| crate::render::Step {
            t0: 1.0,
            t1: 1.4,
            words: vec!["tu".into(), "vois".into()],
            voice: Some(voice),
        };
        let a = ass(&t, &Layout::default(), &[step(0), step(1)], &[]).unwrap();
        assert!(
            a.contains(",,tu {\\c&H0AD6FF&}vois"),
            "the main voice: white, the word said yellow: {a}"
        );
        assert!(
            a.contains(",,{\\c&HFFF06C&}tu {\\c&HFFF06C&}vois"),
            "the other voice: all its line in cyan: {a}"
        );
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
        assert_eq!(texts, ["MDR", "OMG le saut"]);
        assert!((shown[1].t - 4.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod camera_tests {
    use super::{Template, Zone};

    fn zone(name: &str, at: [f64; 4], source: Option<[f64; 4]>) -> Zone {
        Zone {
            name: name.into(),
            at,
            source,
            auto: false,
            picture: None,
            border: None,
            face: None,
        }
    }

    #[test]
    fn a_camera_missing_from_a_clip_leaves_its_place_to_the_game() {
        let cam = [0.78, 0.12, 0.2, 0.2];
        let t = Template {
            zones: vec![
                zone("cam", [0.0, 0.0, 1.0, 0.3], Some(cam)),
                zone("game", [0.0, 0.3, 1.0, 0.7], None),
            ],
            ..Template::default()
        };
        assert_eq!(t.camera_sources(), [cam]);
        let without = t.without_cameras(&[cam]);
        assert_eq!(without.zones.len(), 1);
        assert_eq!(without.zones[0].name, "game");
        assert_eq!(without.zones[0].at, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(t.without_cameras(&[]), t, "nothing gone: the same look");
    }
}
