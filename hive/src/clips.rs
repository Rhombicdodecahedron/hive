//! `hive clips` (built with `--features studio`): a long video in, vertical clips out.
//!
//! The moments are picked by the LLM set up in `[studio]`, or, through `hive mcp`, by the MCP
//! client itself: it reads the transcript (`hive_transcript`), looks at frames
//! (`hive_frames`) and cuts what it chose (`hive_make_clip`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand};
use hive_studio::moment::parse_segments;
use hive_studio::{Moment, Options, Settings, Studio, words};
use serde_json::{Value, json};

use crate::home::Home;

/// What the LLM picks moments with, when a program compares versions (Clipdeck).
#[derive(Args, Default)]
pub struct Rules {
    /// A file with the rules to pick moments with, in place of the built-in ones.
    #[arg(long, value_name = "FILE")]
    rules_file: Option<PathBuf>,
    /// The account's own rules on top (hashtags, tone), in place of `studio.guidelines`.
    #[arg(long)]
    guidelines: Option<String>,
    /// What kind of video: gaming (the default) or irl (a vlog, cars, a challenge): the rules
    /// and the captions follow it.
    #[arg(long)]
    genre: Option<String>,
    /// The video's language for the transcriber ("en", "fr"), in place of `studio.language`.
    #[arg(long)]
    language: Option<String>,
}

impl Rules {
    fn apply(&self, opts: &mut Options) -> Result<()> {
        if let Some(f) = &self.rules_file {
            opts.rules = std::fs::read_to_string(f)
                .with_context(|| format!("couldn't read the rules in {}", f.display()))?;
        }
        if let Some(g) = &self.guidelines {
            opts.guidelines = g.clone();
        }
        if let Some(g) = &self.genre {
            opts.genre = hive_studio::prompt::Genre::parse(g)
                .ok_or_else(|| anyhow!("no genre {g}: gaming or irl"))?;
        }
        if let Some(l) = &self.language {
            opts.language = l.trim().to_lowercase();
        }
        Ok(())
    }
}

