//! How a clip looks, as ffmpeg filters: the gameplay zoomed in the middle of a 9:16 frame, a
//! blurred copy of it behind, the hook in a white box above, and the words below, one to three
//! at a time, the one being said in colour. A video with cameras on the players (a stream, a
//! duel between two creators) has them on top instead, side by side; a stream's clip also has
//! the channel's name sliding in at the start and a card to follow it at the end.

use std::path::Path;

use crate::media::FONT_FAMILY;
use crate::moment::Segment;
use crate::words::Word;

/// Cameras on top: where they are in the video, and for a stream the channel to follow.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    /// The cameras' boxes in the video (one to three), as fractions of its width and height:
    /// x, y, w, h. Shown side by side, left to right.
    pub webcams: Vec<[f64; 4]>,
    /// The Twitch channel's login ("skeesox"): letters, digits and "_" only. None: the cameras
    /// only, no address and no card at the end (a video that isn't a stream).
    pub channel: Option<String>,
    /// The end card's line (default "Rejoins-nous sur Twitch").
    pub follow: String,
}

/// More cameras than this and each is too narrow to see a face.
pub const MOST_CAMS: usize = 3;

pub fn check_box(b: [f64; 4]) -> Result<[f64; 4], String> {
    let [x, y, w, h] = b;
    if !(0.0..1.0).contains(&x)
        || !(0.0..1.0).contains(&y)
        || w <= 0.05
        || h <= 0.05
        || x + w > 1.001
        || y + h > 1.001
    {
        return Err("a camera's box is x,y,w,h as fractions of the video (0.7,0,0.3,0.3)".into());
    }
    Ok(b)
}

impl Stream {
    /// A stream's clip: its webcam, and the channel to follow.
    pub fn new(webcam: [f64; 4], channel: &str, follow: Option<&str>) -> Result<Self, String> {
        Self::cams(vec![webcam], Some(channel), follow)
    }

    /// Cameras on top, left to right; with a channel, a stream's address and end card too.
    pub fn cams(
        webcams: Vec<[f64; 4]>,
        channel: Option<&str>,
        follow: Option<&str>,
    ) -> Result<Self, String> {
        if webcams.is_empty() || webcams.len() > MOST_CAMS {
            return Err(format!("one to {MOST_CAMS} cameras"));
        }
        let mut webcams = webcams
            .into_iter()
            .map(check_box)
            .collect::<Result<Vec<_>, _>>()?;
        webcams.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let channel = match channel {
            None => None,
            Some(c) => {
                let c = c.trim().trim_start_matches('@').to_lowercase();
                if c.is_empty()
                    || c.len() > 25
                    || !c.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(format!("\"{c}\" isn't a Twitch channel name"));
                }
                Some(c)
            }
        };
        Ok(Self {
            webcams,
            channel,
            follow: follow
                .filter(|f| !f.trim().is_empty())
                .unwrap_or("Rejoins-nous sur Twitch")
                .to_owned(),
        })
    }

    /// Each camera's width on top: the frame's width shared, even numbers for ffmpeg.
    fn tile(&self, layout: &Layout) -> u32 {
        layout.width / self.webcams.len() as u32 / 2 * 2
    }

    /// The cameras' band on top: as tall as the tallest keeps its shape in a 16:9 video at
    /// its share of the width, between a quarter and a half of the frame.
    pub fn cam_height(&self, layout: &Layout) -> u32 {
        let tile = f64::from(self.tile(layout));
        let tall = self
            .webcams
            .iter()
            .map(|[_, _, w, h]| tile * (h * 9.0) / (w * 16.0))
            .fold(0.0, f64::max);
        (tall.clamp(
            f64::from(layout.height) / 4.0,
            f64::from(layout.height) / 2.0,
        ) as u32)
            / 2
            * 2
    }
}

/// Full screen: how tall the game is, from the top. What is under it is where TikTok writes the
/// account's name and the description: only the blur goes there, and four tenths of the
/// picture's width show rather than three.
const FULL_GAME: u32 = 1560;
/// Full screen: the captions' height from the bottom, low on the game.
const FULL_CAPTIONS: u32 = 450;
/// Full screen: where the title starts, under TikTok's own tabs.
const FULL_TITLE: u32 = 250;
/// Full screen: how long the title stays. Read twice, then the picture is free.
pub const TITLE_STAYS: f64 = 3.4;

/// Under this, TikTok writes the account's name and the description over the video.
const CLEAR_BOTTOM: u32 = 420;

/// How long the sound fades out at the clip's end: it ends, rather than stops.
const FADE_OUT: f64 = 0.45;

/// The parts played back to back into [vc][ac], the sound fading out at their end.
pub fn joined(segments: &[Segment]) -> String {
    let length: f64 = segments.iter().map(Segment::len).sum();
    format!(
        "concat=n={}:v=1:a=1[vc][acj];[acj]afade=t=out:st={:.2}:d={FADE_OUT}[ac];",
        segments.len(),
        (length - FADE_OUT).max(0.0)
    )
}

/// How long the card to follow the channel stays at the end, after the clip itself.
/// Short: one viewer in fifty was still there at 2 s, and it counts in the watch rate.
pub const END_CARD: f64 = 1.3;

#[derive(Debug, Clone)]
pub struct Layout {
    pub width: u32,
    pub height: u32,
    pub hook_size: u32,
    pub hook_line: u32,
    /// Characters per hook line before it wraps.
    pub hook_wrap: usize,
    pub caption_size: u32,
    /// Words on screen at once.
    pub caption_words: usize,
    /// The word being said, in ASS colour (&HBBGGRR&): yellow.
    pub highlight: String,
    pub uppercase: bool,
    /// How much taller than a full-width 16:9 band the gameplay is, its sides cut. At 1.0 it
    /// filled under a third of a phone screen, and most viewers of a real page left in the
    /// first two seconds; the action sits in the middle of the picture, the sides can go. At
    /// 1.4 it still left more of the screen to the blur than to the game.
    pub zoom: f64,
    /// The game fills the whole screen, a third of its width showing, and the title leaves
    /// after a few seconds. Over 70 clips of a real page, 69 lost their viewers in the first
    /// two seconds, all with the same blurred band and fixed title.
    pub full: bool,
    /// The cameras on top (a stream, a duel between creators).
    pub stream: Option<Stream>,
    /// A look drawn by hand: wins over `stream` and the usual look.
    pub template: Option<crate::template::Template>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            width: 1080,
            height: 1920,
            hook_size: 62,
            hook_line: 96,
            hook_wrap: 24,
            caption_size: 76,
            caption_words: 3,
            highlight: "&H0AD6FF&".into(),
            uppercase: true,
            zoom: 1.75,
            full: false,
            stream: None,
            template: None,
        }
    }
}

