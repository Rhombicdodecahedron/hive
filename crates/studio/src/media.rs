//! ffmpeg and ffprobe: length, audio for the transcriber, frames to look at, and the clip.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::moment::Segment;
use crate::render::{self, Layout};
use crate::words::{Word, clock};
use crate::{Error, Result};

/// The font hooks and words are written in (Poppins ExtraBold, SIL Open Font License), so a
/// clip looks the same on every computer.
const FONT: &[u8] = include_bytes!("../fonts/Poppins-ExtraBold.ttf");
pub const FONT_FAMILY: &str = "Poppins ExtraBold";

/// The faces a template picks from (`font`: "poppins", "inter", "archivo"), all under the SIL
/// Open Font License, Latin only to keep the binary small: file, family as libass knows it.
const FONTS: [(&str, &str, &[u8]); 4] = [
    ("Poppins-ExtraBold.ttf", FONT_FAMILY, FONT),
    (
        "Inter-ExtraBold.ttf",
        "Inter ExtraBold",
        include_bytes!("../fonts/Inter-ExtraBold.ttf"),
    ),
    (
        "Inter-SemiBold.ttf",
        "Inter SemiBold",
        include_bytes!("../fonts/Inter-SemiBold.ttf"),
    ),
    (
        "ArchivoBlack-Regular.ttf",
        "Archivo Black",
        include_bytes!("../fonts/ArchivoBlack-Regular.ttf"),
    ),
];

/// A template's font name: its file and its family. Anything else: Poppins.
pub fn face(name: &str) -> (&'static str, &'static str) {
    let i = match name {
        "inter" => 1,
        "inter-semibold" => 2,
        "archivo" => 3,
        _ => 0,
    };
    (FONTS[i].0, FONTS[i].1)
}

pub struct Media {
    ffmpeg: String,
    ffprobe: String,
    /// Where temporary files go (audio, frames, subtitles); the font is kept there too.
    work: PathBuf,
}

impl Media {
    pub fn new(work: PathBuf) -> Self {
        Self {
            ffmpeg: std::env::var("HIVE_FFMPEG").unwrap_or_else(|_| "ffmpeg".into()),
            ffprobe: std::env::var("HIVE_FFPROBE").unwrap_or_else(|_| "ffprobe".into()),
            work,
        }
    }