#[derive(Subcommand)]
pub enum ClipsAction {
    /// All of it: transcribe if needed, ask the LLM, look at the frames, cut the clips.
    Auto {
        video: PathBuf,
        /// Where the clips go (default: a folder next to the video).
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// How many clips (default from the config, or 6); 0: as many as the LLM finds worth it.
        #[arg(long)]
        count: Option<usize>,
        /// Don't show the LLM the frames before cutting (dark moments are still left out).
        #[arg(long)]
        no_review: bool,
        /// Make dark moments too (a horror game): nothing is left out for being dark.
        #[arg(long)]
        keep_dark: bool,
        /// Don't write the clip's punch line big when it is said (studio.punchline = false).
        #[arg(long)]
        no_punchline: bool,
        /// The plain cut: no pauses cut, no punch ins, no face big, no sounds
        /// (studio.montage = false).
        #[arg(long)]
        no_montage: bool,
        /// Also make up to this many stories told over two clips ("…-part1", "…-part2"): part 1
        /// stops right before the outcome, part 2 shows it (studio.teasers).
        #[arg(long)]
        teasers: Option<usize>,
        /// Readers of the transcript at once, each from its own angle (surprises, stakes, what
        /// gets shared), then a conductor who chooses among all they found; 1: one reader
        /// (studio.scouts, 3 by default).
        #[arg(long)]
        scouts: Option<usize>,
        /// Names the captions spell this way, comma-separated ("skeesox,Schedule I"), on top of
        /// studio.vocabulary.
        #[arg(long)]
        vocabulary: Option<String>,
        /// A stream's clips: the Twitch channel, named at the start and to follow at the end
        /// (with its camera from --webcam or --cams).
        #[arg(long)]
        stream: Option<String>,
        /// Where the webcam is in the video, as fractions: x,y,w,h ("0.7,0,0.3,0.3").
        #[arg(long, conflicts_with = "cams")]
        webcam: Option<String>,
        /// Cameras on the players put on top, side by side: "auto" lets the LLM find them
        /// (none found: the usual look), or boxes by hand: "0.02,0.7,0.2,0.25;0.78,0.7,0.2,0.25".
        #[arg(long)]
        cams: Option<String>,
        /// A look drawn by hand (Clipdeck's zoning), as JSON: zones, pictures, captions, chat,
        /// banner, end card, sound. Wins over --stream, --webcam and --cams.
        #[arg(long, value_name = "FILE")]
        template: Option<PathBuf>,
        /// The end card's line (default "Rejoins-nous sur Twitch").
        #[arg(long)]
        follow: Option<String>,
        /// Follow the main subject across the frame, the picture taller and its sides cut where
        /// nothing happens: a filmed video (a vlog, cars) rather than a game.
        #[arg(long)]
        aim: bool,
        #[command(flatten)]
        rules: Rules,
    },
    /// Only ask the LLM: the moments it would cut, as one line of JSON, nothing made. To try
    /// other rules on a video already transcribed.
    Pick {
        video: PathBuf,
        /// How many (default from the config, or 6); 0: as many as the LLM finds worth it.
        #[arg(long)]
        count: Option<usize>,
        #[command(flatten)]
        rules: Rules,
    },
    /// The video's transcript, one timed line per line (transcribed first if needed).
    Transcript { video: PathBuf },
    /// Frames across parts of the video, as one picture.
    Frames {
        video: PathBuf,
        /// The parts: 12:03-12:30,13:10-13:20
        segments: String,
        #[arg(long, default_value_t = 6)]
        count: usize,
        #[arg(long, short, default_value = "frames.png")]
        out: PathBuf,
    },
    /// Make the clips of a `moments.json` again, with today's edit: the same moments, hooks
    /// and effects, no LLM asked. Into `--out` (default: the moments' own folder).
    Remake {
        /// The moments.json `hive clips auto` wrote.
        moments: PathBuf,
        /// The long video they come from.
        #[arg(long)]
        video: PathBuf,
        #[arg(long, short)]
        out: Option<PathBuf>,
        #[arg(long)]
        stream: Option<String>,
        #[arg(long, conflicts_with = "cams")]
        webcam: Option<String>,
        #[arg(long)]
        cams: Option<String>,
        #[arg(long)]
        follow: Option<String>,
        /// Names the captions spell this way, comma-separated.
        #[arg(long)]
        vocabulary: Option<String>,
        /// The account's look drawn by hand, as for `auto`: wins over the other looks.
        #[arg(long, value_name = "FILE")]
        template: Option<PathBuf>,
        /// Follow the main subject across the frame, as for `auto`.
        #[arg(long)]
        aim: bool,
        /// Have the LLM stage each clip again first (what speeds up, plays again, what is
        /// written on it, its title), and write the staged moments to `staged.json`.
        #[arg(long)]
        direct: bool,
        /// With --direct: the title, the start and the end only, no effects
        #[arg(long, requires = "direct")]
        light: bool,
    },
    /// Cut one clip from parts you chose.
    Make {
        video: PathBuf,
        /// The parts, in order: 12:03-12:30,13:10-13:20
        segments: String,
        /// The line written on top.
        #[arg(long)]
        hook: String,
        /// The post's description, added to captions.md next to the clip.
        #[arg(long, default_value = "")]
        caption: String,
        #[arg(long, short)]
        out: PathBuf,
    },
}

fn open(home: &Home) -> Result<(Studio, Options)> {
    let settings: Settings = match home.config()?.studio {
        Some(table) => table
            .try_into()
            .context("the [studio] table of the config isn't valid")?,
        None => Settings::default(),
    };
    for note in settings.notes(&home.config_file()) {
        eprintln!("hive: {note}");
    }
    let studio = Studio::new(home.studio_dir(), settings.llm()?, settings.transcriber()?)
        .with_clip_transcriber(settings.clip_transcriber()?)
        .with_vocabulary(settings.vocabulary.clone())
        .with_montage(settings.montage.unwrap_or(true))
        .with_full(true)
        .with_pauses(settings.pauses.unwrap_or(false))
        .with_sounds(hive_studio::edit::Kit::load(
            &settings
                .sounds
                .clone()
                .unwrap_or_else(|| home.data_dir.join("sounds")),
        ));
    Ok((studio, settings.options()))
}