impl Layout {
    /// Height of the gameplay band: 16:9 at full width, times the zoom.
    fn band(&self) -> u32 {
        let band = (f64::from(self.width) * 9.0 / 16.0 * self.zoom.max(1.0)) as u32;
        band.min(self.height) / 2 * 2
    }

    /// The usual look made full screen: the title is there for a few seconds only, and bigger.
    pub fn staged(mut self) -> Self {
        self.full = true;
        self.hook_size = 78;
        self.hook_line = 118;
        self.hook_wrap = 20;
        self.caption_size = 84;
        self
    }

    /// Full screen: cameras and hand-drawn looks have their own places.
    pub fn is_full(&self) -> bool {
        self.full && self.stream.is_none() && self.template.is_none()
    }

    fn band_top(&self) -> u32 {
        (self.height - self.band()) / 2
    }

    /// Captions sit under the gameplay; on a stream's clip, low on the game under the webcam;
    /// with a template, where it puts them.
    fn caption_margin(&self) -> u32 {
        if let Some(t) = &self.template {
            return t.caption_margin(self);
        }
        if self.stream.is_some() {
            return 330;
        }
        if self.is_full() {
            return FULL_CAPTIONS;
        }
        (self.height - (self.band_top() + self.band()))
            .saturating_sub(260)
            .max(CLEAR_BOTTOM)
    }
}

/// For a path inside an ffmpeg filter argument.
pub fn escape_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'")
}

/// Whether the hook's font can draw it: it has no emoji, which would show as empty boxes.
fn drawable(c: char) -> bool {
    !matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x200D | 0xE0000..=0xE007F)
}