    fn run(&self, tool: &'static str, cmd: &mut Command) -> Result<Output> {
        let out = cmd.output().map_err(|_| Error::Missing(tool))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            return Err(Error::Tool {
                tool,
                message: last.trim().to_owned(),
            });
        }
        Ok(out)
    }

    fn work_dir(&self) -> Result<&Path> {
        fs::create_dir_all(&self.work).map_err(|e| Error::write(&self.work, e))?;
        Ok(&self.work)
    }

    /// A path for a temporary file in the work folder.
    pub fn work_file(&self, name: &str) -> Result<PathBuf> {
        Ok(self.work_dir()?.join(name))
    }

    /// The font files, written once into the work folder; the path of Poppins, the usual one.
    pub fn font(&self) -> Result<PathBuf> {
        let dir = self.work_dir()?.join("fonts");
        for (file, _, bytes) in FONTS {
            let path = dir.join(file);
            if fs::metadata(&path).map(|m| m.len()).ok() != Some(bytes.len() as u64) {
                fs::create_dir_all(&dir).map_err(|e| Error::write(&dir, e))?;
                fs::write(&path, bytes).map_err(|e| Error::write(&path, e))?;
            }
        }
        Ok(dir.join(FONTS[0].0))
    }

    /// Seconds.
    pub fn duration(&self, video: &Path) -> Result<f64> {
        let out = self.run(
            "ffprobe",
            Command::new(&self.ffprobe)
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=duration",
                    "-of",
                    "csv=p=0",
                ])
                .arg(video),
        )?;
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .map_err(|_| Error::read(video, "not a video ffprobe can read"))
    }

    /// Width and height in pixels.
    pub fn size(&self, video: &Path) -> Result<(u32, u32)> {
        let out = self.run(
            "ffprobe",
            Command::new(&self.ffprobe)
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=width,height",
                    "-of",
                    "csv=p=0",
                ])
                .arg(video),
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut n = text.trim().split(',').map(|v| v.trim().parse::<u32>());
        match (n.next(), n.next()) {
            (Some(Ok(w)), Some(Ok(h))) if w > 0 && h > 0 => Ok((w, h)),
            _ => Err(Error::read(video, "a video without a picture size")),
        }
    }

    /// 16 kHz mono WAV, what transcribers want.
    pub fn audio(&self, video: &Path) -> Result<PathBuf> {
        let out = self.work_dir()?.join("audio.wav");
        self.run(
            "ffmpeg",
            Command::new(&self.ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(video)
                .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
                .arg(&out),
        )?;
        Ok(out)
    }

    /// The same, of `start` to `end` only (seconds).
    pub fn audio_part(&self, video: &Path, start: f64, end: f64) -> Result<PathBuf> {
        let out = self.work_dir()?.join("part.wav");
        self.run(
            "ffmpeg",
            Command::new(&self.ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-y"])
                .args([
                    "-ss",
                    &format!("{start:.3}"),
                    "-to",
                    &format!("{end:.3}"),
                    "-i",
                ])
                .arg(video)
                .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
                .arg(&out),
        )?;
        Ok(out)
    }

    /// Parts of the sound (start, end in the source) one after the other in one file, so that a
    /// transcriber hears them together and names the voices the same way throughout.
    pub fn audio_parts(&self, video: &Path, parts: &[(f64, f64)]) -> Result<PathBuf> {
        let out = self.work_dir()?.join("parts.wav");
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        for (a, b) in parts {
            cmd.args(["-ss", &format!("{a:.3}"), "-to", &format!("{b:.3}"), "-i"])
                .arg(video);
        }
        let inputs: String = (0..parts.len()).map(|i| format!("[{i}:a]")).collect();
        cmd.args([
            "-filter_complex",
            &format!("{inputs}concat=n={}:v=0:a=1[o]", parts.len()),
            "-map",
            "[o]",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
        ])
        .arg(&out);
        self.run("ffmpeg", &mut cmd)?;
        Ok(out)
    }

    /// The sound's level, second by second (dB, -90 for silence): where it jumps.
    pub fn levels(&self, video: &Path) -> Result<Vec<(f64, f64)>> {
        let out = self.run(
            "ffmpeg",
            Command::new(&self.ffmpeg)
                .args(["-hide_banner", "-nostats", "-i"])
                .arg(video)
                .args([
                    "-vn",
                    "-af",
                    "aresample=16000,pan=mono|c0=c0,asetnsamples=n=16000:p=0,astats=metadata=1:reset=1,\
                     ametadata=mode=print:key=lavfi.astats.Overall.RMS_level:file=-",
                    "-f",
                    "null",
                    "-",
                ]),
        )?;
        Ok(crate::loud::parse(&String::from_utf8_lossy(&out.stdout)))
    }

    /// How much the picture inside `area` (fractions of the frame) changes from one frame to
    /// the next between `start` and `end`, 6 times a second: (seconds from `start`, mean
    /// difference 0 to 255). A face that jumps, laughs or screams changes a lot.
    pub fn motion(
        &self,
        video: &Path,
        start: f64,
        end: f64,
        area: [f64; 4],
    ) -> Result<Vec<(f64, f64)>> {
        let [x, y, w, h] = area;
        let out = self.run(
            "ffmpeg",
            Command::new(&self.ffmpeg)
                .args(["-hide_banner", "-ss", &format!("{start:.2}"), "-t"])
                .arg(format!("{:.2}", (end - start).max(0.1)))
                .arg("-i")
                .arg(video)
                .args([
                    "-an",
                    "-vf",
                    &format!(
                        "fps=6,crop=iw*{w:.4}:ih*{h:.4}:iw*{x:.4}:ih*{y:.4},scale=96:-2,format=gray,\
                         tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-"
                    ),
                    "-f",
                    "null",
                    "-",
                ]),
        )?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut at = None;
        let mut found = Vec::new();
        for line in text.lines() {
            if let Some(t) = line.split("pts_time:").nth(1) {
                at = t.trim().parse::<f64>().ok();
            } else if let (Some(t), Some(v)) = (at, line.split("YAVG=").nth(1)) {
                if let Ok(v) = v.trim().parse::<f64>() {
                    found.push((t, v));
                }
            }
        }
        Ok(found)
    }

    /// How bright the brighter part of the frame at `t` is: its 90th percentile (0 to 255).
    pub fn light(&self, video: &Path, t: f64) -> Result<f64> {
        let out = self.run(
            "ffmpeg",
            Command::new(&self.ffmpeg)
                .args(["-hide_banner", "-ss", &format!("{t:.2}"), "-i"])
                .arg(video)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=160:-2,signalstats,metadata=print:key=lavfi.signalstats.YHIGH",
                    "-f",
                    "null",
                    "-",
                ]),
        )?;
        let text = String::from_utf8_lossy(&out.stderr).into_owned()
            + &String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find_map(|l| l.split("YHIGH=").nth(1)?.trim().parse().ok())
            .ok_or_else(|| Error::Tool {
                tool: "ffmpeg",
                message: "no brightness reading".into(),
            })
    }

    /// Frames at `times`, side by side in a grid of 3 columns, each with its time in the
    /// corner: what a person (or an LLM) looks at to judge a moment.
    pub fn sheet(&self, video: &Path, times: &[f64], out: &Path) -> Result<()> {
        self.grid(video, times, 3, 480, 270, out)
    }

    /// Frames at `times` as one PNG, `cols` wide, each `w`×`h` with its time in the corner.
    pub fn grid(
        &self,
        video: &Path,
        times: &[f64],
        cols: usize,
        w: u32,
        h: u32,
        out: &Path,
    ) -> Result<()> {
        self.grid_of(video, times, None, cols, w, h, out)
    }

    /// The same, of one box of the video (fractions x, y, w, h) when `part` says which.
    #[allow(clippy::too_many_arguments)]
    pub fn grid_of(
        &self,
        video: &Path,
        times: &[f64],
        part: Option<[f64; 4]>,
        cols: usize,
        w: u32,
        h: u32,
        out: &Path,
    ) -> Result<()> {
        if times.is_empty() {
            return Err(Error::Input("no frame to show".into()));
        }
        let font = self.font()?;
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        for t in times {
            cmd.args(["-ss", &format!("{t:.2}"), "-i"]).arg(video);
        }
        let cols = times.len().min(cols.max(1));
        let rows = times.len().div_ceil(cols);
        let mut graph = String::new();
        let crop = part
            .map(|[x, y, pw, ph]| format!("crop=iw*{pw:.4}:ih*{ph:.4}:iw*{x:.4}:ih*{y:.4},"))
            .unwrap_or_default();
        for (i, t) in times.iter().enumerate() {
            graph.push_str(&format!(
                "[{i}:v]trim=end_frame=1,{crop}scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,drawtext=fontfile='{}':text='{}':x=6:y=6:fontsize={}:fontcolor=yellow:borderw=3:bordercolor=black[f{i}];",
                render::escape_path(&font),
                clock(*t).replace(':', "\\:"),
                (h / 11).max(14)
            ));
        }
        let blanks = rows * cols - times.len();
        for b in 0..blanks {
            graph.push_str(&format!("color=black:s={w}x{h}:d=0.04[b{b}];"));
        }
        let cells: String = (0..times.len())
            .map(|i| format!("[f{i}]"))
            .chain((0..blanks).map(|b| format!("[b{b}]")))
            .collect();
        let layout: Vec<String> = (0..rows * cols)
            .map(|k| format!("{}_{}", (k % cols) as u32 * w, (k / cols) as u32 * h))
            .collect();
        graph.push_str(&format!(
            "{cells}xstack=inputs={}:layout={}[out]",
            rows * cols,
            layout.join("|")
        ));
        self.run(
            "ffmpeg",
            cmd.args(["-filter_complex", &graph, "-map", "[out]", "-frames:v", "1"])
                .arg(out),
        )?;
        Ok(())
    }

    /// One frame at `t`, 960 px wide, its shape kept: boxes read on it are boxes in the video.
    /// One region of the frame at `t`, in gray, full size: `w`×`h` bytes, row after row.
    pub fn gray(&self, video: &Path, t: f64, x: u32, y: u32, w: u32, h: u32) -> Result<Vec<u8>> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &format!("{t:.2}"),
            "-i",
        ])
        .arg(video)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("crop={w}:{h}:{x}:{y},format=gray"),
            "-f",
            "rawvideo",
            "-",
        ]);
        let out = self.run("ffmpeg", &mut cmd)?;
        if out.stdout.len() != (w * h) as usize {
            return Err(Error::read(video, "a frame of the wrong size"));
        }
        Ok(out.stdout)
    }

    /// The picture inside `area` from `from` to `to`, small and grey, for `scene::switch`.
    pub fn area_frames(
        &self,
        video: &Path,
        from: f64,
        to: f64,
        area: [f64; 4],
    ) -> Result<Vec<Vec<u8>>> {
        use crate::scene::{FPS, HEIGHT, WIDTH};
        let [x, y, w, h] = area;
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{:.2}", from.max(0.0)), "-t"])
            .arg(format!("{:.2}", (to - from).max(0.1)))
            .arg("-i")
            .arg(video)
            .args([
                "-an",
                "-vf",
                &format!(
                    "crop=iw*{w:.4}:ih*{h:.4}:iw*{x:.4}:ih*{y:.4},fps={FPS},scale={WIDTH}:{HEIGHT},format=gray"
                ),
                "-f",
                "rawvideo",
                "-",
            ]);
        let out = self.run("ffmpeg", &mut cmd)?;
        Ok(out
            .stdout
            .chunks_exact(WIDTH * HEIGHT)
            .map(<[u8]>::to_vec)
            .collect())
    }

    pub fn frame(&self, video: &Path, t: f64, out: &Path) -> Result<()> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            &format!("{t:.2}"),
            "-i",
        ])
        .arg(video)
        .args(["-frames:v", "1", "-vf", "scale=960:-2"])
        .arg(out);
        self.run("ffmpeg", &mut cmd).map(|_| ())
    }

    /// Cut, stack and caption the parts into a 1080×1920 clip.
    /// The clip's shots joined into one video, each at its own speed: the rest of the edit then
    /// works on it as on any video, in the clip's own time.
    pub fn reel(&self, video: &Path, shots: &[crate::stage::Shot], out: &Path) -> Result<()> {
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        let mut g = String::new();
        for (k, s) in shots.iter().enumerate() {
            cmd.args([
                "-ss",
                &format!("{:.3}", s.start),
                "-t",
                &format!("{:.3}", s.end - s.start),
                "-i",
            ])
            .arg(video);
            let sound = if s.again {
                // slowed as a tape is: lower too
                format!(
                    "asetrate={:.0},aresample=48000,volume=0.8",
                    48000.0 * s.speed
                )
            } else if s.speed > 1.0 {
                let mut left = s.speed;
                let mut chain = Vec::new();
                while left > 2.0 {
                    chain.push("atempo=2.0".to_owned());
                    left /= 2.0;
                }
                chain.push(format!("atempo={left:.3}"));
                format!("{},volume=0.45", chain.join(","))
            } else {
                "anull".to_owned()
            };
            g.push_str(&format!(
                "[{k}:v]setpts=(PTS-STARTPTS)/{sp},fps=30,scale=1920:1080:force_original_aspect_ratio=increase,crop=1920:1080,setsar=1,tpad=stop_mode=clone:stop_duration={pad:.3},trim=duration={len:.3}[v{k}];\
                 [{k}:a]aresample=48000,aformat=channel_layouts=stereo,asetpts=PTS-STARTPTS,{sound},afade=t=in:d=0.03,apad,atrim=duration={len:.3}[a{k}];",
                sp = s.speed,
                pad = s.hold + 0.5,
                len = s.len(),
            ));
        }
        for k in 0..shots.len() {
            g.push_str(&format!("[v{k}][a{k}]"));
        }
        g.push_str(&format!("concat=n={}:v=1:a=1[v][a]", shots.len()));
        cmd.args(["-filter_complex", &g, "-map", "[v]", "-map", "[a]"])
            .args([
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "14", "-pix_fmt", "yuv420p",
                "-g", "30", "-c:a", "aac", "-b:a", "192k",
            ])
            .arg(out);
        self.run("ffmpeg", &mut cmd)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        video: &Path,
        segments: &[Segment],
        words: &[Word],
        hook: &str,
        layout: &Layout,
        beats: &[crate::template::Beat],
        montage: &crate::edit::Montage,
        punch: Option<&render::PunchShown>,
        keywords: &[String],
        aim: &[(f64, f64)],
        stage: &crate::stage::Stage,
        out: &Path,
    ) -> Result<()> {
        if segments.is_empty() {
            return Err(Error::Input("no part to cut".into()));
        }
        let work = self.work_dir()?;
        let font = self.font()?;
        // a template's captions: its size, colour and case
        let styled;
        let layout = match layout.template.as_ref().and_then(|t| t.captions.as_ref()) {
            Some(c) => {
                styled = render::Layout {
                    caption_size: c.size.clamp(20, 160),
                    highlight: crate::template::ass_colour(&c.highlight)
                        .unwrap_or_else(|| layout.highlight.clone()),
                    uppercase: c.uppercase,
                    ..layout.clone()
                };
                &styled
            }
            None => layout,
        };
        let mut hook_files = Vec::new();
        for (i, line) in render::hook_lines(hook, layout).iter().enumerate() {
            let p = work.join(format!("hook{i}.txt"));
            fs::write(&p, line).map_err(|e| Error::write(&p, e))?;
            hook_files.push(p);
        }
        let ass = work.join("captions.ass");
        let mut events = render::captions_of(
            render::caption_steps(words, segments, layout)
                .into_iter()
                .filter(|s| punch.is_none_or(|p| !p.hides(s)))
                .map(|s| render::keywords_in(s, keywords))
                .collect(),
            layout,
        );
        if let Some(p) = punch {
            events.push(render::punch_event(p, layout, "Cap"));
        }
        // a comment waits for the title to leave and never covers the punch line
        for (i, n) in stage.notes.iter().enumerate() {
            let mut n = n.clone();
            if layout.is_full() {
                n.from = n.from.max(render::TITLE_STAYS + 0.05);
            }
            if n.to - n.from < 0.8 || punch.is_some_and(|p| n.from < p.until && n.to > p.at) {
                continue;
            }
            events.push(render::note_event(
                &n,
                layout,
                if i % 2 == 0 { 2 } else { -2 },
            ));
        }
        events.extend(stage.tags.iter().map(|n| render::tag_event(n, layout)));
        let subs = if events.is_empty() {
            None
        } else {
            fs::write(&ass, render::ass_file(&events, layout))
                .map_err(|e| Error::write(&ass, e))?;
            Some(ass.as_path())
        };
        let stream_files = match layout
            .stream
            .as_ref()
            .and_then(|st| st.channel.as_ref().map(|c| (st, c)))
        {
            Some((st, channel)) => {
                let address = work.join("address.txt");
                let follow = work.join("follow.txt");
                fs::write(&address, format!("twitch.tv/{channel}"))
                    .map_err(|e| Error::write(&address, e))?;
                fs::write(&follow, &st.follow).map_err(|e| Error::write(&follow, e))?;
                Some((address, follow))
            }
            None => None,
        };
        let texts = stream_files.as_ref().map(|(a, f)| render::StreamTexts {
            address: a,
            follow: f,
        });
        let graph = match &layout.template {
            Some(t) => {
                // the captions and the chat's messages of the moment, in the template's style
                let chat = if t.chat.is_some() {
                    crate::template::shown_messages(
                        &crate::chat::load(video).unwrap_or_default(),
                        segments,
                    )
                } else {
                    Vec::new()
                };
                let steps: Vec<render::Step> = render::caption_steps(words, segments, layout)
                    .into_iter()
                    .filter(|s| punch.is_none_or(|p| !p.hides(s)))
                    .collect();
                let styled = work.join("template.ass");
                let text = match (crate::template::ass(t, layout, &steps, &chat), punch) {
                    (Some(mut text), Some(p)) => {
                        let style = render::first_style(&text).unwrap_or("Cap").to_owned();
                        if !text.ends_with('\n') {
                            text.push('\n');
                        }
                        text.push_str(&render::punch_event(p, layout, &style));
                        text.push('\n');
                        Some(text)
                    }
                    (None, Some(p)) => Some(render::ass_file(
                        &[render::punch_event(p, layout, "Cap")],
                        layout,
                    )),
                    (text, None) => text,
                };
                let subs = match text {
                    Some(text) => {
                        fs::write(&styled, text).map_err(|e| Error::write(&styled, e))?;
                        Some(styled.as_path())
                    }
                    None => None,
                };
                let mut g = String::new();
                render::parts(&mut g, segments);
                g.push_str(&render::joined(segments));
                let length: f64 = segments.iter().map(Segment::len).sum();
                let cuts: Vec<f64> = segments
                    .iter()
                    .scan(0.0, |at, s| {
                        *at += s.len();
                        Some(*at)
                    })
                    .take(segments.len().saturating_sub(1))
                    .collect();
                // the end card's words over the game, when it is drawn rather than a picture
                let outro_files = match t.outro.as_ref().and_then(|o| o.follow.as_ref()) {
                    Some(f) => {
                        let line = work.join("outro-line.txt");
                        let address = work.join("outro-address.txt");
                        fs::write(&line, &f.line).map_err(|e| Error::write(&line, e))?;
                        fs::write(&address, format!("twitch.tv/{}", f.channel))
                            .map_err(|e| Error::write(&address, e))?;
                        Some((line, address))
                    }
                    None => None,
                };
                crate::template::graph(
                    &mut g,
                    t,
                    layout,
                    length,
                    &hook_files,
                    subs,
                    font.parent().unwrap_or(Path::new(".")),
                    &cuts,
                    beats,
                    outro_files
                        .as_ref()
                        .map(|(l, a)| (l.as_path(), a.as_path())),
                    montage,
                );
                g
            }
            None => render::filtergraph(
                segments,
                &hook_files,
                subs,
                &font,
                layout,
                texts.as_ref(),
                &render::Moves {
                    beats,
                    montage,
                    aim,
                    stage,
                },
            ),
        };
        let mut cmd = Command::new(&self.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-y"]);
        for s in segments {
            cmd.args([
                "-ss",
                &format!("{:.3}", s.start),
                "-t",
                &format!("{:.3}", s.len()),
                "-i",
            ])
            .arg(video);
        }
        // never longer than the clip, its end card and a second: a filter gone wrong can't make
        // an endless file
        let most = segments.iter().map(Segment::len).sum::<f64>()
            + layout.template.as_ref().map_or(0.0, |t| t.outro_seconds())
            + if layout.stream.is_some() {
                render::END_CARD
            } else {
                0.0
            }
            + 1.0;
        cmd.args(["-filter_complex", &graph, "-map", "[v]", "-map", "[aout]"])
            .args(["-t", &format!("{most:.2}")])
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "20",
                "-profile:v",
                "high",
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                "-ar",
                "48000",
                "-movflags",
                "+faststart",
            ])
            .arg(out);
        self.run("ffmpeg", &mut cmd)?;
        Ok(())
    }
}