/// A video's analysis read off pictures of the phone's screen, by the studio's LLM.
pub fn read_insights(home: &Home, shots: &[Vec<u8>]) -> Result<Option<serde_json::Value>> {
    let settings: Settings = match home.config()?.studio {
        Some(table) => table
            .try_into()
            .context("the [studio] table of the config isn't valid")?,
        None => Settings::default(),
    };
    let Some(llm) = settings.llm()? else {
        return Ok(None);
    };
    let studio = Studio::new(home.studio_dir(), Some(llm), None);
    Ok(studio
        .read_insights(shots)?
        .map(serde_json::to_value)
        .transpose()?)
}

fn video_path(video: &Path) -> Result<PathBuf> {
    std::fs::canonicalize(video).with_context(|| format!("{} not found", video.display()))
}

fn default_out(video: &Path) -> PathBuf {
    let stem = video.file_stem().unwrap_or_default().to_string_lossy();
    video.with_file_name(format!("{stem}-clips"))
}

fn moment_from(segments: &str, hook: &str, caption: &str) -> Result<Moment> {
    Ok(Moment {
        id: 0,
        tease: None,
        punch: None,
        keywords: vec![],
        segments: parse_segments(segments)?,
        hook: hook.trim().to_owned(),
        caption: caption.trim().to_owned(),
        kind: String::new(),
        why: String::new(),
        score: 0.0,
        effects: Vec::new(),
    })
}

fn make(studio: &Studio, video: &Path, m: &Moment, out: &Path) -> Result<hive_studio::Made> {
    let words = load_words(video)?;
    let made = studio.make(video, &words, m, out)?;
    if !m.caption.is_empty() {
        let dir = out.parent().unwrap_or(Path::new("."));
        hive_studio::write_caption(dir, &made, &Studio::title(video))?;
    }
    Ok(made)
}

/// The template from `--template`, its cameras found by the LLM when it asks for them.
fn template_of(
    studio: &Studio,
    video: &Path,
    file: &Path,
    say: &dyn Fn(&str),
) -> Result<hive_studio::template::Template> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("couldn't read the template {}", file.display()))?;
    let mut t: hive_studio::template::Template = serde_json::from_str(&text)
        .with_context(|| format!("{} isn't a template", file.display()))?;
    if t.wants_cams() {
        let cams = studio.find_cams(video, say)?;
        t.place_cams(&cams);
    }
    studio.snap_template(video, &mut t)?;
    studio.find_faces(video, &mut t, say)?;
    t.checked().map_err(|e| anyhow!("the template: {e}"))
}

fn parse_box(text: &str, flag: &str) -> Result<[f64; 4]> {
    let n: Vec<f64> = text
        .split(',')
        .map(|v| v.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("{flag} is x,y,w,h as fractions: 0.7,0,0.3,0.3"))?;
    let [x, y, w, h] = n[..] else {
        anyhow::bail!("{flag} is x,y,w,h as fractions: 0.7,0,0.3,0.3");
    };
    Ok([x, y, w, h])
}

/// The cameras on top, from `--webcam` or `--cams` (found by the LLM with "auto"), and a
/// stream's channel from `--stream`. None: the usual look.
fn look_of(
    studio: &Studio,
    video: &Path,
    channel: Option<&str>,
    webcam: Option<&str>,
    cams: Option<&str>,
    follow: Option<&str>,
    say: &dyn Fn(&str),
) -> Result<Option<hive_studio::render::Stream>> {
    let boxes = match (webcam, cams.map(str::trim)) {
        (Some(w), _) => vec![parse_box(w, "--webcam")?],
        (None, Some("auto")) => studio.find_cams(video, say)?,
        (None, Some(list)) => list
            .split(';')
            .filter(|b| !b.trim().is_empty())
            .map(|b| parse_box(b, "--cams"))
            .collect::<Result<_>>()?,
        (None, None) => Vec::new(),
    };
    let boxes = if boxes.is_empty() {
        boxes
    } else {
        studio.snap_cams(video, &boxes)?
    };
    if boxes.is_empty() {
        if channel.is_some() && cams.is_none() {
            anyhow::bail!("--stream needs the camera: --webcam x,y,w,h or --cams auto");
        }
        return Ok(None);
    }
    Ok(Some(
        hive_studio::render::Stream::cams(boxes, channel, follow).map_err(|e| anyhow!(e))?,
    ))
}