/// The hook cut into lines that fit, never leaving a number or a French "?" alone on one.
/// Emoji are left out: the font has none.
pub fn hook_lines(hook: &str, layout: &Layout) -> Vec<String> {
    let kept: String = hook.chars().filter(|c| drawable(*c)).collect();
    let mut text = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    for (from, to) in [
        (" ?", "\u{a0}?"),
        (" !", "\u{a0}!"),
        (" :", "\u{a0}:"),
        (" ;", "\u{a0};"),
    ] {
        text = text.replace(from, to);
    }
    // "GTA 6": the number stays with its name
    let words: Vec<&str> = text.split(' ').collect();
    let mut glued: Vec<String> = Vec::new();
    for w in words {
        let head = w.split('\u{a0}').next().unwrap_or(w);
        let short_number =
            !head.is_empty() && head.len() <= 2 && head.chars().all(|c| c.is_ascii_digit());
        match glued.last_mut() {
            Some(prev) if short_number => {
                prev.push('\u{a0}');
                prev.push_str(w);
            }
            _ => glued.push(w.to_owned()),
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for w in glued {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + w.chars().count() <= layout.hook_wrap => {
                line.push(' ');
                line.push_str(&w);
            }
            _ => lines.push(w),
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

pub fn ass_time(t: f64) -> String {
    let t = t.max(0.0);
    let cs = (t * 100.0).round() as u64;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

/// One ASS event per word: the line grows as each word is said, the current one in colour,
/// and goes as soon as the voice stops. Times are in the clip (parts back to back).
pub fn captions(words: &[Word], segments: &[Segment], layout: &Layout) -> Vec<String> {
    captions_of(caption_steps(words, segments, layout), layout)
}

/// The ASS events of caption steps.
pub fn captions_of(steps: Vec<Step>, layout: &Layout) -> Vec<String> {
    steps
        .into_iter()
        .map(|s| {
            let mut said = s.words;
            // another voice than the main one: its whole line in cyan, pink or green, the word
            // being said too, so who speaks shows at a glance
            let other = s
                .voice
                .filter(|&v| v > 0)
                .map(|v| ["&HFFF06C&", "&HD88AFF&", "&H7AFF8C&"][(v - 1) % 3]);
            if other.is_none()
                && let Some(last) = said.last_mut()
            {
                *last = format!("{{\\c{}}}{last}", layout.highlight);
            }
            if let Some(tint) = other
                && let Some(first) = said.first_mut()
            {
                *first = format!("{{\\c{tint}}}{first}");
            }
            // each line pops in, as OpusClip's bounce does: the eye follows the words
            format!(
                "Dialogue: 0,{},{},Cap,,0,0,0,,{{\\fscx82\\fscy82\\t(0,90,\\fscx100\\fscy100)}}{}",
                ass_time(s.t0),
                ass_time(s.t1),
                said.join(" ")
            )
        })
        .collect()
}

/// The words on screen from `t0` to `t1` (clip time), ready for ASS: the last is being said.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub t0: f64,
    pub t1: f64,
    pub words: Vec<String>,
    /// Who says them: the voices ranked by how much they speak in the clip, 0 the most. None
    /// when the transcriber doesn't tell voices apart.
    pub voice: Option<usize>,
}

pub fn caption_steps(words: &[Word], segments: &[Segment], layout: &Layout) -> Vec<Step> {
    // the voices of the clip, the one who speaks most first
    let mut voices: Vec<(&str, usize)> = Vec::new();
    for w in words.iter().filter(|w| {
        segments
            .iter()
            .any(|s| w.s >= s.start - 0.05 && w.e <= s.end + 0.05)
    }) {
        if let Some(v) = w.speaker.as_deref() {
            match voices.iter_mut().find(|x| x.0 == v) {
                Some(x) => x.1 += 1,
                None => voices.push((v, 1)),
            }
        }
    }
    voices.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let voice_of = |w: &Word| {
        let v = w.speaker.as_deref()?;
        voices.iter().position(|x| x.0 == v)
    };
    let mut steps = Vec::new();
    let mut offset = 0.0;
    for seg in segments {
        let ws: Vec<&Word> = words
            .iter()
            .filter(|w| {
                // a transcript holds the last word over the silence: it was said all the same
                w.s >= seg.start - 0.05 && (w.e <= seg.end + 0.05 || seg.end - w.s >= 0.25)
            })
            .collect();
        let mut chunks: Vec<Vec<&Word>> = Vec::new();
        let mut cur: Vec<&Word> = Vec::new();
        for w in ws {
            if let (Some(first), Some(last)) = (cur.first(), cur.last())
                && (cur.len() >= layout.caption_words
                    || w.s - last.e > 0.35
                    || w.e - first.s > 1.3
                    || w.speaker != last.speaker)
            {
                chunks.push(std::mem::take(&mut cur));
            }
            cur.push(w);
            if w.w.ends_with(['.', '!', '?', ',']) {
                chunks.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            chunks.push(cur);
        }
        for (k, chunk) in chunks.iter().enumerate() {
            let next = chunks.get(k + 1).map_or(seg.end, |c| c[0].s);
            let stop = (chunk[chunk.len() - 1].e + 0.12).min(next);
            for (i, w) in chunk.iter().enumerate() {
                let t0 = w.s.max(seg.start);
                let t1 = chunk.get(i + 1).map_or(stop, |n| n.s).min(seg.end);
                if t1 <= t0 {
                    continue;
                }
                let said: Vec<String> = chunk[..=i]
                    .iter()
                    .map(|x| {
                        let t = ass_escape(&x.w);
                        if layout.uppercase {
                            t.to_uppercase()
                        } else {
                            t
                        }
                    })
                    .collect();
                steps.push(Step {
                    t0: t0 - seg.start + offset,
                    t1: t1 - seg.start + offset,
                    words: said,
                    voice: voice_of(chunk[0]),
                });
            }
        }
        offset += seg.len();
    }
    steps
}

/// The clip's punch line, in clip time: shown big from `at` to `until`.
#[derive(Debug, Clone, PartialEq)]
pub struct PunchShown {
    pub at: f64,
    pub until: f64,
    pub text: String,
}

impl PunchShown {
    /// `text` said at `at` (clip time): on screen while it is said, a beat longer to be read.
    pub fn new(at: f64, text: &str) -> Self {
        let words = text.split_whitespace().count() as f64;
        Self {
            at,
            until: at + (0.8 + 0.38 * words).clamp(1.4, 2.8),
            text: text.to_owned(),
        }
    }

    /// Captions said meanwhile would only repeat it, under it.
    pub fn hides(&self, s: &Step) -> bool {
        s.t0 < self.until && s.t1 > self.at
    }
}

/// The punch line as an ASS event in `style`: big, yellow, a thick black edge, popping in over
/// the game, middle of the screen (where the eyes already are, between the webcam and the
/// captions), a line every 14 characters or so.
pub fn punch_event(p: &PunchShown, layout: &Layout, style: &str) -> String {
    let text = if layout.uppercase {
        p.text.to_uppercase()
    } else {
        p.text.clone()
    };
    let mut lines: Vec<String> = Vec::new();
    for w in ass_escape(&text).split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= 14 => {
                l.push(' ');
                l.push_str(w);
            }
            _ => lines.push(w.to_owned()),
        }
    }
    let x = layout.width / 2;
    let y = if layout.stream.is_some() || layout.template.is_some() {
        layout.height * 58 / 100
    } else if layout.is_full() {
        // over the action, not on it: a third-person game has its hero in the lower half
        layout.height * 33 / 100
    } else {
        layout.band_top() + layout.band() / 2
    };
    let size = layout.caption_size * 13 / 10;
    format!(
        "Dialogue: 1,{},{},{style},,0,0,0,,{{\\an5\\pos({x},{y})\\fs{size}\\b1\\bord9\\shad0\\1c&H4DE1FF&\\3c&H000000&\\frz-3\\fscx55\\fscy55\\t(0,140,\\fscx112\\fscy112)\\t(140,240,\\fscx100\\fscy100)\\fad(40,180)}}{}",
        ass_time(p.at),
        ass_time(p.until),
        lines.join("\\N"),
    )
}

/// A comment on the picture: black on a yellow sticker, a little askew, two lines at most.
pub fn note_event(n: &crate::stage::Shown, layout: &Layout, askew: i32) -> String {
    let mut lines: Vec<String> = Vec::new();
    for w in ass_escape(&n.text).split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= 19 => {
                l.push(' ');
                l.push_str(w);
            }
            _ => lines.push(w.to_owned()),
        }
    }
    format!(
        "Dialogue: 2,{},{},Note,,0,0,0,,{{\\an5\\pos({x},{y})\\frz{askew}\\fscx60\\fscy60\\t(0,110,\\fscx106\\fscy106)\\t(110,190,\\fscx100\\fscy100)\\fad(20,120)}}{}",
        ass_time(n.from),
        ass_time(n.to),
        lines.join("\\N"),
        x = layout.width / 2,
        y = layout.height * 21 / 100,
    )
}

/// "REPLAY" or "x4" in the corner while time is bent.
pub fn tag_event(n: &crate::stage::Shown, layout: &Layout) -> String {
    format!(
        "Dialogue: 2,{},{},Tag,,0,0,0,,{{\\an4\\pos(70,{y})\\fad(60,60)}}{}",
        ass_time(n.from),
        ass_time(n.to),
        ass_escape(&n.text),
        y = layout.height * 11 / 100,
    )
}

/// Red, for the words that carry the clip.
pub const KEYWORD: &str = "&H4040FF&";

/// A caption step with the clip's keywords in red wherever they show.
pub fn keywords_in(mut s: Step, keywords: &[String]) -> Step {
    if keywords.is_empty() {
        return s;
    }
    let wanted: Vec<String> = keywords.iter().map(|k| crate::words::plain(k)).collect();
    for w in &mut s.words {
        if wanted.contains(&crate::words::plain(w)) {
            *w = format!("{{\\c{KEYWORD}}}{w}{{\\c}}");
        }
    }
    s
}

/// The first style an ASS file defines, for a line added to it.
pub fn first_style(ass: &str) -> Option<&str> {
    ass.lines()
        .find_map(|l| l.strip_prefix("Style: "))
        .and_then(|l| l.split(',').next())
}

fn ass_escape(text: &str) -> String {
    text.replace(['{', '}'], "").replace('\\', "")
}

pub fn ass_file(events: &[String], layout: &Layout) -> String {
    format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Cap,{FONT_FAMILY},{size},&H00FFFFFF,&H00FFFFFF,&H00000000,&H64000000,0,0,0,0,100,100,1,0,1,6,2,2,60,60,{margin},1\n\
         Style: Note,{FONT_FAMILY},92,&H00101010,&H00101010,&H0042DCFF,&H0042DCFF,1,0,0,0,100,100,0,0,3,16,0,5,60,60,0,1\n\
         Style: Tag,{FONT_FAMILY},80,&H00FFFFFF,&H00FFFFFF,&H002A2AE0,&H002A2AE0,1,0,0,0,100,100,1,0,3,12,0,4,60,60,0,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{events}\n",
        w = layout.width,
        h = layout.height,
        size = layout.caption_size,
        margin = layout.caption_margin(),
        events = events.join("\n"),
    )
}

/// One input per part, joined with tiny audio fades so cuts don't click, ready for `concat`.
pub fn parts(g: &mut String, segments: &[Segment]) {
    for (k, s) in segments.iter().enumerate() {
        g.push_str(&format!(
            "[{k}:v]setpts=PTS-STARTPTS,fps=30[v{k}];[{k}:a]aresample=48000,asetpts=PTS-STARTPTS,afade=t=in:d=0.05,afade=t=out:st={:.2}:d=0.08[a{k}];",
            (s.len() - 0.08).max(0.0)
        ));
    }
    for k in 0..segments.len() {
        g.push_str(&format!("[v{k}][a{k}]"));
    }
}

/// The text files a stream's clip draws: the channel's address, the end card's line.
pub struct StreamTexts<'a> {
    pub address: &'a Path,
    pub follow: &'a Path,
}

/// The whole filter graph: one input per part, joined with tiny audio fades so cuts don't
/// click, then the 9:16 frame, the hook, the captions, and loudness at -14 LUFS.
pub fn filtergraph(
    segments: &[Segment],
    hook_files: &[impl AsRef<Path>],
    subtitles: Option<&Path>,
    font: &Path,
    layout: &Layout,
    stream_texts: Option<&StreamTexts>,
    moves: &Moves,
) -> String {
    let (w, h) = (layout.width, layout.height);
    let (band, top) = (layout.band(), layout.band_top());
    let mut g = String::new();
    parts(&mut g, segments);
    if let Some(st) = &layout.stream {
        stream_graph(
            &mut g,
            segments,
            hook_files,
            subtitles,
            font,
            layout,
            st,
            stream_texts,
            moves,
        );
        return g;
    }
    g.push_str(&joined(segments));
    let full = layout.is_full();
    if full {
        full_picture(&mut g, layout, moves);
    } else {
        g.push_str(&format!(
        "[vc]{lift}split=2[bgsrc][fgsrc];\
         [bgsrc]scale={q}:{qh}:force_original_aspect_ratio=increase,crop={q}:{qh},boxblur=8:2,eq=brightness=-0.12,scale={w}:{h}[bg];\
         [fgsrc]scale={zw}:{band}:force_original_aspect_ratio=increase,crop={w}:{band}{aim}{push}[fg];\
         [bg][fg]overlay=0:{top}{shake}",
        lift = lift(moves),
        aim = aim(moves.aim),
        push = push(moves, w, band),
        shake = shake(moves, w, h),
        q = w / 4,
        qh = h / 4,
        zw = ((f64::from(w) * layout.zoom.max(1.0)) as u32) / 2 * 2,
    ));
    }
    let fonts_dir = escape_path(font.parent().unwrap_or(Path::new(".")));
    let font = escape_path(font);
    let lines = hook_files.len() as u32;
    let hook_top = if full {
        FULL_TITLE
    } else {
        top.saturating_sub(70 + lines * layout.hook_line)
    };
    let stays = if full {
        format!(":enable='lt(t,{TITLE_STAYS})'")
    } else {
        String::new()
    };
    for (i, f) in hook_files.iter().enumerate() {
        g.push_str(&format!(
            ",drawtext=fontfile='{font}':textfile='{}':fontsize={}:fontcolor=black:box=1:boxcolor=white:boxborderw=18:x=(w-text_w)/2:y={}{stays}",
            escape_path(f.as_ref()),
            layout.hook_size,
            hook_top + i as u32 * layout.hook_line
        ));
    }
    if let Some(ass) = subtitles {
        g.push_str(&format!(
            ",subtitles='{}':fontsdir='{fonts_dir}'",
            escape_path(ass)
        ));
    }
    g.push_str(",fps=30,format=yuv420p[v];");
    mix(&mut g, moves, 0.0);
    g
}

/// How much taller than a full-width band a wide shot is: most of the picture's width shows.
const WIDE_ZOOM: f64 = 1.25;

/// The game over the whole screen, the slice following its subject; where the stage goes wide,
/// the usual band over its own blur instead.
fn full_picture(g: &mut String, layout: &Layout, moves: &Moves) {
    let (w, h) = (layout.width, layout.height);
    let band = ((f64::from(w) * 9.0 / 16.0 * WIDE_ZOOM) as u32) / 2 * 2;
    let top = (h - band) / 2;
    let wide: Vec<String> = moves
        .stage
        .wide
        .iter()
        .map(|(a, b)| format!("between(t,{a:.2},{b:.2})"))
        .collect();
    let game = FULL_GAME * h / 1920 / 2 * 2;
    let slice = format!(
        "scale=-2:{game}:flags=lanczos,crop={w}:{game}{}{}",
        aim(moves.aim),
        push(moves, w, game)
    );
    let blur = format!(
        "scale={q}:{qh}:force_original_aspect_ratio=increase,crop={q}:{qh},boxblur=8:2,eq=brightness=-0.12,scale={w}:{h}",
        q = w / 4,
        qh = h / 4,
    );
    if wide.is_empty() {
        g.push_str(&format!(
            "[vc]{}split=2[bgsrc][fullsrc];[bgsrc]{blur}[bg];[fullsrc]{slice}[full];[bg][full]overlay=0:0{}",
            lift(moves),
            shake(moves, w, h)
        ));
        return;
    }
    g.push_str(&format!(
        "[vc]{lift}split=3[bgsrc][fgsrc][fullsrc];\
         [bgsrc]{blur}[bg];\
         [fgsrc]scale={zw}:{band}:force_original_aspect_ratio=increase,crop={w}:{band}[fg];\
         [bg][fg]overlay=0:{top}[band];\
         [fullsrc]{slice}[full];\
         [band][full]overlay=0:0:enable='not({on})'{shake}",
        lift = lift(moves),
        zw = ((f64::from(w) * WIDE_ZOOM) as u32) / 2 * 2,
        on = wide.join("+"),
        shake = shake(moves, w, h),
    ));
}

/// The slice's left edge following the subject: its place drawn between the looks, kept
/// inside the picture.
fn aim(points: &[(f64, f64)]) -> String {
    let Some(&(t0, x0)) = points.first() else {
        return String::new();
    };
    let &(tn, xn) = points.last().unwrap_or(&(t0, x0));
    let mut terms = vec![
        format!("lt(t,{t0:.2})*{x0:.3}"),
        format!("gte(t,{tn:.2})*{xn:.3}"),
    ];
    for w in points.windows(2) {
        let ((a, xa), (b, xb)) = (w[0], w[1]);
        if b - a < 0.01 {
            continue;
        }
        terms.push(format!(
            "gte(t,{a:.2})*lt(t,{b:.2})*({xa:.3}+({d:.3})*(t-{a:.2})/{l:.2})",
            d = xb - xa,
            l = b - a
        ));
    }
    format!(":x='clip(({})*iw-ow/2,0,iw-ow)'", terms.join("+"))
}