/// Words are optional for a hand-made clip: without them it simply has no captions.
fn load_words(video: &Path) -> Result<Vec<hive_studio::Word>> {
    let path = words::path_for(video);
    Ok(if path.is_file() {
        words::load(&path)?
    } else {
        Vec::new()
    })
}

pub fn run(action: ClipsAction) -> Result<()> {
    let home = Home::locate()?;
    let (studio, mut opts) = open(&home)?;
    let say = |line: &str| println!("  {line}");
    match action {
        ClipsAction::Auto {
            video,
            out,
            count,
            no_review,
            keep_dark,
            no_punchline,
            no_montage,
            teasers,
            scouts,
            vocabulary,
            stream,
            webcam,
            cams,
            follow,
            aim,
            rules,
            template,
        } => {
            rules.apply(&mut opts)?;
            let video = video_path(&video)?;
            let template = match template {
                Some(f) => Some(template_of(&studio, &video, &f, &say)?),
                None => None,
            };
            let look = if template.is_some() {
                None
            } else {
                look_of(
                    &studio,
                    &video,
                    stream.as_deref(),
                    webcam.as_deref(),
                    cams.as_deref(),
                    follow.as_deref(),
                    &say,
                )?
            };
            let studio = match vocabulary {
                Some(v) => {
                    let mut words = studio.vocabulary().to_vec();
                    words.extend(
                        v.split(',')
                            .map(|w| w.trim().to_owned())
                            .filter(|w| !w.is_empty()),
                    );
                    studio.with_vocabulary(words)
                }
                None => studio,
            };
            let studio = studio
                .with_stream(look)
                .with_template(template)
                .with_aim(aim)
                .with_full(!aim && opts.genre == hive_studio::prompt::Genre::Gaming);
            let studio = if no_montage {
                studio.with_montage(false)
            } else {
                studio
            };
            let out = out.unwrap_or_else(|| default_out(&video));
            if let Some(c) = count {
                opts.count = c;
            }
            opts.review &= !no_review;
            opts.keep_dark |= keep_dark;
            opts.punchline &= !no_punchline;
            if let Some(t) = teasers {
                opts.teasers = t;
            }
            if let Some(s) = scouts {
                opts.scouts = s.max(1);
            }
            let made = studio.auto(&video, &out, &opts, &say)?;
            println!("{} clips in {}", made.len(), out.display());
            for m in &made {
                println!(
                    "  {}  {:.0} s  {}",
                    m.file.file_name().unwrap_or_default().to_string_lossy(),
                    m.seconds,
                    m.moment.hook
                );
            }
        }
        ClipsAction::Pick {
            video,
            count,
            rules,
        } => {
            rules.apply(&mut opts)?;
            if let Some(c) = count {
                opts.count = c;
            }
            let video = video_path(&video)?;
            let words = studio.words(&video, &opts.language, &say)?;
            let moments = studio.moments(&video, &words, &opts, &say)?;
            let list: Vec<Value> = moments
                .iter()
                .map(|m| {
                    json!({"hook": m.hook, "caption": m.caption, "kind": m.kind, "why": m.why,
                           "score": m.score, "seconds": m.length(), "segments": m.segments_text()})
                })
                .collect();
            println!("{}", json!({ "moments": list }));
        }
        ClipsAction::Transcript { video } => {
            let video = video_path(&video)?;
            let words = studio.words(&video, &opts.language, &|l| eprintln!("  {l}"))?;
            print!("{}", words::transcript(&words));
        }
        ClipsAction::Frames {
            video,
            segments,
            count,
            out,
        } => {
            let video = video_path(&video)?;
            let m = moment_from(&segments, "frames", "")?;
            studio.frames(&video, &m, count.clamp(2, 12), &out)?;
            println!("saved {}", out.display());
        }
        ClipsAction::Remake {
            moments,
            video,
            out,
            stream,
            webcam,
            cams,
            follow,
            vocabulary,
            template,
            aim,
            direct,
            light,
        } => {
            let video = video_path(&video)?;
            let text = std::fs::read_to_string(&moments)
                .with_context(|| format!("couldn't read {}", moments.display()))?;
            let list: Vec<Value> = serde_json::from_str(&text)
                .with_context(|| format!("{} isn't a moments.json", moments.display()))?;
            let template = match template {
                Some(f) => Some(template_of(&studio, &video, &f, &say)?),
                None => None,
            };
            let look = if template.is_some() {
                None
            } else {
                look_of(
                    &studio,
                    &video,
                    stream.as_deref(),
                    webcam.as_deref(),
                    cams.as_deref(),
                    follow.as_deref(),
                    &say,
                )?
            };
            let mut words = studio.vocabulary().to_vec();
            words.extend(
                vocabulary
                    .iter()
                    .flat_map(|v| v.split(','))
                    .map(|w| w.trim().to_owned())
                    .filter(|w| !w.is_empty()),
            );
            let studio = studio
                .with_stream(look)
                .with_template(template)
                .with_vocabulary(words)
                .with_aim(aim)
                .with_full(!aim);
            let out = out.unwrap_or_else(|| {
                moments
                    .parent()
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
            });
            let mut staged: Vec<Value> = Vec::new();
            for item in list {
                let (Some(file), Some(m)) = (
                    item.get("file").and_then(Value::as_str),
                    item.get("moment")
                        .and_then(|m| serde_json::from_value::<Moment>(m.clone()).ok()),
                ) else {
                    continue;
                };
                let name = Path::new(file).file_name().unwrap_or_default();
                let m = if direct {
                    let m = studio.directed(&video, &load_words(&video)?, m, "", "", light, &say);
                    staged.push(serde_json::json!({"file": out.join(name), "moment": &m}));
                    m
                } else {
                    m
                };
                say(&format!("making \"{}\"", m.hook));
                let made = make(&studio, &video, &m, &out.join(name))?;
                println!("saved {} ({:.0} s)", made.file.display(), made.seconds);
            }
            if !staged.is_empty() {
                let path = out.join("staged.json");
                std::fs::write(&path, serde_json::to_vec_pretty(&staged)?)
                    .with_context(|| format!("couldn't write {}", path.display()))?;
            }
        }
        ClipsAction::Make {
            video,
            segments,
            hook,
            caption,
            out,
        } => {
            let video = video_path(&video)?;
            let made = make(
                &studio,
                &video,
                &moment_from(&segments, &hook, &caption)?,
                &out,
            )?;
            println!("saved {} ({:.0} s)", made.file.display(), made.seconds);
        }
    }
    Ok(())
}