/// The edit's moves for a clip: its beats (from the LLM, and the reactions seen on the
/// webcam) and the montage around them.
#[derive(Debug, Clone, Copy)]
pub struct Moves<'a> {
    pub beats: &'a [crate::template::Beat],
    pub montage: &'a crate::edit::Montage,
    /// Where the subject is across the frame along the clip (clip time, 0 left to 1 right):
    /// the slice follows it. Empty: the middle.
    pub aim: &'a [(f64, f64)],
    /// The comments, and where a full-screen clip goes wide.
    pub stage: &'a crate::stage::Stage,
}

static NO_STAGE: crate::stage::Stage = crate::stage::Stage {
    notes: Vec::new(),
    tags: Vec::new(),
    wide: Vec::new(),
    looks: Vec::new(),
};

static NO_MONTAGE: crate::edit::Montage = crate::edit::Montage {
    punch_ins: Vec::new(),
    sounds: Vec::new(),
    lift: false,
};

impl Default for Moves<'_> {
    fn default() -> Self {
        Moves {
            beats: &[],
            montage: &NO_MONTAGE,
            aim: &[],
            stage: &NO_STAGE,
        }
    }
}

/// How much closer the frame gets over a push in on a peak.
const PUSH: f64 = 0.22;
/// How long the push takes to get there.
const PUSH_IN: f64 = 0.6;

/// How close the picture is at `t`, as an ffmpeg expression: 1 plus each punch in (a cut
/// closer) and each push in on a peak (slow, then back wide on the next cut). None: never moves.
pub fn closeness(moves: &Moves) -> Option<String> {
    let mut terms: Vec<String> = moves
        .montage
        .punch_ins
        .iter()
        .map(|(a, b)| {
            format!(
                "{:.3}*between(t,{a:.2},{b:.2})",
                crate::edit::PUNCH_IN - 1.0
            )
        })
        .collect();
    for b in moves.beats.iter().filter(|b| b.kind == "zoom").take(3) {
        terms.push(format!(
            "between(t,{a:.2},{e:.2})*{PUSH}*min(1,(t-{a:.2})/{PUSH_IN})",
            a = b.from,
            e = b.to
        ));
    }
    (!terms.is_empty()).then(|| format!("(1+{})", terms.join("+")))
}

/// The moves on a picture `w`×`h` already in place: scaled by `closeness` every frame and
/// cut back to its size around the middle. Not zoompan: it ignores the timestamps it is given.
pub(crate) fn push(moves: &Moves, w: u32, h: u32) -> String {
    let Some(z) = closeness(moves) else {
        return String::new();
    };
    let sw = format!("trunc({w}*{z}/2)*2");
    let sh = format!("trunc({h}*{z}/2)*2");
    format!(",scale=w='{sw}':h='{sh}':eval=frame,crop={w}:{h}:x='({sw}-{w})/2':y='({sh}-{h})/2'")
}

/// How much closer the camera goes on a reaction.
const FACE_PUSH: f64 = 0.35;

/// The camera on top pushing in on the face during a reaction (the LLM's "face" or "cam", or
/// where the webcam moved most), quickly, and back on the next frame after it.
fn face_push(moves: &Moves, w: u32, h: u32) -> String {
    let terms: Vec<String> = moves
        .beats
        .iter()
        .filter(|b| b.kind == "face" || b.kind == "cam")
        .take(3)
        .map(|b| {
            format!(
                "between(t,{a:.2},{e:.2})*{FACE_PUSH}*min(1,(t-{a:.2})/0.25)",
                a = b.from,
                e = b.to
            )
        })
        .collect();
    if terms.is_empty() {
        return String::new();
    }
    let z = format!("(1+{})", terms.join("+"));
    let sw = format!("trunc({w}*{z}/2)*2");
    let sh = format!("trunc({h}*{z}/2)*2");
    // up a little from the middle: a face sits in the upper half of a webcam
    format!(",scale=w='{sw}':h='{sh}':eval=frame,crop={w}:{h}:x='({sw}-{w})/2':y='({sh}-{h})*0.4'")
}

/// The game brightened when it is too dark to see on a phone.
pub(crate) fn lift(moves: &Moves) -> &'static str {
    if moves.montage.lift {
        "eq=gamma=1.45:brightness=0.03:saturation=1.1,"
    } else {
        ""
    }
}

/// On a jump scare: the picture shakes for a moment and flashes.
fn shake(moves: &Moves, w: u32, h: u32) -> String {
    let scares: Vec<&crate::template::Beat> =
        moves.beats.iter().filter(|b| b.kind == "scare").collect();
    if scares.is_empty() {
        return String::new();
    }
    let on = scares
        .iter()
        .map(|b| format!("between(t,{:.2},{:.2})", b.from, b.to))
        .collect::<Vec<_>>()
        .join("+");
    let mut s = format!(
        ",crop=w=iw-36:h=ih-36:x='18+if({on},16*sin(t*97),0)':y='18+if({on},16*cos(t*83),0)',scale={w}:{h}"
    );
    for b in &scares {
        s.push_str(&format!(
            ",drawbox=x=0:y=0:w=iw:h=ih:color=white@0.6:t=fill:enable='between(t,{:.2},{:.2})'",
            b.from,
            b.from + 0.1
        ));
    }
    s
}

/// The sound: the clip's own (padded under an end card `pad` long), the edit's sounds mixed
/// under it, loudness at -14 LUFS, into [aout].
pub(crate) fn mix(g: &mut String, moves: &Moves, pad: f64) {
    let pad = if pad > 0.0 {
        format!("apad=pad_dur={pad},")
    } else {
        String::new()
    };
    let sounds = &moves.montage.sounds;
    if sounds.is_empty() {
        g.push_str(&format!(
            "[ac]{pad}loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,asetpts=N/SR/TB[aout]"
        ));
        return;
    }
    // the voice brought to its level first, the sounds at theirs over it (a kit's levels are
    // set against a voice at about -16 LUFS: 2 dB more here), and a limiter so a hit never
    // clips; a loudness pass after the mix would push the voice down under the hits' peaks
    let mut ins = String::new();
    for (i, s) in sounds.iter().enumerate() {
        let ms = (s.start * 1000.0).round() as u64;
        g.push_str(&format!(
            "amovie='{}',aresample=48000,aformat=channel_layouts=stereo,volume={:.1}dB,adelay={ms}:all=1[sx{i}];",
            escape_path(&s.file),
            s.gain + 2.0
        ));
        ins.push_str(&format!("[sx{i}]"));
    }
    g.push_str(&format!(
        "[ac]{pad}loudnorm=I=-14:TP=-1.5:LRA=11,aresample=48000,aformat=channel_layouts=stereo[main];\
         [main]{ins}amix=inputs={}:duration=first:normalize=0,alimiter=limit=0.84:level=false,\
         aresample=48000,asetpts=N/SR/TB[aout]",
        sounds.len() + 1
    ));
}

/// A stream's clip: the webcam on top, the game under it, the hook where they meet, the
/// channel's address sliding in for the first seconds, and a card to follow it at the end.
#[allow(clippy::too_many_arguments)]
fn stream_graph(
    g: &mut String,
    segments: &[Segment],
    hook_files: &[impl AsRef<Path>],
    subtitles: Option<&Path>,
    font: &Path,
    layout: &Layout,
    st: &Stream,
    texts: Option<&StreamTexts>,
    moves: &Moves,
) {
    let (w, h) = (layout.width, layout.height);
    let cam = st.cam_height(layout);
    let game = h - cam;
    let n = st.webcams.len();
    let tile = st.tile(layout);
    let length: f64 = segments.iter().map(Segment::len).sum();
    g.push_str(&joined(segments));
    g.push_str(&format!("[vc]split={}", n + 1));
    for i in 0..n {
        g.push_str(&format!("[c{i}src]"));
    }
    g.push_str("[gamesrc0];");
    g.push_str(&format!("[gamesrc0]{}null[gamesrc];", lift(moves)));
    for (i, [cx, cy, cw, ch]) in st.webcams.iter().enumerate() {
        // the last one takes what the even widths left over
        let tw = if i + 1 == n {
            w - tile * (n as u32 - 1)
        } else {
            tile
        };
        g.push_str(&format!(
            "[c{i}src]crop=iw*{cw:.4}:ih*{ch:.4}:iw*{cx:.4}:ih*{cy:.4},scale={tw}:{cam}:force_original_aspect_ratio=increase,crop={tw}:{cam}[c{i}];"
        ));
    }
    // a reaction: the camera pushes in on the face where it already is, never a second copy
    // of it over the game
    let react = face_push(moves, w, cam);
    if n == 1 {
        g.push_str(&format!("[c0]null{react}[cam];"));
    } else {
        for i in 0..n {
            g.push_str(&format!("[c{i}]"));
        }
        g.push_str(&format!("hstack=inputs={n}{react}[cam];"));
    }
    // the cameras are already on top: blurred out of the game below, never twice the face
    let mut src = "gamesrc".to_owned();
    for (i, [cx, cy, cw, ch]) in st.webcams.iter().enumerate() {
        g.push_str(&format!(
            "[{src}]split[gk{i}][gb{i}];[gb{i}]crop=iw*{cw:.4}:ih*{ch:.4}:iw*{cx:.4}:ih*{cy:.4},boxblur=24:2[gbl{i}];\
             [gk{i}][gbl{i}]overlay=W*{cx:.4}:H*{cy:.4}[gm{i}];"
        ));
        src = format!("gm{i}");
    }
    g.push_str(&format!(
        "[{src}]scale=-2:{game}:force_original_aspect_ratio=increase,crop={w}:{game}{push}[game];\
         [cam][game]vstack=inputs=2",
        push = push(moves, w, game),
    ));
    g.push_str(&shake(moves, w, h));
    let fonts_dir = escape_path(font.parent().unwrap_or(Path::new(".")));
    let font = escape_path(font);
    let lines = hook_files.len() as u32;
    let hook_top = (cam + 20)
        .saturating_sub(lines * layout.hook_line / 2 + 40)
        .max(40);
    for (i, f) in hook_files.iter().enumerate() {
        g.push_str(&format!(
            ",drawtext=fontfile='{font}':textfile='{}':fontsize={}:fontcolor=black:box=1:boxcolor=white:boxborderw=18:x=(w-text_w)/2:y={}",
            escape_path(f.as_ref()),
            layout.hook_size,
            hook_top + i as u32 * layout.hook_line
        ));
    }
    if let Some(ass) = subtitles {
        g.push_str(&format!(
            ",subtitles='{}':fontsdir='{fonts_dir}'",
            escape_path(ass)
        ));
    }
    let Some(texts) = texts.filter(|_| st.channel.is_some()) else {
        g.push_str(",fps=30,format=yuv420p[v];");
        mix(g, moves, 0.0);
        return;
    };
    // the channel slides in under the webcam, stays, and fades out: no face, no picture
    let address = escape_path(texts.address);
    g.push_str(&format!(
        ",drawtext=fontfile='{font}':textfile='{address}':fontsize=46:fontcolor=white:box=1:boxcolor=0x9146FF:boxborderw=16:\
         x='if(lt(t,0.35),-text_w+(text_w+48)*t/0.35,48)':y={}:alpha='if(lt(t,2.4),1,max(0,(2.9-t)/0.5))':enable='lt(t,2.9)'",
        cam + 40 + lines * layout.hook_line / 2,
    ));
    // the end card, after the clip: its last picture held, darkened, the channel to follow
    let follow = escape_path(texts.follow);
    g.push_str(&format!(
        ",tpad=stop_mode=clone:stop_duration={END_CARD},\
         drawbox=x=0:y=0:w=iw:h=ih:color=black@0.72:t=fill:enable='gte(t,{length:.2})',\
         drawtext=fontfile='{font}':textfile='{follow}':fontsize=70:fontcolor=white:x=(w-text_w)/2:y=h/2-110:enable='gte(t,{length:.2})',\
         drawtext=fontfile='{font}':textfile='{address}':fontsize=60:fontcolor=white:box=1:boxcolor=0x9146FF:boxborderw=20:x=(w-text_w)/2:y=h/2+10:enable='gte(t,{length:.2})'"
    ));
    g.push_str(",fps=30,format=yuv420p[v];");
    mix(g, moves, END_CARD);
}

#[cfg(test)]
mod aim_tests {
    use super::*;