// --- MCP -----------------------------------------------------------------------------------

pub fn mcp_tools() -> Value {
    let video = json!({"type": "string", "description": "Absolute path of the long video on this computer"});
    let segments = json!({"type": "string", "description": "The parts, in order, as in the transcript: \"12:03.4-12:30,13:10-13:20.5\""});
    json!([
        {"name": "hive_transcript", "description": "A long video's transcript, one line per sentence with its time (mm:ss.s). Transcribed first when it has no .words.json yet (needs a transcriber in [studio]). Read it to pick the moments worth a clip.",
         "inputSchema": {"type": "object", "properties": {"video": video}, "required": ["video"]}},
        {"name": "hive_frames", "description": "Frames across parts of the video as one picture, time in each corner: look before cutting, to leave out dark scenes, menus, maps and moments where nothing happens.",
         "inputSchema": {"type": "object", "properties": {"video": video, "segments": segments, "count": {"type": "integer", "description": "How many frames (2 to 12, default 6)"}}, "required": ["video", "segments"]}},
        {"name": "hive_make_clip", "description": "Cut a vertical 1080x1920 clip from parts of the video: gameplay in the middle over a blurred copy, the hook on top, the words underneath as they are said. 15 to 40 s works best; start on the action, keep the payoff. The caption goes into captions.md next to the clip.",
         "inputSchema": {"type": "object", "properties": {
             "video": video, "segments": segments,
             "hook": {"type": "string", "description": "The line written on top, under 60 characters, in the video's language"},
             "caption": {"type": "string", "description": "The post's description, hashtags included"},
             "out": {"type": "string", "description": "Where to save the clip (default: <video>-clips/<hook>.mp4)"}},
           "required": ["video", "segments", "hook"]}},
        {"name": "hive_make_clips", "description": "All of it with the LLM set up in hive's [studio] config: transcript, moments, frame check, clips. Takes minutes. Without an LLM set up, pick the moments yourself with hive_transcript, hive_frames and hive_make_clip.",
         "inputSchema": {"type": "object", "properties": {"video": video, "count": {"type": "integer", "description": "How many clips; 0 lets the LLM decide"}, "out": {"type": "string"}}, "required": ["video"]}}
    ])
}