    #[test]
    fn the_slice_follows_the_subject_between_the_looks() {
        assert_eq!(aim(&[]), "");
        let x = aim(&[(0.75, 0.3), (2.25, 0.6)]);
        assert!(
            x.starts_with(":x='clip((lt(t,0.75)*0.300+gte(t,2.25)*0.600+"),
            "{x}"
        );
        assert!(
            x.contains("gte(t,0.75)*lt(t,2.25)*(0.300+(0.300)*(t-0.75)/1.50)"),
            "{x}"
        );
        assert!(x.ends_with(")*iw-ow/2,0,iw-ow)'"), "{x}");
        let moves = Moves {
            aim: &[(0.75, 0.3), (2.25, 0.6)],
            ..Moves::default()
        };
        let g = filtergraph(
            &[Segment {
                start: 0.0,
                end: 3.0,
            }],
            &[] as &[&Path],
            None,
            Path::new("f.ttf"),
            &Layout::default(),
            None,
            &moves,
        );
        assert!(g.contains("crop=1080:1062:x='clip("), "{g}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_punch_line_pops_in_big_and_hides_the_captions_saying_it() {
        let p = PunchShown::new(4.0, "il m'a vu en plein deal");
        assert!((p.until - 6.8).abs() < 1e-9, "at most 2.8 s");
        let e = punch_event(&p, &Layout::default(), "Cap");
        assert!(
            e.starts_with("Dialogue: 1,0:00:04.00,0:00:06.80,Cap,"),
            "{e}"
        );
        assert!(e.ends_with("IL M'A VU EN\\NPLEIN DEAL"), "{e}");
        let step = |t0: f64, t1: f64| Step {
            t0,
            t1,
            words: vec![],
            voice: None,
        };
        assert!(p.hides(&step(5.0, 5.5)));
        assert!(!p.hides(&step(7.5, 8.0)));
        assert_eq!(
            first_style("Style: Plate,Archivo\nStyle: Cap,x"),
            Some("Plate")
        );
        let s = Step {
            t0: 0.0,
            t1: 1.0,
            words: vec!["IL".into(), "VOLE".into(), "300 000€,".into()],
            voice: None,
        };
        let s = keywords_in(s, &["vole".into(), "300".into()]);
        assert_eq!(s.words[1], "{\\c&H4040FF&}VOLE{\\c}");
        assert_eq!(s.words[0], "IL");
    }

    fn w(text: &str, s: f64, e: f64) -> Word {
        Word {
            w: text.into(),
            s,
            e,
            speaker: None,
        }
    }

    #[test]
    fn another_voice_starts_its_own_line_in_its_colour() {
        let said = |t: &str, s: f64, who: &str| Word {
            speaker: Some(who.into()),
            ..w(t, s, s + 0.2)
        };
        let words = vec![
            said("tu", 1.0, "speaker_1"),
            said("vois", 1.25, "speaker_1"),
            said("quoi", 1.5, "speaker_0"),
            said("rien", 1.75, "speaker_1"),
        ];
        let seg = [Segment {
            start: 0.0,
            end: 3.0,
        }];
        let layout = Layout {
            uppercase: false,
            ..Layout::default()
        };
        let steps = caption_steps(&words, &seg, &layout);
        // speaker_1 says most: voice 0; "quoi" is another voice on a line of its own
        let lines: Vec<(Vec<String>, Option<usize>)> =
            steps.iter().map(|s| (s.words.clone(), s.voice)).collect();
        assert_eq!(lines[1], (vec!["tu".into(), "vois".into()], Some(0)));
        assert_eq!(lines[2], (vec!["quoi".into()], Some(1)));
        assert!(
            captions(&words, &seg, &layout)[2]
                .ends_with(",,{\\fscx82\\fscy82\\t(0,90,\\fscx100\\fscy100)}{\\c&HFFF06C&}quoi"),
            "the other voice's line all in cyan, the word being said too"
        );
    }

    #[test]
    fn the_gameplay_is_zoomed_and_its_sides_cut() {
        let layout = Layout::default();
        assert_eq!(layout.band(), 1062);
        let g = filtergraph(
            &[],
            &[] as &[&Path],
            None,
            Path::new("/f/font.ttf"),
            &layout,
            None,
            &Moves::default(),
        );
        assert!(g.contains("scale=1890:1062:force_original_aspect_ratio=increase,crop=1080:1062"));
        let flat = Layout {
            zoom: 1.0,
            ..Layout::default()
        };
        assert_eq!(flat.band(), 606);
    }

    #[test]
    fn emoji_are_left_out_of_the_hook() {
        let lines = hook_lines(
            "Une roquette, trois morts 🚀 d'un coup 😂❤️",
            &Layout::default(),
        );
        assert_eq!(lines.join(" "), "Une roquette, trois morts d'un coup");
        assert_eq!(
            hook_lines("Il survit… 💀", &Layout::default()),
            ["Il survit…"]
        );
    }

    #[test]
    fn hook_wraps_and_keeps_numbers_and_question_marks_attached() {
        let lines = hook_lines(
            "Moto ou vélo depuis le plus haut point de GTA 6 ?",
            &Layout::default(),
        );
        assert_eq!(
            lines,
            vec![
                "Moto ou vélo depuis le",
                "plus haut point de",
                "GTA\u{a0}6\u{a0}?"
            ]
        );
    }

    #[test]
    fn captions_build_up_word_by_word_across_parts() {
        let words = vec![
            w("Salut", 10.0, 10.3),
            w("tous.", 10.35, 10.7),
            w("Boum", 50.0, 50.4),
        ];
        let segs = [
            Segment {
                start: 9.9,
                end: 11.0,
            },
            Segment {
                start: 49.9,
                end: 51.0,
            },
        ];
        let ev = captions(&words, &segs, &Layout::default());
        assert_eq!(ev.len(), 3);
        assert!(
            ev[0].starts_with(
                "Dialogue: 0,0:00:00.10,0:00:00.45,Cap,,0,0,0,,{\\fscx82\\fscy82\\t(0,90,\\fscx100\\fscy100)}{\\c&H0AD6FF&}SALUT"
            ),
            "each line pops in"
        );
        assert!(ev[1].ends_with("SALUT {\\c&H0AD6FF&}TOUS."));
        // the second part starts after the first one's 1.1 s
        assert!(ev[2].starts_with("Dialogue: 0,0:00:01.20,"));
    }

    #[test]
    fn the_montage_moves_the_game_and_mixes_its_sounds_under_the_voice() {
        let montage = crate::edit::Montage {
            punch_ins: vec![(3.0, 6.0)],
            sounds: vec![crate::edit::Placed {
                file: "/k/whoosh.wav".into(),
                start: 2.9,
                gain: -6.0,
            }],
            lift: true,
        };
        let beats = [crate::template::Beat {
            kind: "zoom".into(),
            from: 8.0,
            to: 10.0,
            size: 0.75,
        }];
        let moves = Moves {
            beats: &beats,
            montage: &montage,
            aim: &[],
            stage: &NO_STAGE,
        };
        assert_eq!(
            closeness(&moves).as_deref(),
            Some("(1+0.150*between(t,3.00,6.00)+between(t,8.00,10.00)*0.22*min(1,(t-8.00)/0.6))")
        );
        let segs = [Segment {
            start: 0.0,
            end: 12.0,
        }];
        let g = filtergraph(
            &segs,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/f.ttf"),
            &Layout::default(),
            None,
            &moves,
        );
        assert!(
            g.contains("[vc]eq=gamma=1.45"),
            "a dark game brightened: {g}"
        );
        assert!(g.contains(":eval=frame,crop=1080:1062:x='("), "{g}");
        assert!(
            g.contains("amovie='/k/whoosh.wav',aresample=48000,aformat=channel_layouts=stereo,volume=-4.0dB,adelay=2900:all=1[sx0]"),
            "{g}"
        );
        assert!(g.contains("[main][sx0]amix=inputs=2:duration=first:normalize=0,alimiter"));
        assert!(g.ends_with("[aout]"));
    }

    #[test]
    fn full_screen_the_title_leaves_and_a_wide_shot_shows_the_whole_width() {
        let layout = Layout::default().staged();
        let segs = [Segment {
            start: 0.0,
            end: 20.0,
        }];
        let stage = crate::stage::Stage {
            wide: vec![(5.0, 7.0)],
            ..Default::default()
        };
        let graph = |stage: &crate::stage::Stage| {
            filtergraph(
                &segs,
                &[std::path::PathBuf::from("/w/hook0.txt")],
                None,
                Path::new("/f/font.ttf"),
                &layout,
                None,
                &Moves {
                    stage,
                    ..Moves::default()
                },
            )
        };
        let g = graph(&crate::stage::Stage::default());
        assert!(g.contains("crop=1080:1560"), "{g}");
        assert!(g.contains(":enable='lt(t,3.4)'"), "{g}");
        let g = graph(&stage);
        assert!(g.contains("enable='not(between(t,5.00,7.00))'"), "{g}");
        // cameras on top keep their own places
        let mut cams = Layout::default().staged();
        cams.stream = Some(Stream::new([0.7, 0.0, 0.3, 0.3], "x", None).unwrap());
        assert!(!cams.is_full());
    }

    #[test]
    fn graph_has_one_input_per_part_and_the_hook_lines() {
        let segs = [
            Segment {
                start: 0.0,
                end: 5.0,
            },
            Segment {
                start: 9.0,
                end: 12.0,
            },
        ];
        let g = filtergraph(
            &segs,
            &["/tmp/h0.txt", "/tmp/h1.txt"],
            Some(Path::new("/tmp/c.ass")),
            Path::new("/tmp/f.ttf"),
            &Layout::default(),
            None,
            &Moves::default(),
        );
        assert!(g.contains("[0:v]") && g.contains("[1:a]") && g.contains("concat=n=2"));
        assert_eq!(g.matches("drawtext").count(), 2);
        assert!(g.contains("subtitles='/tmp/c.ass':fontsdir='/tmp'"));
        assert!(g.ends_with("[aout]"));
    }

    #[test]
    fn a_streams_clip_has_the_webcam_on_top_and_a_card_to_follow_at_the_end() {
        assert!(Stream::new([0.7, 0.0, 0.3, 0.3], "skeesox", None).is_ok());
        assert!(
            Stream::new([0.8, 0.0, 0.3, 0.3], "skeesox", None).is_err(),
            "past the edge"
        );
        assert!(Stream::new([0.7, 0.0, 0.3, 0.3], "a b", None).is_err());
        let st = Stream::new([0.7, 0.0, 0.3, 0.3], "@SkeeSox", None).unwrap();
        assert_eq!(
            (st.channel.as_deref(), st.follow.as_str()),
            (Some("skeesox"), "Rejoins-nous sur Twitch")
        );
        let layout = Layout {
            stream: Some(st.clone()),
            ..Layout::default()
        };
        // a 0.3×0.3 box of a 16:9 video is wider than tall: 607 px, within a quarter to a half
        assert_eq!(st.cam_height(&layout), 606);
        let segs = [Segment {
            start: 0.0,
            end: 20.0,
        }];
        let texts = StreamTexts {
            address: Path::new("/tmp/addr.txt"),
            follow: Path::new("/tmp/follow.txt"),
        };
        let g = filtergraph(
            &segs,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/f.ttf"),
            &layout,
            Some(&texts),
            &Moves::default(),
        );
        assert!(
            g.contains("crop=iw*0.3000:ih*0.3000:iw*0.7000:ih*0.0000"),
            "{g}"
        );
        assert!(g.contains("[c0]null[cam];[gamesrc]"), "{g}");
        assert!(g.contains("[cam][game]vstack=inputs=2"));
        assert!(g.contains("scale=-2:1314"), "the game fills the rest: {g}");
        assert!(g.contains("tpad=stop_mode=clone:stop_duration=1.3"));
        assert!(g.contains("enable='gte(t,20.00)'"));
        assert!(g.contains("apad=pad_dur=1.3"));
        assert!(g.ends_with("[aout]"));
    }

    #[test]
    fn two_players_cameras_go_side_by_side_without_a_stream_card() {
        assert!(Stream::cams(vec![], None, None).is_err());
        assert!(Stream::cams(vec![[0.0, 0.0, 0.2, 0.2]; 4], None, None).is_err());
        let st = Stream::cams(
            vec![[0.78, 0.7, 0.2, 0.25], [0.02, 0.7, 0.2, 0.25]],
            None,
            None,
        )
        .unwrap();
        assert_eq!(st.webcams[0][0], 0.02, "left to right");
        let layout = Layout {
            stream: Some(st),
            ..Layout::default()
        };
        let segs = [Segment {
            start: 0.0,
            end: 12.0,
        }];
        let g = filtergraph(
            &segs,
            &["/tmp/h0.txt"],
            None,
            Path::new("/tmp/f.ttf"),
            &layout,
            None,
            &Moves::default(),
        );
        assert!(g.contains("split=3[c0src][c1src][gamesrc0]"), "{g}");
        assert!(g.contains("crop=540:"), "each camera half the width: {g}");
        assert!(g.contains("[c0][c1]hstack=inputs=2[cam]"), "{g}");
        assert!(!g.contains("tpad"), "no end card without a channel");
        assert!(!g.contains("0x9146FF"));
        assert!(g.ends_with("[aout]"));
    }
}