fn text(v: &Value) -> Value {
    json!([{"type": "text", "text": serde_json::to_string_pretty(v).unwrap_or_default()}])
}

/// The tool's content blocks, or None when the tool isn't the studio's.
pub fn mcp_call(home: &Home, name: &str, args: &Value) -> Option<Result<Value>> {
    if !matches!(
        name,
        "hive_transcript" | "hive_frames" | "hive_make_clip" | "hive_make_clips"
    ) {
        return None;
    }
    Some(mcp_run(home, name, args))
}

fn mcp_run(home: &Home, name: &str, args: &Value) -> Result<Value> {
    let (studio, mut opts) = open(home)?;
    let arg = |k: &str| args[k].as_str().map(str::to_owned);
    let video = video_path(Path::new(
        &arg("video").ok_or_else(|| anyhow!("video is required"))?,
    ))?;
    // stdout carries the protocol: progress goes to stderr
    let say = |line: &str| eprintln!("hive: {line}");
    Ok(match name {
        "hive_transcript" => {
            let words = studio.words(&video, &opts.language, &say)?;
            json!([{"type": "text", "text": words::transcript(&words)}])
        }
        "hive_frames" => {
            let m = moment_from(&arg("segments").unwrap_or_default(), "frames", "")?;
            let count = args["count"].as_u64().unwrap_or(6).clamp(2, 12) as usize;
            let out = home.studio_dir().join("frames.png");
            studio.frames(&video, &m, count, &out)?;
            let png = std::fs::read(&out)?;
            json!([
                {"type": "image", "data": hive_studio::b64::encode(&png), "mimeType": "image/png"},
                {"type": "text", "text": format!("{} frames across {}", count, m.segments_text())}
            ])
        }
        "hive_make_clip" => {
            let m = moment_from(
                &arg("segments").unwrap_or_default(),
                &arg("hook").ok_or_else(|| anyhow!("hook is required"))?,
                &arg("caption").unwrap_or_default(),
            )?;
            let out = arg("out").map(PathBuf::from).unwrap_or_else(|| {
                default_out(&video).join(format!("{}.mp4", hive_studio::slug(&m.hook)))
            });
            let made = make(&studio, &video, &m, &out)?;
            text(
                &json!({"file": made.file, "seconds": made.seconds, "segments": made.moment.segments_text()}),
            )
        }
        _ => {
            if let Some(c) = args["count"].as_u64() {
                opts.count = c as usize;
            }
            let out = arg("out")
                .map(PathBuf::from)
                .unwrap_or_else(|| default_out(&video));
            let made = studio.auto(&video, &out, &opts, &say)?;
            text(&json!({"folder": out, "clips": made.iter().map(|m| json!({
                "file": m.file, "seconds": m.seconds, "hook": m.moment.hook,
                "caption": m.moment.caption, "segments": m.moment.segments_text()})).collect::<Vec<_>>()}))
        }
    })
}
