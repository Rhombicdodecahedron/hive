//! The pipeline: words, moments, check, render.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::chat;
use crate::events::{Events, by};
use crate::llm::{Llm, Part};
use crate::loud;
use crate::media::Media;
use crate::moment::{self, Moment, Segment};
use crate::prompt;
use crate::render::Layout;
use crate::signals;
use crate::transcribe::Transcriber;
use crate::words::{self, Word};
use crate::{Error, Result};

/// The most clips from one video when the LLM decides how many.
pub const MOST: usize = 15;

#[derive(Debug, Clone)]
pub struct Options {
    /// How many clips; 0: as many as the LLM finds worth it, up to [`MOST`].
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub language: String,
    pub guidelines: String,
    /// The rules the LLM picks moments with, in place of [`prompt::RULES`]; empty: those.
    pub rules: String,
    pub review: bool,
    /// Make dark moments too (a horror game): no frame is judged too dark, by the brightness or
    /// by the LLM.
    pub keep_dark: bool,
    /// The clip's punch line written big when it is said.
    pub punchline: bool,
    /// Stories told over two clips ("…-part1", "…-part2"), on top of the others; 0: none.
    pub teasers: usize,
    /// What kind of video: its rules and captions.
    pub genre: prompt::Genre,
    /// Readers of the transcript, each from its own angle (`prompt::SCOUTS`), then a conductor
    /// who chooses among all they found; 1: one reader who looks for everything, no conductor.
    pub scouts: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            count: 6,
            min: 18.0,
            max: 55.0,
            language: "fr".into(),
            guidelines: String::new(),
            rules: String::new(),
            review: true,
            keep_dark: false,
            punchline: true,
            teasers: 0,
            genre: prompt::Genre::Gaming,
            scouts: 1,
        }
    }
}

/// The transcript as the LLM reads it, and what was written into it.
#[derive(Debug, Clone)]
pub struct Notes {
    pub transcript: String,
    pub chat: bool,
    pub loud: bool,
    /// Viewers' clips or parts watched again.
    pub audience: bool,
    /// What the video is, from a first look at it: its game, its mood, what a good moment is.
    pub about: String,
}

impl Notes {
    /// Its lines between two times of the video.
    pub fn between(&self, from: f64, to: f64) -> String {
        let mut out = String::new();
        for line in self.transcript.lines() {
            let t = line
                .split_whitespace()
                .next()
                .and_then(crate::words::parse_clock);
            if t.is_some_and(|t| t >= from && t <= to) {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }
}

/// A saved transcript with more of it than this repeating itself is transcribed again.
const REDO_LOOPED: f64 = 0.15;
/// The last part runs this much past its end: the clip ends on the reaction, not on a syllable.
const TAIL: f64 = 1.2;
/// Under this, the brighter part of a game's frame (its 90th percentile, 0 to 255) is too dark
/// to see on a phone in daylight: the game is brightened.
const DIM: f64 = 95.0;
/// Seen from this much before a moment to this much after it, for its setup and its reaction.
const BEFORE: f64 = 20.0;
const AFTER: f64 = 15.0;
/// At most this many frames in the second look's picture, a few seconds apart.
const STORY_FRAMES: usize = 24;
/// Below this average of the second look's scores (0 to 10), a moment is left out.
const STORY_BAR: f64 = 5.5;
/// The second look costs one LLM call a moment: at most this many are looked at.
const JUDGED: usize = 16;
/// The thread check reads this much of what is said before a clip, and after it: enough to find
/// what a line refers to, and to take it in.
const THREAD_BEFORE: f64 = 120.0;
const THREAD_AFTER: f64 = 30.0;
/// A cut fixed this many times and still loose is left out.
const THREAD_ROUNDS: usize = 2;
/// A clip is watched at most this many times: made, recut once from what the viewer missed,
/// watched again.
const VIEWINGS: usize = 2;
/// How much a viewer must want to watch a clip through for a "fix" to keep it. A viewer asked
/// what is missing always finds something: over four GTA videos not one clip was "good", and
/// every single one was left out, 13 of them at 6 or 7 out of 10.
const WATCHED: f64 = 6.0;
/// The steps of a run, beside its clips.
pub const EVENTS: &str = "events.jsonl";

/// Whether a moment is worth making, and why not.
#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    pub keep: bool,
    pub reason: String,
    /// The share of its frames too dark to see (0 to 1).
    pub dark: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Made {
    pub file: PathBuf,
    pub seconds: f64,
    pub moment: Moment,
}

/// A frame whose brighter part (its 90th percentile, 0 to 255) is darker than this shows next
/// to nothing: a black screen. A dark corridor with a lit lamp, a monster or a webcam in it
/// isn't, and is left to the LLM's look.
const DARK: f64 = 40.0;
/// A transcript longer than this is shown to the LLM in parts.
const WINDOW_CHARS: usize = 45_000;
/// Scouts asking the LLM at once.
const SCOUTS_AT_ONCE: usize = 3;

pub struct Studio {
    pub media: Media,
    llm: Option<Box<dyn Llm>>,
    transcriber: Option<Box<dyn Transcriber>>,
    /// Transcribes each clip's parts again for the words shown on it.
    clip_transcriber: Option<Box<dyn Transcriber>>,
    layout: Layout,
    /// Names spelt as the account wants them in the captions.
    vocabulary: Vec<String>,
    /// The edit around the cut (pauses, punch ins, faces, sounds); off: the plain cut.
    montage: bool,
    /// The sounds the edit uses; none: an edit without sounds.
    sounds: Option<crate::edit::Kit>,
    /// The silences between lines cut: for talk (a podcast), not gameplay, where every cut
    /// shows as a jump in the game.
    pauses: bool,
    /// The vertical slice follows the main subject across the frame (a filmed video), taller.
    aim: bool,
    /// The game over the whole screen, staged by a director (a game without a camera).
    full: bool,
    /// What each agent did with each moment, for a page to follow and runs to be compared.
    events: Events,
}

/// A clip ready to be edited, its director's wishes about time already played.
struct Staged<'v> {
    /// The video, or the clip's shots joined into one.
    video: std::borrow::Cow<'v, Path>,
    pieces: Vec<Vec<Segment>>,
    tease: Option<Segment>,
    words: Vec<Word>,
    /// The moment in the time of `video`.
    moment: Moment,
    stage: crate::stage::Stage,
    cues: Vec<(f64, crate::edit::Cue)>,
}

impl Studio {
    /// `work`: a folder for temporary files.
    pub fn new(
        work: PathBuf,
        llm: Option<Box<dyn Llm>>,
        transcriber: Option<Box<dyn Transcriber>>,
    ) -> Self {
        Self {
            media: Media::new(work),
            llm,
            transcriber,
            clip_transcriber: None,
            layout: Layout::default(),
            vocabulary: Vec::new(),
            montage: true,
            sounds: None,
            pauses: false,
            aim: false,
            full: false,
            events: Events::default(),
        }
    }

    /// Who answers for the agents' steps: the LLM's name, or nobody.
    fn agent(&self) -> String {
        self.llm_name().unwrap_or_default()
    }

    /// The picture follows the main subject across the frame, taller, its sides cut where
    /// nothing happens: a filmed video, where the subject walks off the middle.
    pub fn with_aim(mut self, on: bool) -> Self {
        self.aim = on;
        self
    }

    /// A game's clip over the whole screen, following its subject, with a director who decides
    /// how each second goes by. Cameras and hand-drawn looks keep their own.
    pub fn with_full(mut self, on: bool) -> Self {
        self.full = on;
        self
    }

    /// Where the main subject is across the frame, along what the clip plays: one look of the
    /// LLM at frames every [`AIM_EVERY`] s, steadied so the picture only moves when the subject
    /// does. Clip time and the subject's place (0 left, 1 right). No LLM or no answer: none,
    /// the picture stays in the middle.
    fn aim_at(&self, video: &Path, played: &[Segment], say: &dyn Fn(&str)) -> Vec<(f64, f64)> {
        let Some(llm) = self.llm.as_ref() else {
            return Vec::new();
        };
        let total: f64 = played.iter().map(Segment::len).sum();
        let n = ((total / AIM_EVERY).ceil() as usize).clamp(2, AIM_MOST);
        let fractions: Vec<f64> = (0..n).map(|i| (i as f64 + 0.5) / n as f64).collect();
        let times = spread(played, &fractions);
        if times.len() != n {
            return Vec::new();
        }
        let Ok(sheet) = self.media.work_file("aim.png") else {
            return Vec::new();
        };
        if self
            .media
            .grid_of(video, &times, None, 4, 320, 180, &sheet)
            .is_err()
        {
            return Vec::new();
        }
        let Ok(png) = fs::read(&sheet) else {
            return Vec::new();
        };
        say(&format!(
            "asking {} where the subject is in {n} frames",
            llm.name()
        ));
        let answer = match llm.ask(
            prompt::AIM_SYSTEM,
            &[
                Part::Png(png),
                Part::Text(format!(
                    "Where is the main subject in each of these {n} frames?"
                )),
            ],
        ) {
            Ok(a) => a,
            Err(e) => {
                say(&format!("the subject stays in the middle: {e}"));
                return Vec::new();
            }
        };
        let xs = parse_aim(&answer);
        if xs.len() != n {
            say("the subject stays in the middle: the answer didn't give one place per frame");
            return Vec::new();
        }
        fractions
            .iter()
            .map(|f| f * total)
            .zip(steady(&xs))
            .collect()
    }

    /// The silences between lines cut (talk, not gameplay).
    pub fn with_pauses(mut self, on: bool) -> Self {
        self.pauses = on;
        self
    }

    /// The edit around the cut, on (the default) or off.
    pub fn with_montage(mut self, on: bool) -> Self {
        self.montage = on;
        self
    }

    /// The sounds the edit puts under its moves.
    pub fn with_sounds(mut self, kit: Option<crate::edit::Kit>) -> Self {
        self.sounds = kit;
        self
    }

    /// A stream's clips: the webcam on top, the channel's name and a card to follow it.
    pub fn with_stream(mut self, stream: Option<crate::render::Stream>) -> Self {
        self.layout.stream = stream;
        self
    }

    /// A look drawn by hand (Clipdeck's zoning), over the usual one and a stream's.
    pub fn with_template(mut self, template: Option<crate::template::Template>) -> Self {
        self.layout.template = template;
        self
    }

    /// Once the moments are picked, each clip's parts transcribed again with `t`: a cheap
    /// first pass to find the moments, a better one only where it shows.
    pub fn vocabulary(&self) -> &[String] {
        &self.vocabulary
    }

    /// Names (a streamer's, a game's) the captions spell this way, whatever the transcriber
    /// heard.
    pub fn with_vocabulary(mut self, words: Vec<String>) -> Self {
        self.vocabulary = words;
        self
    }

    pub fn with_clip_transcriber(mut self, t: Option<Box<dyn Transcriber>>) -> Self {
        self.clip_transcriber = t;
        self
    }

    /// `words` with each part of the moment transcribed again by the clip transcriber. Kept as
    /// they are when there is none, or when it fails (said, not fatal).
    fn clip_words(
        &self,
        video: &Path,
        words: &[Word],
        m: &Moment,
        language: &str,
        say: &dyn Fn(&str),
    ) -> Vec<Word> {
        let Some(t) = &self.clip_transcriber else {
            return words.to_vec();
        };
        // all the parts in one go: one request, and the same name for a voice in every part
        let parts: Vec<(f64, f64)> = m
            .segments
            .iter()
            .map(|s| ((s.start - 0.4).max(0.0), s.end + 0.4))
            .collect();
        let fresh = self.media.audio_parts(video, &parts).and_then(|audio| {
            let w = t.words(&audio, language);
            let _ = fs::remove_file(&audio);
            w
        });
        let fresh = match fresh {
            Ok(f) if !f.is_empty() => f,
            Ok(_) => return words.to_vec(),
            Err(e) => {
                say(&format!("kept the first transcript for this clip ({e})"));
                return words.to_vec();
            }
        };
        let mut out = words.to_vec();
        out.retain(|w| parts.iter().all(|&(a, b)| w.e <= a || w.s >= b));
        out.extend(back_in_source(fresh, &parts));
        out.sort_by(|x, y| x.s.total_cmp(&y.s));
        out
    }

    pub fn llm_name(&self) -> Option<String> {
        self.llm.as_ref().map(|l| l.name())
    }

    /// The video's words: its `.words.json` when there is one, else transcribed and saved.
    pub fn words(&self, video: &Path, language: &str, say: &dyn Fn(&str)) -> Result<Vec<Word>> {
        let path = words::path_for(video);
        if path.is_file() {
            let words = words::load(&path)?;
            let share = words::looped_share(&words);
            // saved by a whisper that repeated itself: worth the time to transcribe it again
            if share < REDO_LOOPED || self.transcriber.is_none() {
                return Ok(words);
            }
            say(&format!(
                "the saved transcript repeats itself ({:.0}% of it): transcribing again",
                share * 100.0
            ));
        }
        let t = self.transcriber.as_ref().ok_or_else(|| {
            Error::Setup(format!(
                "{} has no transcript yet and no transcriber is set up: set studio.transcriber (elevenlabs or whisper) or put a {} next to it",
                video.display(),
                path.file_name().unwrap_or_default().to_string_lossy()
            ))
        })?;
        say(&format!("transcribing with {}", t.name()));
        let length = self.media.duration(video)?;
        let parts = transcript_parts(length);
        let mut words = Vec::new();
        for (i, &(start, end)) in parts.iter().enumerate() {
            // a long video in parts: whoever runs hive sees it move, and a part that fails
            // says where
            if parts.len() > 1 {
                say(&format!("transcribing part {} of {}", i + 1, parts.len()));
            }
            let audio = if parts.len() > 1 {
                self.media.audio_part(video, start, end)?
            } else {
                self.media.audio(video)?
            };
            let got = t.words(&audio, language);
            let _ = fs::remove_file(&audio);
            words.extend(got?.into_iter().map(|mut w| {
                w.s += start;
                w.e += start;
                w
            }));
        }
        if words.is_empty() {
            return Err(Error::Transcribe {
                name: t.name(),
                message: "found no words: is there speech in this video?".into(),
            });
        }
        words::save(&path, &words)?;
        say(&format!(
            "{} words, saved to {}",
            words.len(),
            path.display()
        ));
        Ok(words)
    }

    /// A title for the LLM: the one fetched with the video (`<name>.meta.json`), else the
    /// file's name.
    pub fn title(video: &Path) -> String {
        let meta = video.with_extension("meta.json");
        fs::read_to_string(meta)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["title"].as_str().map(str::to_owned))
            .unwrap_or_else(|| {
                video
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            })
    }

    /// The LLM's moments, checked and best first: up to twice `count`, since some will not
    /// survive the frame check.
    pub fn moments(
        &self,
        video: &Path,
        words: &[Word],
        opts: &Options,
        say: &dyn Fn(&str),
    ) -> Result<Vec<Moment>> {
        let notes = self.notes(video, words, say)?;
        self.moments_from(video, &notes, opts, say)
    }

    /// The transcript with what the audience and the sound say written in: the chat's
    /// reactions, the viewers' clips, the parts watched again, the loud moments.
    pub fn notes(&self, video: &Path, words: &[Word], say: &dyn Fn(&str)) -> Result<Notes> {
        let clean = words::unlooped(words);
        let unclear = words.len().saturating_sub(clean.len());
        if unclear > 0 {
            say(&format!(
                "{unclear} words of the transcript repeat themselves: marked not understood"
            ));
        }
        let mut transcript = words::transcript(&clean);
        let chat = chat::load(video);
        if let Some(msgs) = &chat {
            let b = chat::bursts(msgs);
            say(&format!(
                "chat: {} messages, {} moments where it reacted",
                msgs.len(),
                b.len()
            ));
            transcript = chat::annotate(&transcript, &b);
        }
        let levels = match loud::load(video) {
            Some(l) => l,
            None => {
                say("listening for the loud moments");
                let l = self.media.levels(video).unwrap_or_default();
                loud::save(video, &l);
                l
            }
        };
        let peaks = loud::peaks(&levels);
        if !peaks.is_empty() {
            say(&format!(
                "{} loud moments (screams, laughs, scares)",
                peaks.len()
            ));
            transcript = chat::insert(&transcript, loud::lines(&peaks));
        }
        let clips = signals::viewer_clips(video);
        let replayed = signals::replayed(video);
        if !clips.is_empty() {
            say(&format!("{} clips made by the viewers", clips.len()));
        }
        if !replayed.is_empty() {
            say(&format!(
                "{} parts watched again on YouTube",
                replayed.len()
            ));
        }
        transcript = chat::insert(&transcript, signals::lines(&clips, &replayed));
        let about = match self.about(video, &transcript, &clips, say) {
            Ok(a) => a,
            Err(e) => {
                say(&format!(
                    "no first look at the video ({e}): picked without it"
                ));
                String::new()
            }
        };
        Ok(Notes {
            transcript,
            chat: chat.is_some(),
            loud: !peaks.is_empty(),
            audience: !clips.is_empty() || !replayed.is_empty(),
            about,
        })
    }

    /// What the video is (its game, its mood, what a good moment is in it), from frames across
    /// it, its title and its start: kept in `<video>.about.txt`. Empty without an LLM.
    pub fn about(
        &self,
        video: &Path,
        transcript: &str,
        clips: &[signals::ViewerClip],
        say: &dyn Fn(&str),
    ) -> Result<String> {
        let kept = video.with_extension("about.txt");
        if let Ok(text) = fs::read_to_string(&kept) {
            return Ok(text);
        }
        let Some(llm) = self.llm.as_ref() else {
            return Ok(String::new());
        };
        say(&format!("asking {} what the video is about", llm.name()));
        let duration = self.media.duration(video)?;
        let times: Vec<f64> = (0..6)
            .map(|i| duration * (0.08 + 0.168 * i as f64))
            .collect();
        let sheet = self.media.work_file("about.png")?;
        self.media.grid(video, &times, 3, 480, 270, &sheet)?;
        let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
        let start: String = transcript.chars().take(4000).collect();
        let viewers: Vec<&str> = clips
            .iter()
            .take(10)
            .map(|c| c.title.as_str())
            .filter(|t| !t.trim().is_empty())
            .collect();
        let text = format!(
            "Title: {}\n{}How it starts:\n{start}",
            Self::title(video),
            if viewers.is_empty() {
                String::new()
            } else {
                format!(
                    "Titles of clips its viewers made: {}\n",
                    viewers.join(" | ")
                )
            }
        );
        let about = llm
            .ask(prompt::ABOUT_SYSTEM, &[Part::Png(png), Part::Text(text)])?
            .trim()
            .to_owned();
        fs::write(&kept, &about).map_err(|e| Error::write(&kept, e))?;
        Ok(about)
    }

    pub fn moments_from(
        &self,
        video: &Path,
        notes: &Notes,
        opts: &Options,
        say: &dyn Fn(&str),
    ) -> Result<Vec<Moment>> {
        let llm = self.llm.as_ref().ok_or_else(|| {
            Error::Setup("no LLM set up: set studio.llm in hive's config, or let an MCP client pick the moments (hive_transcript, hive_frames, hive_make_clip)".into())
        })?;
        let duration = self.media.duration(video)?;
        let title = Self::title(video);
        // said here rather than in the rules, so a prompt of an account's own keeps them
        let mut system = prompt::pick_system_for(opts.genre, &opts.rules, &opts.guidelines);
        if notes.loud {
            system = format!("{system}\n\n{}", prompt::LOUD);
        }
        if notes.chat {
            system = format!("{system}\n\n{}", prompt::STREAM);
        }
        if notes.audience {
            system = format!("{system}\n\n{}", prompt::SIGNALS);
        }
        if !notes.about.trim().is_empty() {
            system = format!(
                "{system}\n\nAbout this video (from a first look at it):\n{}",
                notes.about.trim()
            );
        }
        let windows = windows(&notes.transcript, WINDOW_CHARS);
        let angles: Vec<Option<(&str, &str)>> = if opts.scouts > 1 {
            prompt::SCOUTS
                .iter()
                .take(opts.scouts)
                .map(|a| Some(*a))
                .collect()
        } else {
            vec![None]
        };
        let tasks: Vec<(usize, Option<(&str, &str)>)> = (0..windows.len())
            .flat_map(|w| angles.iter().map(move |a| (w, *a)))
            .collect();
        if angles.len() > 1 {
            let names: Vec<&str> = angles.iter().flatten().map(|a| a.0).collect();
            say(&format!(
                "{} scouts read the video at the same time ({}), with {}",
                angles.len(),
                names.join(", "),
                llm.name()
            ));
        } else if windows.len() == 1 {
            say(&format!("asking {} for the best moments", llm.name()));
        }
        let ask = if opts.count == 0 {
            None
        } else {
            Some((opts.count * 2).div_ceil(windows.len()) + 1)
        };
        let user = |w: usize| {
            prompt::pick_user(
                &title,
                &windows[w],
                ask,
                MOST.div_ceil(windows.len()) + 1,
                opts.min,
                opts.max,
            )
        };
        // the scouts read at the same time, a few at once: each waits minutes on the LLM
        let mut answers: Vec<(usize, Option<&str>, Result<String>)> = Vec::new();
        for chunk in tasks.chunks(SCOUTS_AT_ONCE) {
            if chunk.len() == 1 && windows.len() > 1 {
                say(&format!(
                    "asking {} about part {} of {}",
                    llm.name(),
                    chunk[0].0 + 1,
                    windows.len()
                ));
            }
            let done: Vec<_> = std::thread::scope(|scope| {
                let running: Vec<_> = chunk
                    .iter()
                    .map(|(w, angle)| {
                        let system = match angle {
                            Some((_, a)) => prompt::scout_system(&system, a),
                            None => system.clone(),
                        };
                        let text = user(*w);
                        let llm = llm.as_ref();
                        scope.spawn(move || llm.ask(&system, &[Part::Text(text)]))
                    })
                    .collect();
                running
                    .into_iter()
                    .zip(chunk)
                    .map(|(h, (w, angle))| {
                        let r = h.join().unwrap_or_else(|_| {
                            Err(Error::Llm {
                                name: llm.name(),
                                message: "a scout stopped halfway".into(),
                            })
                        });
                        (*w, angle.map(|a| a.0), r)
                    })
                    .collect()
            });
            answers.extend(done);
        }
        let mut found: Vec<(Moment, &str)> = Vec::new();
        let mut failed = 0;
        for (_, angle, answer) in answers {
            let parsed = answer.and_then(|a| {
                moment::parse(&a).map_err(|e| Error::Llm {
                    name: llm.name(),
                    message: format!("answered without usable moments ({e})"),
                })
            });
            let moments = match (parsed, angle) {
                (Ok(m), _) => m,
                // one scout lost is fewer moments, not a failed run
                (Err(e), Some(a)) => {
                    say(&format!("the \"{a}\" scout found nothing usable: {e}"));
                    failed += 1;
                    continue;
                }
                (Err(e), None) => return Err(e),
            };
            for m in moments {
                match m.validated(duration, opts.min, opts.max) {
                    Ok(mut m) => {
                        m.caption = moment::tidy_tags(&m.caption, &opts.guidelines);
                        found.push((m, angle.unwrap_or("")))
                    }
                    Err(why) => say(&format!("left out a moment: {why}")),
                }
            }
        }
        if failed > 0 && failed == tasks.len() {
            return Err(Error::Llm {
                name: llm.name(),
                message: "no scout came back with usable moments".into(),
            });
        }
        let conducted = angles.len() > 1 && found.len() > 1;
        let found = if conducted {
            // numbered once, as the scouts proposed them: every later step of a moment, the
            // conductor's included, carries the same number
            let agent = self.agent();
            let mut found = found;
            for (i, (m, scout)) in found.iter_mut().enumerate() {
                m.id = i as u32 + 1;
                self.events.moment(
                    "proposed",
                    by::SEARCHER,
                    &agent,
                    m,
                    serde_json::json!({"why": m.why, "scout": scout}),
                );
            }
            self.conduct(llm.as_ref(), &title, opts, found, say)
        } else {
            let mut found: Vec<Moment> = found.into_iter().map(|(m, _)| m).collect();
            found.sort_by(|a, b| b.score.total_cmp(&a.score));
            found
        };
        let mut out: Vec<Moment> = Vec::new();
        for m in found {
            if !out.iter().any(|o| o.overlaps(&m)) {
                out.push(m);
            }
        }
        // some won't survive the frame check: twice what was asked, or all the LLM found
        out.truncate(if opts.count == 0 {
            MOST * 2
        } else {
            opts.count * 2
        });
        if !conducted {
            let agent = self.agent();
            for (i, m) in out.iter_mut().enumerate() {
                m.id = i as u32 + 1;
                self.events.moment(
                    "proposed",
                    by::SEARCHER,
                    &agent,
                    m,
                    serde_json::json!({"why": m.why}),
                );
            }
        }
        Ok(out)
    }

    /// The conductor: all the scouts' moments at once, with the account's rules and numbers;
    /// back in the order it chose, without the ones it left out. Its answer unusable, the
    /// scouts' own scores decide, as with one scout.
    fn conduct(
        &self,
        llm: &dyn Llm,
        title: &str,
        opts: &Options,
        found: Vec<(Moment, &str)>,
        say: &dyn Fn(&str),
    ) -> Vec<Moment> {
        let most = if opts.count == 0 {
            MOST * 2
        } else {
            opts.count * 2
        };
        let listed: Vec<String> = found
            .iter()
            .enumerate()
            .map(|(i, (m, scout))| {
                format!(
                    "{}. [{scout}] {} ({:.0} s), {}, the scout's score {:.1}\nHook: {}\nWhy: {}",
                    i + 1,
                    m.segments_text(),
                    m.length(),
                    if m.kind.is_empty() {
                        "no kind"
                    } else {
                        m.kind.as_str()
                    },
                    m.score,
                    m.hook,
                    m.why
                )
            })
            .collect();
        say(&format!(
            "the conductor chooses among {} moments",
            found.len()
        ));
        let answer = llm.ask(
            &prompt::conductor_system(most),
            &[Part::Text(prompt::conductor_user(
                title,
                &opts.guidelines,
                &listed.join("\n\n"),
            ))],
        );
        let choice = answer.as_deref().ok().and_then(moment::parse_choice);
        let by_score = |found: Vec<(Moment, &str)>| {
            let mut v: Vec<Moment> = found.into_iter().map(|(m, _)| m).collect();
            v.sort_by(|a, b| b.score.total_cmp(&a.score));
            v
        };
        let Some((keep, drop)) = choice else {
            let why = match &answer {
                Err(e) => e.to_string(),
                Ok(_) => "an answer without a choice in it".into(),
            };
            say(&format!(
                "the conductor didn't choose ({why}): the scouts' scores decide"
            ));
            return by_score(found);
        };
        let agent = llm.name();
        let mut slots: Vec<Option<(Moment, &str)>> = found.into_iter().map(Some).collect();
        let mut kept = Vec::new();
        for (id, why) in &keep {
            let Some(slot) = (*id as usize).checked_sub(1).and_then(|i| slots.get_mut(i)) else {
                continue;
            };
            if let Some((mut m, scout)) = slot.take() {
                self.events.moment(
                    "chosen",
                    by::CONDUCTOR,
                    &agent,
                    &m,
                    serde_json::json!({"why": why, "scout": scout, "rank": kept.len() + 1}),
                );
                if !why.is_empty() {
                    m.why = format!("{} ({why})", m.why.trim_end_matches('.'));
                }
                kept.push(m);
            }
        }
        let reasons: std::collections::HashMap<u32, &str> =
            drop.iter().map(|(id, w)| (*id, w.as_str())).collect();
        let mut left = 0;
        for (i, slot) in slots.into_iter().enumerate() {
            if let Some((m, scout)) = slot {
                left += 1;
                let why = reasons
                    .get(&(i as u32 + 1))
                    .copied()
                    .unwrap_or("pas choisi");
                self.events.moment(
                    "left_out",
                    by::CONDUCTOR,
                    &agent,
                    &m,
                    serde_json::json!({"why": why, "scout": scout}),
                );
            }
        }
        say(&format!(
            "the conductor kept {} moments and left {left} out",
            kept.len()
        ));
        kept
    }

    /// Stories told over two clips, away from the moments already made: the LLM reads the
    /// transcript for stakes with an outcome right after, each part cut to the wanted length.
    pub fn teasers(
        &self,
        video: &Path,
        notes: &Notes,
        opts: &Options,
        taken: &[Moment],
        say: &dyn Fn(&str),
    ) -> Result<Vec<(Moment, Moment)>> {
        let Some(llm) = self.llm.as_ref() else {
            return Ok(vec![]);
        };
        let duration = self.media.duration(video)?;
        let title = Self::title(video);
        let used = if taken.is_empty() {
            String::new()
        } else {
            format!(
                "Already clipped, leave these times out: {}.",
                taken
                    .iter()
                    .map(Moment::segments_text)
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        };
        let mut system = prompt::TEASER_SYSTEM.to_owned();
        if notes.chat {
            system = format!("{system}\n\n{}", prompt::STREAM);
        }
        let windows = windows(&notes.transcript, WINDOW_CHARS);
        let mut found: Vec<(f64, Moment, Moment)> = Vec::new();
        for text in &windows {
            say(&format!("asking {} for two-part stories", llm.name()));
            let ask = opts.teasers.div_ceil(windows.len()) + 1;
            let answer = llm.ask(
                &system,
                &[Part::Text(prompt::teaser_user(
                    &title, text, ask, &used, opts.min, opts.max,
                ))],
            )?;
            for t in moment::parse_teasers(&answer) {
                let t = match self.check_teaser(llm.as_ref(), video, notes, t, say)? {
                    Some(t) => t,
                    None => continue,
                };
                match t.moments(duration, opts.min, opts.max) {
                    Ok((one, two)) => {
                        let clash = taken
                            .iter()
                            .chain(found.iter().flat_map(|f| [&f.1, &f.2]))
                            .any(|m| m.overlaps(&one) || m.overlaps(&two));
                        if clash {
                            say(&format!(
                                "left out the teaser \"{}\": already clipped",
                                t.hook1
                            ));
                        } else {
                            let caption = moment::tidy_tags(&one.caption, &opts.guidelines);
                            let one = Moment {
                                caption: caption.clone(),
                                ..one
                            };
                            let two = Moment { caption, ..two };
                            found.push((t.score, one, two));
                        }
                    }
                    Err(why) => say(&format!("left out the teaser \"{}\": {why}", t.hook1)),
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.truncate(opts.teasers);
        say(&format!("{} two-part stories kept", found.len()));
        Ok(found.into_iter().map(|(_, a, b)| (a, b)).collect())
    }

    /// A look at a teaser's frames: both parts the same story, part 1 stopping before the
    /// outcome, part 2 showing it. None: left out (said why); part 1 may come back shorter.
    fn check_teaser(
        &self,
        llm: &dyn Llm,
        video: &Path,
        notes: &Notes,
        mut t: moment::Teaser,
        say: &dyn Fn(&str),
    ) -> Result<Option<moment::Teaser>> {
        let across = |parts: &[Segment]| -> Vec<f64> {
            let (a, b) = (parts[0].start, parts[parts.len() - 1].end);
            (0..8)
                .map(|k| a + (b - a) * (k as f64 + 0.5) / 8.0)
                .collect()
        };
        let mut times = across(&t.part1);
        times.extend(across(&t.part2));
        let sheet = self.media.work_file("teaser.png")?;
        self.media.grid(video, &times, 4, 320, 180, &sheet)?;
        let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
        let said = |parts: &[Segment]| {
            parts
                .iter()
                .map(|s| notes.between(s.start, s.end))
                .collect::<Vec<_>>()
                .join("")
        };
        let list = |parts: &[Segment]| {
            parts
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let text = format!(
            "Part 1 \"{}\" ({}):\n{}\nPart 2 \"{}\" ({}):\n{}",
            t.hook1,
            list(&t.part1),
            said(&t.part1),
            t.hook2,
            list(&t.part2),
            said(&t.part2),
        );
        say(&format!("looking at the teaser \"{}\"", t.hook1));
        let answer = llm.ask(
            prompt::TEASER_CHECK_SYSTEM,
            &[Part::Png(png), Part::Text(text)],
        )?;
        let Some((keep, cliff, why)) = moment::parse_teaser_check(&answer) else {
            say(&format!(
                "left out the teaser \"{}\": unreadable look",
                t.hook1
            ));
            return Ok(None);
        };
        if !keep {
            say(&format!("left out the teaser \"{}\": {why}", t.hook1));
            return Ok(None);
        }
        if let Some(c) = cliff
            && let Some(last) = t.part1.last_mut()
            && c > last.start
            && c < last.end
        {
            say(&format!(
                "teaser \"{}\": part 1 stops at {} ({why})",
                t.hook1,
                crate::words::clock(c)
            ));
            last.end = c;
        }
        Ok(Some(t))
    }

    /// Times in the source across a moment: its start, its end, and evenly in between.
    pub fn frame_times(m: &Moment, count: usize) -> Vec<f64> {
        let len = m.length();
        let count = count.max(2);
        (0..count)
            .map(|i| {
                let f = 0.03 + 0.94 * i as f64 / (count - 1) as f64;
                source_time(&m.segments, f * len)
            })
            .collect()
    }

    /// Frames across a moment as one PNG.
    pub fn frames(&self, video: &Path, m: &Moment, count: usize, out: &Path) -> Result<()> {
        self.media.sheet(video, &Self::frame_times(m, count), out)
    }

    /// Too dark to see is left out without asking; then, if the LLM can look, it judges the
    /// frames (menus, maps, nothing happening).
    pub fn check(&self, video: &Path, m: &Moment, opts: &Options) -> Result<Verdict> {
        let times = Self::frame_times(m, 6);
        let mut dark = 0;
        if !opts.keep_dark {
            for t in &times {
                if self.media.light(video, *t)? < DARK {
                    dark += 1;
                }
            }
        }
        let dark = f64::from(dark) / times.len() as f64;
        if dark >= 0.5 {
            return Ok(Verdict {
                keep: false,
                reason: format!("too dark: {:.0} % of its frames are black", dark * 100.0),
                dark,
            });
        }
        let Some(llm) = self.llm.as_ref().filter(|_| opts.review) else {
            return Ok(Verdict {
                keep: true,
                reason: String::new(),
                dark,
            });
        };
        let sheet = self.media.work_file("review.png")?;
        self.media.sheet(video, &times, &sheet)?;
        let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
        let answer = llm.ask(
            if opts.keep_dark {
                prompt::REVIEW_SYSTEM_DARK_OK
            } else {
                prompt::REVIEW_SYSTEM
            },
            &[Part::Png(png), Part::Text(prompt::review_user(m))],
        )?;
        let (keep, reason) = parse_verdict(&answer);
        Ok(Verdict { keep, reason, dark })
    }

    /// The second look, one moment at a time: frames across it and around it, with what is
    /// said and what the audience did there. The LLM keeps the ones that tell a story, cuts them
    /// from their setup to their reaction and scores them; the best come first. Without an LLM
    /// or a review, only the dark check.
    pub fn judge(
        &self,
        video: &Path,
        notes: &Notes,
        moments: Vec<Moment>,
        opts: &Options,
        say: &dyn Fn(&str),
    ) -> Result<Vec<Moment>> {
        let llm = self.llm.as_ref().filter(|_| opts.review);
        let duration = self.media.duration(video)?;
        let looked = moments.len().min(JUDGED);
        let mut kept = Vec::new();
        for (i, m) in moments.into_iter().take(JUDGED).enumerate() {
            if !opts.keep_dark {
                let times = Self::frame_times(&m, 6);
                let mut dark = 0;
                for t in &times {
                    if self.media.light(video, *t)? < DARK {
                        dark += 1;
                    }
                }
                if dark * 2 >= times.len() {
                    say(&format!(
                        "left out \"{}\": too dark, {dark} of {} frames are black",
                        m.hook,
                        times.len()
                    ));
                    self.events.moment(
                        "left_out",
                        by::JUDGE,
                        "",
                        &m,
                        serde_json::json!({"why": format!("trop sombre : {dark} images sur {} sont noires", times.len())}),
                    );
                    continue;
                }
            }
            let Some(llm) = llm else {
                kept.push(m);
                continue;
            };
            say(&format!(
                "judging part {} of {}: \"{}\"",
                i + 1,
                looked,
                m.hook
            ));
            let agent = self.agent();
            self.events
                .moment("judging", by::JUDGE, &agent, &m, serde_json::json!({}));
            let span = m.span();
            let from = (span.start - BEFORE).max(0.0);
            let to = (span.end + AFTER).min(duration);
            let step = ((to - from) / STORY_FRAMES as f64).max(1.5);
            let times: Vec<f64> = (0..STORY_FRAMES)
                .map(|k| from + step * (k as f64 + 0.5))
                .take_while(|t| *t < to)
                .collect();
            let sheet = self.media.work_file("story.png")?;
            self.media.grid(video, &times, 4, 320, 180, &sheet)?;
            let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
            let system = if opts.keep_dark {
                format!("{}\n\n{}", prompt::STORY_SYSTEM, prompt::STORY_DARK_OK)
            } else {
                prompt::STORY_SYSTEM.to_owned()
            };
            let text = prompt::story_user(
                &m,
                from,
                to,
                &notes.between(from, to),
                &notes.about,
                opts.min,
                opts.max,
            );
            let answer = llm.ask(&system, &[Part::Png(png), Part::Text(text)])?;
            let Some(story) = moment::parse_story(&answer) else {
                say(&format!(
                    "kept \"{}\" as proposed: unreadable answer",
                    m.hook
                ));
                kept.push(m);
                continue;
            };
            if !story.keep {
                say(&format!("left out \"{}\": {}", m.hook, story.why));
                self.events.moment(
                    "left_out",
                    by::JUDGE,
                    &agent,
                    &m,
                    serde_json::json!({"why": story.why}),
                );
                continue;
            }
            if let Some(score) = story.score().filter(|s| *s < STORY_BAR) {
                say(&format!(
                    "left out \"{}\": too weak ({score:.1}/10), {}",
                    m.hook, story.why
                ));
                self.events.moment(
                    "left_out",
                    by::JUDGE,
                    &agent,
                    &m,
                    serde_json::json!({"why": story.why, "score": score, "bar": STORY_BAR}),
                );
                continue;
            }
            let mut better = m.clone();
            if !story.hook.is_empty() {
                better.hook = story.hook.clone();
            }
            if !story.why.is_empty() {
                better.why = story.why.clone();
            }
            if let Some(effects) = &story.effects {
                better.effects = crate::moment::keep_effects(effects.clone(), &better.segments);
            }
            better.tease = story.tease;
            better.punch = if opts.punchline {
                story.punch.clone()
            } else {
                None
            };
            better.keywords = story.keywords.clone();
            // the second look's scores rank the clips; a first pass score is out of 10 too
            better.score = story.score().unwrap_or(better.score);
            if !story.segments.is_empty() {
                let recut = Moment {
                    segments: story.segments.clone(),
                    ..better.clone()
                };
                match recut.validated(duration, opts.min, opts.max) {
                    Ok(r) => better = r,
                    Err(why) => say(&format!("kept the first cut of \"{}\": {why}", better.hook)),
                }
            }
            let Some(better) =
                self.follow_thread(llm.as_ref(), video, better, notes, duration, opts, "", say)?
            else {
                continue;
            };
            say(&format!(
                "kept \"{}\" ({:.1}/10, {:.0} s)",
                better.hook,
                better.score,
                better.length()
            ));
            self.events.moment(
                "kept",
                by::JUDGE,
                &agent,
                &better,
                serde_json::json!({
                    "why": better.why,
                    "punch": better.punch.as_ref().map(|p| &p.text),
                    "keywords": better.keywords,
                    "effects": better.effects.iter().map(|e| &e.kind).collect::<Vec<_>>(),
                }),
            );
            kept.push(better);
        }
        if llm.is_some() {
            kept.sort_by(|a, b| b.score.total_cmp(&a.score));
        }
        Ok(kept)
    }

    fn made_event(&self, clip: &Made) {
        self.events.moment(
            "made",
            by::EDIT,
            "",
            &clip.moment,
            serde_json::json!({
                "file": clip.file.file_name().map(|n| n.to_string_lossy().into_owned()),
                "seconds": (clip.seconds * 10.0).round() / 10.0,
            }),
        );
    }

    /// The finished clip watched by someone who never saw the stream: frames through it and
    /// what is said, nothing else. Something missing (the arrest the title promises, a jump
    /// they can't explain, an end before the outcome): the editor recuts it with what is said
    /// around it, and the viewer watches again; still not followed, or nothing worth it: the
    /// clip is left out. None: left out.
    #[allow(clippy::too_many_arguments)]
    fn viewed(
        &self,
        video: &Path,
        words: &[Word],
        notes: &Notes,
        clip: Made,
        opts: &Options,
        light: bool,
        say: &dyn Fn(&str),
    ) -> Result<Option<Made>> {
        let Some(llm) = self.llm.as_ref().filter(|_| opts.review) else {
            return Ok(Some(clip));
        };
        let mut clip = clip;
        // the first cut, kept aside while a recut is tried: the recut isn't always better
        let mut before: Option<(Made, PathBuf, String, f64)> = None;
        for round in 0..VIEWINGS {
            let Some(v) = self.watch(llm.as_ref(), &clip, words, opts.genre)? else {
                return Ok(Some(clip));
            };
            self.events.moment(
                "viewed",
                by::VIEWER,
                &llm.name(),
                &clip.moment,
                serde_json::json!({
                    "verdict": v.verdict,
                    "story": v.story,
                    "missing": v.missing,
                    "watch": v.watch,
                    "why": v.why,
                    "file": clip.file.file_name().map(|n| n.to_string_lossy().into_owned()),
                }),
            );
            // a clip a viewer would watch through keeps, a small miss and all
            let enough = v.verdict == "fix" && v.watch >= WATCHED;
            // the first cut was watched more willingly than its recut: that one goes out
            let worse = !v.good() && before.as_ref().is_some_and(|b| v.watch < b.3);
            let fine = enough && !worse && round + 1 == VIEWINGS;
            if v.good() || fine {
                say(&format!(
                    "a viewer got \"{}\" ({:.0}/10): {}",
                    clip.moment.hook, v.watch, v.story
                ));
                return self
                    .retitled(video, words, clip, &v.title, opts, say)
                    .map(Some);
            }
            let missed = if v.missing.is_empty() {
                v.why.clone()
            } else {
                v.missing.join("; ")
            };
            if v.verdict == "drop" || round + 1 == VIEWINGS {
                if let Some((first, title)) = put_back(before.take()) {
                    say(&format!(
                        "kept the first cut of \"{}\": its viewer liked the recut less",
                        first.moment.hook
                    ));
                    return self
                        .retitled(video, words, first, &title, opts, say)
                        .map(Some);
                }
                say(&format!(
                    "left out \"{}\": a viewer didn't follow it ({missed})",
                    clip.moment.hook
                ));
                set_aside(
                    &clip,
                    &format!("{}\n\nCe qu'il a compris : {}", missed, v.story),
                );
                self.set_aside_event(&clip, &missed);
                return Ok(None);
            }
            say(&format!(
                "recutting \"{}\": a viewer missed {missed}",
                clip.moment.hook
            ));
            let duration = self.media.duration(video)?;
            let note = prompt::viewer_note(&v.story, &v.missing);
            // a title that promised what isn't shown is rewritten to what is, not the clip dropped
            let mut moment = clip.moment.clone();
            if !v.title.is_empty()
                && v.title != moment.hook
                && (self.layout.stream.is_some() || !moment::first_person(&v.title))
            {
                say(&format!("retitled \"{}\" as \"{}\"", moment.hook, v.title));
                moment.hook = v.title.clone();
            }
            let Some(m) = self.follow_thread(
                llm.as_ref(),
                video,
                moment,
                notes,
                duration,
                opts,
                &note,
                say,
            )?
            else {
                if enough {
                    say(&format!(
                        "kept \"{}\" as it was cut: a viewer would watch it ({:.0}/10)",
                        clip.moment.hook, v.watch
                    ));
                    return self
                        .retitled(video, words, clip, &v.title, opts, say)
                        .map(Some);
                }
                set_aside(
                    &clip,
                    &format!("{missed}\n\nLe monteur n'a pas pu le recouper."),
                );
                self.set_aside_event(&clip, &missed);
                return Ok(None);
            };
            if enough {
                let copy = self.media.work_file("first-cut.mp4")?;
                if fs::copy(&clip.file, &copy).is_ok() {
                    before = Some((clip.clone(), copy, v.title.clone(), v.watch));
                }
            }
            let shown = self.clip_words(video, words, &m, &opts.language, say);
            // cut anew, staged anew: a longer cut played as it is lost what its director gave it
            let m = self.directed(video, &shown, m, &opts.language, &missed, light, say);
            clip = self.make(video, &shown, &m, &clip.file)?;
        }
        Ok(Some(clip))
    }

    /// The clip with the title its viewer says it delivers, when its own promised more: a small
    /// miss is forgiven, a title that lies isn't.
    fn retitled(
        &self,
        video: &Path,
        words: &[Word],
        clip: Made,
        title: &str,
        opts: &Options,
        say: &dyn Fn(&str),
    ) -> Result<Made> {
        // a streamer's own account may say "I"; a page of clips may not
        let ours = self.layout.stream.is_some() || !moment::first_person(title);
        if title.is_empty() || title == clip.moment.hook || !ours {
            return Ok(clip);
        }
        say(&format!("retitled \"{}\" as \"{title}\"", clip.moment.hook));
        let m = Moment {
            hook: title.to_owned(),
            ..clip.moment
        };
        let shown = self.clip_words(video, words, &m, &opts.language, say);
        self.make(video, &shown, &m, &clip.file)
    }

    fn set_aside_event(&self, clip: &Made, why: &str) {
        let name = clip
            .file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.events.moment(
            "set_aside",
            by::VIEWER,
            "",
            &clip.moment,
            serde_json::json!({"why": why, "file": format!("{SET_ASIDE}/{name}")}),
        );
    }

    /// One viewer's look at a finished clip: 16 frames through it and its words, in order.
    fn watch(
        &self,
        llm: &dyn Llm,
        clip: &Made,
        words: &[Word],
        genre: prompt::Genre,
    ) -> Result<Option<moment::Viewing>> {
        let times: Vec<f64> = (0..16)
            .map(|k| clip.seconds * (f64::from(k) + 0.5) / 16.0)
            .collect();
        let sheet = self.media.work_file("viewer.png")?;
        self.media.grid(&clip.file, &times, 8, 180, 320, &sheet)?;
        let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
        let said: Vec<String> = clip
            .moment
            .segments
            .iter()
            .map(|s| {
                words
                    .iter()
                    .filter(|w| w.s >= s.start && w.e <= s.end + 0.2)
                    .map(|w| w.w.trim())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|t| !t.is_empty())
            .collect();
        let text = format!(
            "The clip lasts {:.0} s. Its title, written on top: \"{}\".\n\nWhat is said in it, in order:\n{}",
            clip.seconds,
            clip.moment.hook,
            if said.is_empty() {
                "(nothing)".to_owned()
            } else {
                said.join("\n[cut]\n")
            }
        );
        let system = prompt::review_for(genre, prompt::VIEWER_SYSTEM);
        let answer = llm.ask(&system, &[Part::Png(png), Part::Text(text)])?;
        Ok(moment::parse_viewing(&answer))
    }

    /// The last look at a cut: its words read as its viewer hears them, part after part. A line
    /// about something the clip doesn't show (\"what I just saw\"), a reaction to a part that was
    /// cut, a question left open: the LLM recuts it from what is said around it, or it is left
    /// out. None: left out.
    #[allow(clippy::too_many_arguments)]
    fn follow_thread(
        &self,
        llm: &dyn Llm,
        video: &Path,
        mut m: Moment,
        notes: &Notes,
        duration: f64,
        opts: &Options,
        viewer: &str,
        say: &dyn Fn(&str),
    ) -> Result<Option<Moment>> {
        for _ in 0..=THREAD_ROUNDS {
            let heard: Vec<String> = m
                .segments
                .iter()
                .map(|s| notes.between(s.start, s.end))
                .collect();
            let span = m.span();
            let text = prompt::thread_user(
                &m,
                &heard,
                &notes.between((span.start - THREAD_BEFORE).max(0.0), span.start - 0.01),
                &notes.between(span.end + 0.01, span.end + THREAD_AFTER),
                opts.min,
                opts.max,
                viewer,
            );
            // what is on screen where each part starts and ends: a chase cut in the middle
            // reads fine in the words alone
            let mut times = Vec::new();
            for s in &m.segments {
                for t in [s.start - 2.0, s.start + 0.3, s.start + 2.5] {
                    times.push(t.clamp(0.0, (duration - 0.1).max(0.0)));
                }
                for t in [s.end - 2.0, s.end - 0.3, s.end + 2.5] {
                    times.push(t.clamp(0.0, (duration - 0.1).max(0.0)));
                }
            }
            let sheet = self.media.work_file("edges.png")?;
            let mut parts = Vec::new();
            if self
                .media
                .grid_of(video, &times, None, 3, 480, 270, &sheet)
                .is_ok()
                && let Ok(png) = fs::read(&sheet)
            {
                parts.push(Part::Png(png));
            }
            parts.push(Part::Text(text));
            let system = prompt::review_for(opts.genre, prompt::THREAD_SYSTEM);
            let answer = llm.ask(&system, &parts)?;
            let Some(thread) = moment::parse_thread(&answer) else {
                return Ok(Some(m));
            };
            if thread.ok {
                if !thread.story.is_empty() {
                    m.why = thread.story;
                }
                return Ok(Some(m));
            }
            let loose = thread.loose.join("; ");
            // the last recut is kept unless the editor drops it: each new cut turns up a new small
            // thread and none ever ends up perfect; the viewer still watches what is made
            if thread.drop || thread.segments.is_empty() {
                let why = if loose.is_empty() {
                    &thread.story
                } else {
                    &loose
                };
                say(&format!("left out \"{}\": hard to follow ({why})", m.hook));
                self.events.moment(
                    "left_out",
                    by::THREAD,
                    &llm.name(),
                    &m,
                    serde_json::json!({"why": why}),
                );
                return Ok(None);
            }
            let recut = Moment {
                segments: thread.segments,
                ..m.clone()
            };
            match recut.validated(duration, opts.min, opts.max) {
                Ok(r) => {
                    say(&format!("recut \"{}\" to tie its thread: {loose}", r.hook));
                    self.events.moment(
                        "recut",
                        by::THREAD,
                        &llm.name(),
                        &r,
                        serde_json::json!({"why": loose, "for_viewer": !viewer.is_empty()}),
                    );
                    m = r;
                }
                Err(why) => {
                    say(&format!(
                        "left out \"{}\": hard to follow ({loose}), and the fix {why}",
                        m.hook
                    ));
                    return Ok(None);
                }
            }
        }
        Ok(Some(m))
    }

    /// Where the cameras on the players are (a stream's webcam, two creators' face cams), as
    /// boxes of the video: the LLM looks at four frames across it. Kept in `<video>.cams.json`,
    /// asked once per video. Empty: none, or no LLM to ask.
    pub fn find_cams(&self, video: &Path, say: &dyn Fn(&str)) -> Result<Vec<[f64; 4]>> {
        let kept = video.with_extension("cams.json");
        if let Ok(text) = fs::read_to_string(&kept) {
            return Ok(parse_cams(&text));
        }
        let Some(llm) = self.llm.as_ref() else {
            say("no LLM to look for cameras: the clips are made without them");
            return Ok(Vec::new());
        };
        say(&format!("asking {} where the cameras are", llm.name()));
        let duration = self.media.duration(video)?;
        let mut parts = Vec::new();
        for (i, at) in [0.15, 0.4, 0.65, 0.9].iter().enumerate() {
            let out = self.media.work_file(&format!("cams{i}.png"))?;
            self.media.frame(video, duration * at, &out)?;
            parts.push(Part::Png(fs::read(&out).map_err(|e| Error::read(&out, e))?));
        }
        parts.push(Part::Text(
            "Four frames of the same video, in order. Where are the camera overlays?".into(),
        ));
        let cams = parse_cams(&llm.ask(prompt::CAMS_SYSTEM, &parts)?);
        let text = serde_json::json!({ "cams": cams }).to_string();
        fs::write(&kept, text).map_err(|e| Error::write(&kept, e))?;
        say(&match cams.len() {
            0 => "no camera on the players: the usual look".to_owned(),
            1 => "1 camera: it goes on top".to_owned(),
            n => format!("{n} cameras: side by side on top"),
        });
        Ok(cams)
    }

    /// The look for one clip: a camera found across the whole video is checked on the clip's own
    /// frames. A compilation of streamers, a cut to a menu or an ad moves the camera or drops
    /// it; a box of game where the face should be is worse than no camera, so a camera seen in
    /// fewer than 3 of 4 frames of the clip is left out of it.
    fn clip_layout(
        &self,
        video: &Path,
        played: &[Segment],
    ) -> Result<std::borrow::Cow<'_, Layout>> {
        use std::borrow::Cow;
        let boxes: Vec<[f64; 4]> = match (&self.layout.template, &self.layout.stream) {
            (Some(t), _) => t.camera_sources(),
            (None, Some(s)) => s.webcams.clone(),
            (None, None) => Vec::new(),
        };
        if boxes.is_empty() || self.llm.is_none() || played.is_empty() {
            return Ok(Cow::Borrowed(&self.layout));
        }
        let mut gone = Vec::new();
        for b in &boxes {
            if !self.camera_in_clip(video, played, *b)? {
                gone.push(*b);
            }
        }
        if gone.is_empty() {
            return Ok(Cow::Borrowed(&self.layout));
        }
        // the camera may only have moved: another streamer's, somewhere else in this clip
        let mut moved = Vec::new();
        for c in self.clip_cams(video, played)? {
            if !boxes.contains(&c) && self.camera_in_clip(video, played, c)? {
                moved.push(c);
            }
        }
        let mut layout = self.layout.clone();
        if let Some(t) = &self.layout.template {
            let mut t = t.clone();
            let mut still_gone = Vec::new();
            let mut found = moved.iter();
            for g in &gone {
                match found.next() {
                    Some(m) => {
                        for z in t.zones.iter_mut().filter(|z| z.source == Some(*g)) {
                            z.source = Some(*m);
                            z.face = None;
                        }
                    }
                    None => still_gone.push(*g),
                }
            }
            layout.template = Some(t.without_cameras(&still_gone));
        } else if let Some(s) = &self.layout.stream {
            let mut kept: Vec<[f64; 4]> = s
                .webcams
                .iter()
                .copied()
                .filter(|w| !gone.contains(w))
                .collect();
            kept.extend(moved);
            kept.truncate(crate::render::MOST_CAMS);
            layout.stream = if kept.is_empty() {
                None
            } else {
                Some(crate::render::Stream {
                    webcams: kept,
                    ..s.clone()
                })
            };
        }
        Ok(Cow::Owned(layout))
    }

    /// A part cut back where its camera's picture changes completely near its start or its
    /// end: in a compilation, that is the next streamer's moment, which the tail or a loose cut
    /// ran into. Inside the game the camera stays the same, so a cut in the game counts for
    /// nothing here.
    /// Each part without its dead air: the pieces of each, in order.
    fn without_pauses(
        &self,
        video: &Path,
        segments: &[Segment],
        words: &[Word],
        m: &Moment,
    ) -> Vec<Vec<Segment>> {
        let mut keep: Vec<f64> = m.effects.iter().map(|e| e.at).collect();
        keep.extend(m.punch.as_ref().map(|p| p.at));
        keep.extend(m.tease);
        // quiet: the game no louder than its usual there, so nothing is heard happening. Only
        // the seconds wholly inside the pause count: those around it hold the lines' voice
        let levels = crate::loud::load(video).unwrap_or_default();
        let span = m.span();
        let near: Vec<f64> = levels
            .iter()
            .filter(|l| l.0 >= span.start - 60.0 && l.0 <= span.end + 60.0)
            .map(|l| l.1)
            .filter(|&v| v > -60.0)
            .collect();
        let usual = if near.len() >= 10 {
            let mut sorted = near.clone();
            sorted.sort_by(f64::total_cmp);
            Some(sorted[sorted.len() / 2])
        } else {
            None
        };
        let quiet = |a: f64, b: f64| match usual {
            Some(u) => levels
                .iter()
                .filter(|l| l.0 >= a && l.0 + 1.0 <= b)
                .all(|l| l.1 <= u + 3.0),
            // no loudness kept: only long silences go
            None => b - a >= 1.2,
        };
        segments
            .iter()
            .map(|s| words::without_pauses(s, words, &keep, quiet))
            .collect()
    }

    /// The clip as its director wants it played: when a stretch is sped up, played again or
    /// held, its shots are joined into one video first, and everything after (captions,
    /// framing, sounds) works on that one, in its time.
    fn staged<'v>(
        &self,
        video: &'v Path,
        layout: &Layout,
        pieces: Vec<Vec<Segment>>,
        tease: Option<Segment>,
        words: Vec<Word>,
        m: &Moment,
    ) -> Result<Staged<'v>> {
        use crate::edit::Cue;
        use crate::stage;
        use std::borrow::Cow;
        let mut out = Staged {
            video: Cow::Borrowed(video),
            pieces,
            tease,
            words,
            moment: Moment {
                effects: m
                    .effects
                    .iter()
                    .filter(|e| !stage::is_staging(&e.kind))
                    .cloned()
                    .collect(),
                ..m.clone()
            },
            stage: stage::Stage::default(),
            cues: Vec::new(),
        };
        if !layout.is_full() || !m.effects.iter().any(|e| stage::is_staging(&e.kind)) {
            return Ok(out);
        }
        let lead = out.tease.as_ref().map_or(0.0, Segment::len);
        let story: Vec<Segment> = out.pieces.iter().flatten().copied().collect();
        let shots = stage::shots(&story, &m.effects, &out.words);
        out.stage = stage::stage(&shots, &m.effects);
        for n in out.stage.notes.iter_mut().chain(&mut out.stage.tags) {
            n.from += lead;
            n.to += lead;
        }
        for w in &mut out.stage.wide {
            w.0 += lead;
            w.1 += lead;
        }
        for l in &mut out.stage.looks {
            l.0 += lead;
            l.1 += lead;
        }
        out.cues
            .extend(out.stage.notes.iter().map(|n| (n.from, Cue::Punch)));
        out.cues
            .extend(out.stage.tags.iter().map(|n| (n.from, Cue::Cut)));
        if shots.iter().flatten().all(stage::Shot::plain) {
            return Ok(out);
        }
        let mut all: Vec<stage::Shot> = Vec::new();
        all.extend(out.tease.iter().map(|t| stage::Shot {
            start: t.start,
            end: t.end,
            speed: 1.0,
            hold: 0.0,
            again: false,
        }));
        all.extend(shots.iter().flatten());
        let reel = self.media.work_file("reel.mp4")?;
        self.media.reel(video, &all, &reel)?;
        let at = |t: f64| stage::clock(&shots, t).map(|c| c + lead);
        out.words = stage::heard(&shots, &out.words);
        for w in &mut out.words {
            w.s += lead;
            w.e += lead;
        }
        out.moment.effects = out
            .moment
            .effects
            .iter()
            .filter_map(|e| {
                Some(crate::moment::Effect {
                    at: at(e.at)?,
                    until: e.until.and_then(at),
                    ..e.clone()
                })
            })
            .collect();
        out.moment.punch = out
            .moment
            .punch
            .take()
            .and_then(|p| Some(crate::moment::Punch { at: at(p.at)?, ..p }));
        // the story's parts, each in one piece of the joined video
        let mut from = lead;
        let mut shots = shots.iter();
        out.pieces = out
            .pieces
            .iter()
            .map(|part| {
                part.iter()
                    .filter_map(|_| {
                        let len: f64 = shots.next()?.iter().map(stage::Shot::len).sum();
                        let s = Segment {
                            start: from,
                            end: from + len,
                        };
                        from += len;
                        Some(s)
                    })
                    .collect()
            })
            .collect();
        out.tease = out.tease.map(|t| Segment {
            start: 0.0,
            end: t.len(),
        });
        out.video = Cow::Owned(reel);
        Ok(out)
    }

    /// The director's look at a moment about to be cut: how each second of it should go by, what
    /// to write on it, the title that makes people stay. No LLM or no answer: as it was. `light`:
    /// its title and its cut only, no effects.
    #[allow(clippy::too_many_arguments)]
    pub fn directed(
        &self,
        video: &Path,
        words: &[Word],
        m: Moment,
        language: &str,
        missed: &str,
        light: bool,
        say: &dyn Fn(&str),
    ) -> Moment {
        let Some(llm) = self.llm.as_ref().filter(|_| {
            self.full
                && self.montage
                && self.layout.stream.is_none()
                && self.layout.template.is_none()
        }) else {
            return m;
        };
        let look = |times: &[f64]| -> Option<Vec<u8>> {
            let sheet = self.media.work_file("stage.png").ok()?;
            self.media.grid(video, times, 5, 384, 216, &sheet).ok()?;
            fs::read(&sheet).ok()
        };
        let length = m.length();
        let n = ((length / 1.5) as usize).clamp(12, 40);
        let Some(png) = look(&Self::frame_times(&m, n)) else {
            return m;
        };
        say(&format!(
            "asking {} how to stage \"{}\"",
            llm.name(),
            m.hook
        ));
        let said: String = m
            .segments
            .iter()
            .map(|s| words::timed(words, s.start, s.end))
            .collect::<Vec<_>>()
            .join("\n--- cut ---\n");
        let viewer = prompt::missed_note(missed);
        let mut note = viewer.clone();
        let system = if light {
            format!("{}\n\n{}", prompt::STAGE_SYSTEM, prompt::STAGE_LIGHT)
        } else {
            prompt::STAGE_SYSTEM.to_owned()
        };
        let mut best: Option<(Moment, Vec<crate::moment::Effect>, crate::stage::Direction)> = None;
        for _ in 0..2 {
            let answer = llm.ask(
                &system,
                &[
                    Part::Png(png.clone()),
                    Part::Text(prompt::stage_user(&m, &said, language) + &note),
                ],
            );
            let Some(mut d) = answer.ok().and_then(|a| crate::stage::parse(&a)) else {
                break;
            };
            if light {
                d.effects.clear();
            }
            let mut cut = m.clone();
            trim(&mut cut.segments, d.start, d.end);
            let asked = crate::stage::keep(d.effects.clone(), &cut.segments);
            let played: f64 = crate::stage::shots(&cut.segments, &asked, words)
                .iter()
                .flatten()
                .map(crate::stage::Shot::len)
                .sum();
            best = Some((cut, asked, d));
            if light || played <= STAGED_MOST {
                break;
            }
            note = viewer.clone() + &prompt::too_long(played);
        }
        let Some((mut better, mut asked, d)) = best else {
            say("no staging: the answer couldn't be read");
            return m;
        };
        // the instant to see again, to the fraction of a second: frames 1.5 s apart can't tell
        for e in asked.iter_mut().filter(|e| e.kind == "replay") {
            let (a, b) = (e.at - 2.0, e.until.unwrap_or(e.at) + 2.0);
            let step = ((b - a) / 30.0).max(0.2);
            let times: Vec<f64> = (0..30)
                .map(|k| (a + step * f64::from(k)).max(0.0))
                .take_while(|t| *t <= b)
                .collect();
            let Some(png) = look(&times) else { continue };
            let pinned = llm
                .ask(
                    prompt::PIN_SYSTEM,
                    &[Part::Png(png), Part::Text(prompt::pin_user(&d.why))],
                )
                .ok()
                .and_then(|a| crate::stage::parse_pin(&a));
            match pinned {
                Some(Some((from, to, x))) if to - from >= 0.4 && from >= a && to <= b + 0.3 => {
                    (e.at, e.until, e.x) = (from, Some(to), x);
                }
                // nothing to see again there after all
                Some(None) => e.until = None,
                _ => {}
            }
        }
        asked.retain(|e| e.kind != "replay" || e.until.is_some());
        better
            .effects
            .retain(|e| !crate::stage::is_staging(&e.kind));
        better.effects.append(&mut asked);
        if !d.title.is_empty() && d.title.chars().count() <= 60 && !moment::first_person(&d.title) {
            better.hook = d.title.clone();
        }
        self.events.moment(
            "staged",
            by::DIRECTOR,
            &self.agent(),
            &better,
            serde_json::json!({
                "why": d.why,
                "light": light,
                "effects": better.effects.iter().map(|e| &e.kind).collect::<Vec<_>>(),
            }),
        );
        better
    }

    /// The edit around the cut: punch ins between cuts, the face big where it reacts, the
    /// game brightened if dark, and the sounds. `beats` gains the reactions seen.
    #[allow(clippy::too_many_arguments)]
    fn montage(
        &self,
        video: &Path,
        layout: &Layout,
        played: &[Segment],
        pieces: &[Vec<Segment>],
        teased: bool,
        beats: &mut Vec<crate::template::Beat>,
        m: &Moment,
        words: &[Word],
        staged: &[(f64, crate::edit::Cue)],
    ) -> crate::edit::Montage {
        use crate::edit::Cue;
        let length: f64 = played.iter().map(Segment::len).sum();
        // where the parts meet, in clip time: the story's cuts, and the pauses' cuts
        let mut story_cuts = Vec::new();
        let mut cuts = Vec::new();
        let mut at = 0.0;
        if teased {
            at += played[0].len();
            story_cuts.push(at);
        }
        for (i, part) in pieces.iter().enumerate() {
            for (j, p) in part.iter().enumerate() {
                if at > 0.0 {
                    if j == 0 && i > 0 {
                        story_cuts.push(at);
                    }
                    cuts.push(at);
                }
                at += p.len();
            }
        }
        // the webcam's reactions: where the face moves most, shown big
        let cam_area = layout
            .stream
            .as_ref()
            .and_then(|st| st.webcams.first().copied())
            .or_else(|| {
                layout.template.as_ref().and_then(|t| {
                    t.zones
                        .iter()
                        .find(|z| z.name == "cam" && z.picture.is_none())
                        .and_then(|z| z.source)
                })
            });
        if let Some(cam) = cam_area {
            let mut motion = Vec::new();
            let mut at = 0.0;
            for s in played {
                if let Ok(found) = self.media.motion(video, s.start, s.end, cam) {
                    motion.extend(found.into_iter().map(|(t, v)| (at + t, v)));
                }
                at += s.len();
            }
            let seen = crate::edit::reactions(&motion, beats);
            beats.extend(seen);
        }
        let busy: Vec<(f64, f64)> = beats
            .iter()
            .filter(|b| matches!(b.kind.as_str(), "zoom" | "face" | "cam"))
            .map(|b| (b.from, b.to))
            .collect();
        // the gaps between two words, in clip time: where the framing may change
        let mut breaks = Vec::new();
        let mut at = 0.0;
        for s in played {
            let said: Vec<&Word> = words
                .iter()
                .filter(|w| w.s >= s.start && w.e <= s.end)
                .collect();
            breaks.extend(
                said.windows(2)
                    .map(|p| at + (p[0].e + p[1].s) / 2.0 - s.start),
            );
            at += s.len();
        }
        let punch_ins = crate::edit::punch_ins(&cuts, length, &busy, &breaks);
        // too dark to see on a phone: the brighter part of the frame stays dim
        let lights: Vec<f64> = played
            .iter()
            .map(|s| (s.start + s.end) / 2.0)
            .take(4)
            .filter_map(|t| self.media.light(video, t).ok())
            .collect();
        let lift = !lights.is_empty() && lights.iter().sum::<f64>() / (lights.len() as f64) < DIM;
        let sounds = match &self.sounds {
            Some(kit) => {
                let mut cues: Vec<(f64, Cue)> = vec![(0.05, Cue::Open)];
                cues.extend(story_cuts.iter().map(|&c| (c, Cue::Cut)));
                cues.extend(staged);
                for b in beats.iter() {
                    let cue = match b.kind.as_str() {
                        "zoom" => Cue::Peak,
                        "face" | "cam" => Cue::Face,
                        "scare" => Cue::Scare,
                        "payoff" => Cue::Payoff,
                        _ => continue,
                    };
                    cues.push((b.from, cue));
                }
                if let Some(p) = m.punch.as_ref() {
                    // the punch line's time in the clip, as the render places it
                    let mut at = 0.0;
                    for (k, s) in played.iter().enumerate() {
                        if (k > 0 || !teased) && p.at >= s.start && p.at < s.end {
                            cues.push((at + p.at - s.start, Cue::Punch));
                            break;
                        }
                        at += s.len();
                    }
                }
                let card = match &layout.template {
                    Some(t) => t.outro_seconds(),
                    None if layout.stream.as_ref().is_some_and(|s| s.channel.is_some()) => {
                        crate::render::END_CARD
                    }
                    None => 0.0,
                };
                if card > 0.0 {
                    cues.push((length, Cue::End));
                }
                let until = length + card;
                let seed = m.hook.bytes().map(usize::from).sum::<usize>();
                crate::edit::place(kit, &cues, until, seed)
            }
            None => Vec::new(),
        };
        crate::edit::Montage {
            punch_ins,
            sounds,
            lift,
        }
    }

    fn keep_to_one_scene(
        &self,
        video: &Path,
        layout: &Layout,
        segments: Vec<Segment>,
    ) -> Vec<Segment> {
        let cams: Vec<[f64; 4]> = match (&layout.template, &layout.stream) {
            (Some(t), _) => t.camera_sources(),
            (None, Some(s)) => s.webcams.clone(),
            (None, None) => Vec::new(),
        };
        let Some(cam) = cams.first().copied() else {
            return segments;
        };
        segments
            .into_iter()
            .map(|mut s| {
                const EDGE: f64 = 4.0;
                const LEAST: f64 = 3.0;
                let fps = crate::scene::FPS;
                let head = (s.start + EDGE).min(s.end);
                if let Ok(mut frames) = self.media.area_frames(video, s.start, head, cam) {
                    // looked at backwards, from inside the moment out to its start
                    frames.reverse();
                    if let Some(j) = crate::scene::switch(&frames) {
                        let start = s.start + (frames.len() - j) as f64 / fps;
                        if s.end - start > LEAST {
                            s.start = start;
                        }
                    }
                }
                let tail = (s.end - EDGE).max(s.start);
                if let Ok(frames) = self.media.area_frames(video, tail, s.end, cam)
                    && let Some(j) = crate::scene::switch(&frames)
                {
                    let end = tail + j as f64 / fps - 0.05;
                    if end - s.start > LEAST {
                        s.end = end;
                    }
                }
                s
            })
            .collect()
    }

    /// Around the words of each part, no flash of another scene: once the last word is said a
    /// part ends before the video cuts away, and it starts after a cut that comes before its
    /// first word. A cut under the words themselves is the video's own edit, and stays.
    fn within_its_scenes(
        &self,
        video: &Path,
        mut segments: Vec<Segment>,
        words: &[Word],
    ) -> Vec<Segment> {
        let cut = |from: f64, to: f64| {
            let frames = self
                .media
                .area_frames(video, from, to, [0.0, 0.0, 1.0, 1.0])
                .ok()?;
            let i = crate::scene::cut(&frames)?;
            Some(from + i as f64 / crate::scene::FPS)
        };
        for seg in &mut segments {
            let inside = |w: &&Word| w.s >= seg.start - 0.05 && w.s < seg.end - 0.05;
            let first = words.iter().find(inside).map(|w| w.s);
            // from inside the last word, not its end: whisper hears words up to 0.4 s late, and a
            // cut there falls in the silence after the line
            let said = words.iter().rev().find(inside).map(|w| w.s + 0.2);
            let from = said.unwrap_or(seg.end - TAIL).max(seg.start);
            if let Some(at) = cut(from, seg.end)
                && at - 0.1 - seg.start > 1.5
            {
                seg.end = (at - 0.1).min(seg.end);
            }
            if let Some(first) = first
                && let Some(at) = cut(seg.start, first + 0.2)
                && seg.end - at > 1.5
            {
                seg.start = at;
            }
        }
        segments
    }

    /// The cameras in one clip's own frames (four of them), when the one found across the video
    /// isn't there. Kept in `<video>.clipcams.json`.
    fn clip_cams(&self, video: &Path, played: &[Segment]) -> Result<Vec<[f64; 4]>> {
        let Some(llm) = self.llm.as_ref() else {
            return Ok(Vec::new());
        };
        let times = spread(played, &[0.12, 0.37, 0.62, 0.87]);
        let key = format!(
            "{:.1}-{:.1}",
            times.first().copied().unwrap_or(0.0),
            times.last().copied().unwrap_or(0.0)
        );
        let kept = video.with_extension("clipcams.json");
        let mut known: std::collections::BTreeMap<String, Vec<[f64; 4]>> =
            fs::read_to_string(&kept)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
        if let Some(c) = known.get(&key) {
            return Ok(c.clone());
        }
        let mut parts = Vec::new();
        for (i, t) in times.iter().enumerate() {
            let out = self.media.work_file(&format!("clipcams{i}.png"))?;
            self.media.frame(video, *t, &out)?;
            parts.push(Part::Png(fs::read(&out).map_err(|e| Error::read(&out, e))?));
        }
        parts.push(Part::Text(
            "Four frames of one short clip, in order. Where are the camera overlays?".into(),
        ));
        let cams = parse_cams(&llm.ask(prompt::CAMS_SYSTEM, &parts)?);
        known.insert(key, cams.clone());
        if let Ok(text) = serde_json::to_string(&known) {
            fs::write(&kept, text).map_err(|e| Error::write(&kept, e))?;
        }
        Ok(cams)
    }

    /// Whether the box shows a real webcam in this clip: the LLM sees it at four moments of it.
    /// Kept in `<video>.camcheck.json`; no answer: yes, as before.
    fn camera_in_clip(&self, video: &Path, played: &[Segment], b: [f64; 4]) -> Result<bool> {
        let Some(llm) = self.llm.as_ref() else {
            return Ok(true);
        };
        let first = played.iter().map(|s| s.start).fold(f64::MAX, f64::min);
        let last = played.iter().map(|s| s.end).fold(0.0, f64::max);
        let key = format!(
            "{:.4},{:.4},{:.4},{:.4}@{first:.1}-{last:.1}",
            b[0], b[1], b[2], b[3]
        );
        let kept = video.with_extension("camcheck.json");
        let mut known: std::collections::BTreeMap<String, bool> = fs::read_to_string(&kept)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        if let Some(seen) = known.get(&key) {
            return Ok(*seen);
        }
        let times = spread(played, &[0.12, 0.37, 0.62, 0.87]);
        let size = self.media.size(video)?;
        let (bw, bh) = (b[2] * f64::from(size.0), b[3] * f64::from(size.1));
        let tile_h = ((320.0 * bh / bw.max(1.0)) as u32).clamp(100, 560) / 2 * 2;
        let sheet = self.media.work_file("camcheck.png")?;
        if self
            .media
            .grid_of(video, &times, Some(b), 4, 320, tile_h, &sheet)
            .is_err()
        {
            return Ok(true);
        }
        let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
        let answer = llm.ask(
            prompt::CAM_CHECK_SYSTEM,
            &[
                Part::Png(png),
                Part::Text("Four moments of the clip, left to right.".into()),
            ],
        )?;
        let seen = moment::parse_webcam_seen(&answer).is_none_or(|v| {
            let yes = v.iter().filter(|s| **s).count();
            yes * 4 >= v.len() * 3
        });
        known.insert(key, seen);
        if let Ok(text) = serde_json::to_string(&known) {
            fs::write(&kept, text).map_err(|e| Error::write(&kept, e))?;
        }
        Ok(seen)
    }

    /// Each camera box moved onto the overlay's own edges, a few pixels off as found or drawn:
    /// else a sliver of the game shows beside the face. Read on five frames across the video,
    /// kept in `<video>.edges.json`. A box with no clear edge stays as it was.
    pub fn snap_cams(&self, video: &Path, boxes: &[[f64; 4]]) -> Result<Vec<[f64; 4]>> {
        let kept = video.with_extension("edges.json");
        let mut known: std::collections::BTreeMap<String, [f64; 4]> = fs::read_to_string(&kept)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let (vw, vh) = self.media.size(video)?;
        let duration = self.media.duration(video)?;
        let mut out = Vec::new();
        let mut changed = false;
        for b in boxes {
            let key = format!("{:.4},{:.4},{:.4},{:.4}", b[0], b[1], b[2], b[3]);
            if let Some(s) = known.get(&key) {
                out.push(*s);
                continue;
            }
            let (fw, fh) = (f64::from(vw), f64::from(vh));
            let reach = (fw.min(fh) * 0.025).round().max(4.0);
            let x0 = (b[0] * fw - reach).max(0.0).floor() as u32;
            let y0 = (b[1] * fh - reach).max(0.0).floor() as u32;
            let x1 = ((b[0] + b[2]) * fw + reach + 1.0).min(fw).ceil() as u32;
            let y1 = ((b[1] + b[3]) * fh + reach + 1.0).min(fh).ceil() as u32;
            let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
            let mut frames = Vec::new();
            for f in [0.1, 0.3, 0.5, 0.7, 0.9] {
                frames.push(self.media.gray(video, duration * f, x0, y0, w, h)?);
            }
            let region = crate::edges::Region {
                width: w as usize,
                height: h as usize,
                frames,
            };
            let inner = [
                (b[0] * fw).round() as usize - x0 as usize,
                (b[1] * fh).round() as usize - y0 as usize,
                ((b[0] + b[2]) * fw).round() as usize - x0 as usize,
                ((b[1] + b[3]) * fh).round() as usize - y0 as usize,
            ];
            let [l, t, r, bt] = crate::edges::snap(&region, inner, reach as usize);
            let snapped = [
                (x0 as f64 + l as f64) / fw,
                (y0 as f64 + t as f64) / fh,
                (r - l) as f64 / fw,
                (bt - t) as f64 / fh,
            ];
            known.insert(key, snapped);
            changed = true;
            out.push(snapped);
        }
        if changed && let Ok(text) = serde_json::to_string(&known) {
            fs::write(&kept, text).map_err(|e| Error::write(&kept, e))?;
        }
        Ok(out)
    }

    /// The template's cameras snapped to their edges (see [`Self::snap_cams`]).
    pub fn snap_template(&self, video: &Path, t: &mut crate::template::Template) -> Result<()> {
        for z in t.zones.iter_mut() {
            let Some(src) = z.source.filter(|_| z.picture.is_none() && z.name != "game") else {
                continue;
            };
            if let Some(s) = self.snap_cams(video, &[src])?.first() {
                z.source = Some(*s);
            }
        }
        Ok(())
    }

    /// Where the face is in each camera of the template (cam, guest): the clip keeps it in the
    /// middle of its place and can push in on it. The LLM looks once per camera box, kept in
    /// `<video>.faces.json`; without an LLM, the cameras stay centred on their box.
    pub fn find_faces(
        &self,
        video: &Path,
        t: &mut crate::template::Template,
        say: &dyn Fn(&str),
    ) -> Result<()> {
        let size = self.media.size(video)?;
        t.video_size = Some(size);
        let Some(llm) = self.llm.as_ref() else {
            return Ok(());
        };
        let kept = video.with_extension("faces.json");
        let mut known: std::collections::BTreeMap<String, Option<[f64; 2]>> =
            fs::read_to_string(&kept)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
        let duration = self.media.duration(video)?;
        let mut asked = false;
        for z in t.zones.iter_mut() {
            let Some(src) = z.source.filter(|_| z.picture.is_none() && z.name != "game") else {
                continue;
            };
            let key = format!("{:.4},{:.4},{:.4},{:.4}", src[0], src[1], src[2], src[3]);
            if !known.contains_key(&key) {
                say(&format!(
                    "asking {} where the face is in the {} camera",
                    llm.name(),
                    z.name
                ));
                let (bw, bh) = (src[2] * f64::from(size.0), src[3] * f64::from(size.1));
                let tile_h = ((360.0 * bh / bw.max(1.0)) as u32).clamp(120, 640) / 2 * 2;
                let sheet = self.media.work_file("faces.png")?;
                let times: Vec<f64> = [0.2, 0.5, 0.8].iter().map(|f| duration * f).collect();
                self.media
                    .grid_of(video, &times, Some(src), 3, 360, tile_h, &sheet)?;
                let png = fs::read(&sheet).map_err(|e| Error::read(&sheet, e))?;
                let answer = llm.ask(
                    prompt::FACE_SYSTEM,
                    &[
                        Part::Png(png),
                        Part::Text("Where is the face in this camera picture?".into()),
                    ],
                )?;
                known.insert(key.clone(), parse_face(&answer));
                asked = true;
            }
            z.face = known
                .get(&key)
                .copied()
                .flatten()
                .map(|[fx, fy]| [src[0] + fx * src[2], src[1] + fy * src[3]]);
        }
        if asked && let Ok(text) = serde_json::to_string(&known) {
            fs::write(&kept, text).map_err(|e| Error::write(&kept, e))?;
        }
        Ok(())
    }

    /// A video's "Video analysis" read off pictures of the phone's screen (top first, then
    /// scrolled down). None: no LLM set up, or the pictures held nothing to read.
    pub fn read_insights(
        &self,
        shots: &[Vec<u8>],
    ) -> Result<Option<crate::insights::VideoInsights>> {
        let Some(llm) = self.llm.as_ref() else {
            return Ok(None);
        };
        if shots.is_empty() {
            return Ok(None);
        }
        let mut parts: Vec<Part> = shots.iter().map(|p| Part::Png(p.clone())).collect();
        parts.push(Part::Text(
            "Pictures of one video's analysis on the phone, top to bottom.".into(),
        ));
        Ok(crate::insights::parse(
            &llm.ask(crate::insights::SYSTEM, &parts)?,
        ))
    }

    /// Cut the clip.
    pub fn make(&self, video: &Path, words: &[Word], m: &Moment, out: &Path) -> Result<Made> {
        let duration = self.media.duration(video)?;
        let segments = words::settle(
            &words::to_sentence_end(
                &words::tighten(
                    &words::from_sentence_start(&crate::moment::played_through(&m.segments), words),
                    words,
                    0.15,
                ),
                words,
            ),
            words,
            TAIL,
            duration,
        );
        let segments = self.within_its_scenes(video, segments, words);
        if segments.is_empty() {
            return Err(Error::Input(
                "nothing left once the silences are cut".into(),
            ));
        }
        let mut words = words.to_vec();
        words::fix_numbers(&mut words);
        words::drop_fillers(&mut words);
        words::spell(&mut words, &self.vocabulary);
        if let Some(dir) = out.parent() {
            fs::create_dir_all(dir).map_err(|e| Error::write(dir, e))?;
        }
        let layout = self.clip_layout(video, &segments)?;
        let layout =
            if self.full && self.montage && layout.stream.is_none() && layout.template.is_none() {
                std::borrow::Cow::Owned(layout.into_owned().staged())
            } else {
                layout
            };
        let segments = self.keep_to_one_scene(video, &layout, segments);
        // the dead air between lines cut, never at a peak or under the game's noise; where the
        // story's own parts meet is a cut the edit marks (a sound), not where a pause went
        let pieces = if self.montage && self.pauses && layout.template.is_none() {
            self.without_pauses(video, &segments, &words, m)
        } else {
            segments.iter().map(|s| vec![*s]).collect()
        };
        let tease = m.tease.and_then(|t| teaser(t, &segments));
        let Staged {
            video: source,
            pieces,
            tease,
            words,
            moment: played_as,
            stage,
            cues,
        } = self.staged(video, &layout, pieces, tease, words, m)?;
        let (video, asked, m) = (&*source, m, &played_as);
        let story: Vec<Segment> = pieces.iter().flatten().copied().collect();
        let mut beats = crate::template::beats(&m.effects, &story);
        // the peak first, then the story from its setup: the effects move on with the story
        let mut played = story.clone();
        if let Some(t) = &tease {
            for b in &mut beats {
                b.from += t.len();
                b.to += t.len();
            }
            played.insert(0, *t);
        }
        // the instant seen again is seen closer
        beats.extend(stage.tags.iter().filter(|t| t.text == "REPLAY").map(|t| {
            crate::template::Beat {
                kind: "zoom".into(),
                from: t.from,
                to: t.to,
                size: 0.0,
            }
        }));
        let montage = if self.montage {
            self.montage(
                video,
                &layout,
                &played,
                &pieces,
                tease.is_some(),
                &mut beats,
                m,
                &words,
                &cues,
            )
        } else {
            crate::edit::Montage::default()
        };
        // the punch line in clip time: in the first part that says it, past the opening peak
        let kept = crate::moment::keep_punch(m.punch.clone(), &story);
        // a filmed video: the slice follows its subject, and is taller for it
        let follow =
            (self.aim && layout.stream.is_none() && layout.template.is_none()) || layout.is_full();
        let aim = if follow {
            self.aim_at(video, &played, &|_| {})
        } else {
            Vec::new()
        };
        let aim = crate::stage::looking(aim, &stage.looks);
        let layout = if aim.is_empty() || layout.is_full() {
            layout
        } else {
            std::borrow::Cow::Owned(Layout {
                zoom: AIM_ZOOM,
                ..layout.into_owned()
            })
        };
        let punch = kept.as_ref().and_then(|p| {
            let skip = usize::from(tease.is_some());
            let mut at = played.iter().take(skip).map(Segment::len).sum::<f64>();
            for s in played.iter().skip(skip) {
                if p.at >= s.start && p.at < s.end {
                    return Some(crate::render::PunchShown::new(at + p.at - s.start, &p.text));
                }
                at += s.len();
            }
            None
        });
        self.media.render(
            video,
            &played,
            &words,
            &m.hook,
            &layout,
            &beats,
            &montage,
            punch.as_ref(),
            &m.keywords,
            &aim,
            &stage,
            out,
        )?;
        let seconds = self.media.duration(out)?;
        Ok(Made {
            file: out.to_path_buf(),
            seconds,
            moment: Moment {
                segments,
                tease: tease.map(|_| asked.tease).unwrap_or_default(),
                ..asked.clone()
            },
        })
    }

    /// The whole pipeline: the clips land in `out_dir` with their `captions.md` (`## <file>`
    /// sections, what clipkit and Clipdeck read) and `moments.json`.
    pub fn auto(
        &self,
        video: &Path,
        out_dir: &Path,
        opts: &Options,
        say: &dyn Fn(&str),
    ) -> Result<Vec<Made>> {
        self.events.start(&out_dir.join(EVENTS));
        let words = self.words(video, &opts.language, say)?;
        let notes = self.notes(video, &words, say)?;
        let moments = self.moments_from(video, &notes, opts, say)?;
        if moments.is_empty() {
            return Err(Error::Llm {
                name: self.llm_name().unwrap_or_default(),
                message: "found no moment worth a clip".into(),
            });
        }
        let proposed = moments.len();
        say(&format!("{proposed} moments proposed"));
        let judged = self.judge(video, &notes, moments, opts, say)?;
        // the second look recuts: two moments apart when proposed can end up on the same scene
        let mut kept: Vec<Moment> = Vec::new();
        for m in judged {
            match kept.iter().find(|k| k.overlaps(&m)) {
                Some(k) => {
                    say(&format!(
                        "left out \"{}\": the same scene as \"{}\"",
                        m.hook, k.hook
                    ));
                    self.events.moment(
                        "left_out",
                        by::JUDGE,
                        "",
                        &m,
                        serde_json::json!({"why": format!("même scène que « {} »", k.hook)}),
                    );
                }
                None => kept.push(m),
            }
        }
        let left_out = proposed - kept.len();
        let mut made = Vec::new();
        // every other clip plays plain, the first of one video in two: a page's numbers then say
        // whether the effects bring anything
        let first_plain = Self::title(video).bytes().map(usize::from).sum::<usize>() % 2;
        for (k, m) in kept.into_iter().enumerate() {
            let light = k % 2 != first_plain;
            if made.len() >= if opts.count == 0 { MOST } else { opts.count } {
                break;
            }
            let file = out_dir.join(format!("{:02}-{}.mp4", made.len() + 1, slug(&m.hook)));
            say(&format!("making \"{}\" ({:.0} s)", m.hook, m.length()));
            self.events
                .moment("making", by::EDIT, "", &m, serde_json::json!({}));
            let shown = self.clip_words(video, &words, &m, &opts.language, say);
            let m = self.directed(video, &shown, m, &opts.language, "", light, say);
            let clip = self.make(video, &shown, &m, &file)?;
            // a viewer who never saw the stream watches it before it is kept
            let Some(clip) = self.viewed(video, &words, &notes, clip, opts, light, say)? else {
                continue;
            };
            write_caption(out_dir, &clip, &Self::title(video))?;
            self.made_event(&clip);
            made.push(clip);
        }
        if opts.teasers > 0 {
            let taken: Vec<Moment> = made.iter().map(|c| c.moment.clone()).collect();
            let pairs = self.teasers(video, &notes, opts, &taken, say)?;
            let first = made.len();
            for (i, (one, two)) in pairs.into_iter().enumerate() {
                let base = format!("{:02}-{}", first + i + 1, slug(&one.hook));
                for (n, part) in [(1, one), (2, two)] {
                    let file = out_dir.join(format!("{base}-part{n}.mp4"));
                    say(&format!(
                        "making teaser part {n} \"{}\" ({:.0} s)",
                        part.hook,
                        part.length()
                    ));
                    self.events.moment(
                        "making",
                        by::EDIT,
                        "",
                        &part,
                        serde_json::json!({"part": n}),
                    );
                    let shown = self.clip_words(video, &words, &part, &opts.language, say);
                    let clip = self.make(video, &shown, &part, &file)?;
                    write_caption(out_dir, &clip, &Self::title(video))?;
                    self.made_event(&clip);
                    made.push(clip);
                }
            }
        }
        if made.is_empty() {
            return Err(Error::Input(format!(
                "no clip made: the {} moments found were all left out (see why above)",
                left_out
            )));
        }
        let manifest = out_dir.join("moments.json");
        let text = serde_json::to_string_pretty(&made).map_err(|e| Error::write(&manifest, e))?;
        fs::write(&manifest, text).map_err(|e| Error::write(&manifest, e))?;
        Ok(made)
    }
}

/// The folder clips a viewer didn't follow go to, beside the others ("_": Clipdeck doesn't list
/// it as clips to post): a person can still
/// watch them and judge the viewer.
pub const SET_ASIDE: &str = "_mis-de-cote";

/// The first cut of a clip back in its place, when there was one worth keeping.
fn put_back(before: Option<(Made, PathBuf, String, f64)>) -> Option<(Made, String)> {
    let (made, copy, title, _) = before?;
    fs::copy(copy, &made.file).ok()?;
    Some((made, title))
}

/// A clip a viewer didn't follow moved to `SET_ASIDE`, with why in a text file beside it.
fn set_aside(clip: &Made, why: &str) {
    let (Some(dir), Some(name)) = (clip.file.parent(), clip.file.file_name()) else {
        return;
    };
    let aside = dir.join(SET_ASIDE);
    // best effort: a clip that can't be moved stays out of the list anyway
    if fs::create_dir_all(&aside).is_ok() && fs::rename(&clip.file, aside.join(name)).is_ok() {
        let _ = fs::write(
            aside.join(name).with_extension("txt"),
            format!("{}\n\n{why}\n", clip.moment.hook),
        );
    } else {
        let _ = fs::remove_file(&clip.file);
    }
}

/// Words heard in the parts played back to back, at their times in the source.
fn back_in_source(words: Vec<Word>, parts: &[(f64, f64)]) -> Vec<Word> {
    let mut starts = Vec::with_capacity(parts.len());
    let mut at = 0.0;
    for (a, b) in parts {
        starts.push(at);
        at += b - a;
    }
    words
        .into_iter()
        .filter_map(|w| {
            let i = starts.iter().rposition(|&o| w.s >= o - 0.05)?;
            let (a, b) = parts[i];
            let shift = a - starts[i];
            Some(Word {
                s: (w.s + shift).max(a),
                e: (w.e + shift).min(b),
                ..w
            })
        })
        .collect()
}

/// The boxes in the LLM's answer that make sense as cameras; anything else is dropped rather
/// than guessed.
/// The face's point in a camera picture, fractions of it; None: no face, or nonsense.
fn parse_face(answer: &str) -> Option<[f64; 2]> {
    let start = answer.find('{')?;
    let end = answer.rfind('}')?;
    let v: Value = serde_json::from_str(answer.get(start..=end)?).ok()?;
    let p = v.get("face")?.as_array()?;
    let (x, y) = (p.first()?.as_f64()?, p.get(1)?.as_f64()?);
    ((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some([x, y])
}

/// A look at the frames every this many seconds of the clip, to follow its subject.
const AIM_EVERY: f64 = 1.5;
/// A clip is never cut under this by its director.
const SHORTEST: f64 = 12.0;
/// Played longer than this, its director is asked once more to tighten it.
const STAGED_MOST: f64 = 31.0;

/// The clip opening later and ending earlier, never under [`SHORTEST`].
fn trim(segments: &mut [Segment], start: Option<f64>, end: Option<f64>) {
    let length = |s: &[Segment]| s.iter().map(Segment::len).sum::<f64>();
    let all = length(segments);
    if let (Some(start), Some(first)) = (start, segments.first_mut())
        && start > first.start
        && first.end - start > 3.0
        && all - (start - first.start) >= SHORTEST
    {
        first.start = start;
    }
    let all = length(segments);
    if let (Some(end), Some(last)) = (end, segments.last_mut())
        && end < last.end
        && end - last.start > 3.0
        && all - (last.end - end) >= SHORTEST
    {
        last.end = end;
    }
}
/// Frames in one look at most: past it, further apart.
const AIM_MOST: usize = 36;
/// How much taller than a full-width 16:9 band a followed subject's slice is: about half the
/// frame's width shows.
const AIM_ZOOM: f64 = 1.75;
/// How far the subject moves before the picture follows: under it, a steady frame.
const AIM_STEADY: f64 = 0.08;

fn parse_aim(answer: &str) -> Vec<f64> {
    let (Some(a), Some(b)) = (answer.find('{'), answer.rfind('}')) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&answer[a..=b.max(a)]) else {
        return Vec::new();
    };
    v.get("x")
        .and_then(Value::as_array)
        .map(|xs| {
            xs.iter()
                .map(|x| x.as_f64().unwrap_or(0.5).clamp(0.0, 1.0))
                .collect()
        })
        .unwrap_or_default()
}

/// The subject's places with one-frame mistakes dropped (a median of three) and small moves
/// held, so the picture doesn't drift with every gesture.
fn steady(xs: &[f64]) -> Vec<f64> {
    let n = xs.len();
    let median: Vec<f64> = (0..n)
        .map(|i| {
            let mut w = [xs[i.saturating_sub(1)], xs[i], xs[(i + 1).min(n - 1)]];
            w.sort_by(f64::total_cmp);
            w[1]
        })
        .collect();
    let mut at = median.first().copied().unwrap_or(0.5);
    median
        .into_iter()
        .map(|x| {
            if (x - at).abs() > AIM_STEADY {
                at = x;
            }
            at
        })
        .collect()
}

/// Times of the video at these fractions of what the clip plays, its parts end to end.
fn spread(played: &[Segment], fractions: &[f64]) -> Vec<f64> {
    let total: f64 = played.iter().map(|s| s.end - s.start).sum();
    let mut times = Vec::new();
    for f in fractions {
        let mut left = total * f;
        for s in played {
            let len = s.end - s.start;
            if left <= len {
                times.push(s.start + left);
                break;
            }
            left -= len;
        }
    }
    times
}

#[cfg(test)]
mod aim_tests {
    use super::*;

    #[test]
    fn the_subjects_place_holds_still_and_skips_one_frame_mistakes() {
        assert_eq!(
            parse_aim("ok {\"x\": [0.2, 1.4, \"?\"]}"),
            vec![0.2, 1.0, 0.5]
        );
        let xs = steady(&[0.5, 0.52, 0.9, 0.48, 0.5, 0.7, 0.72, 0.71]);
        assert_eq!(
            xs[..5],
            [0.5; 5],
            "a jump on one frame is a mistake, a small move is held"
        );
        assert!(xs[5..].iter().all(|x| (x - 0.7).abs() < 1e-9), "{xs:?}");
    }
}

pub fn parse_cams(answer: &str) -> Vec<[f64; 4]> {
    let (Some(a), Some(b)) = (answer.find('{'), answer.rfind('}')) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&answer[a..=b.max(a)]) else {
        return Vec::new();
    };
    let mut out: Vec<[f64; 4]> = v["cams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let n: Vec<f64> = b.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
            let [x, y, w, h] = n[..] else { return None };
            crate::render::check_box([x, y, w, h]).ok()
        })
        .take(crate::render::MOST_CAMS)
        .collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

/// Where in the source a time of the clip falls (parts back to back).
fn source_time(segments: &[Segment], mut t: f64) -> f64 {
    for s in segments {
        if t <= s.len() {
            return s.start + t;
        }
        t -= s.len();
    }
    segments.last().map_or(0.0, |s| s.end - 0.05)
}

/// A transcript cut into parts of at most `max` characters, on line ends.
fn windows(transcript: &str, max: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for line in transcript.lines() {
        let cur = out.last_mut().expect("never empty");
        if !cur.is_empty() && cur.len() + line.len() > max {
            out.push(String::new());
        }
        let cur = out.last_mut().expect("never empty");
        cur.push_str(line);
        cur.push('\n');
    }
    out
}

fn parse_verdict(answer: &str) -> (bool, String) {
    let json = answer
        .find('{')
        .and_then(|s| answer[s..].rfind('}').map(|e| &answer[s..=s + e]))
        .and_then(|t| serde_json::from_str::<Value>(t).ok());
    match json {
        Some(v) => (
            v["keep"].as_bool().unwrap_or(true),
            v["reason"].as_str().unwrap_or("").to_owned(),
        ),
        // unreadable: make it, a person still looks before posting
        None => (true, String::new()),
    }
}

/// A file name from a hook: "Quand t'as 6 étoiles" → "quand-t-as-6-etoiles".
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(fold) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_owned();
    if out.is_empty() { "clip".into() } else { out }
}

fn fold(c: char) -> Vec<char> {
    let base = match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ÿ' => 'y',
        'À' | 'Â' | 'Ä' => 'A',
        'Ç' => 'C',
        'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'Î' | 'Ï' => 'I',
        'Ô' | 'Ö' => 'O',
        'Ù' | 'Û' | 'Ü' => 'U',
        'œ' => return vec!['o', 'e'],
        'æ' => return vec!['a', 'e'],
        other => other,
    };
    vec![base]
}

/// How long the clip opens on its peak before the story starts.
const TEASE: f64 = 1.6;

/// The opening on the peak at `t`: from just before it, within the clip's own parts and well
/// after its start (a peak in the first seconds already opens the clip).
fn teaser(t: f64, segments: &[Segment]) -> Option<Segment> {
    let first = segments.first()?.start;
    let part = segments.iter().find(|s| s.start <= t && t < s.end)?;
    (t - first >= 5.0).then(|| Segment {
        start: (t - 0.3).max(part.start),
        end: (t - 0.3).max(part.start) + TEASE.min(part.end - (t - 0.3).max(part.start)),
    })
}

/// Add the clip's section to `captions.md` (replacing an older one for the same file).
pub fn write_caption(dir: &Path, clip: &Made, title: &str) -> Result<()> {
    let path = dir.join("captions.md");
    let name = clip.file.file_name().unwrap_or_default().to_string_lossy();
    let mut text =
        fs::read_to_string(&path).unwrap_or_else(|_| format!("# Clips from \"{title}\"\n"));
    let header = format!("## {name}\n");
    if let Some(start) = text.find(&header) {
        let rest = &text[start + header.len()..];
        let end = rest
            .find("\n## ")
            .map_or(text.len(), |e| start + header.len() + e + 1);
        text.replace_range(start..end, "");
    }
    if !text.ends_with("\n\n") {
        text.push('\n');
    }
    text.push_str(&format!("{header}{}\n", clip.moment.caption.trim()));
    fs::write(&path, text).map_err(|e| Error::write(&path, e))
}

/// A long video is transcribed ten minutes at a time; a short one in one go.
const TRANSCRIPT_PART: f64 = 600.0;

fn transcript_parts(length: f64) -> Vec<(f64, f64)> {
    if length <= TRANSCRIPT_PART * 1.5 {
        return vec![(0.0, length)];
    }
    let n = (length / TRANSCRIPT_PART).ceil() as usize;
    (0..n)
        .map(|i| {
            let a = i as f64 * TRANSCRIPT_PART;
            (a, (a + TRANSCRIPT_PART).min(length))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_long_video_is_transcribed_in_ten_minute_parts() {
        use super::transcript_parts;
        assert_eq!(transcript_parts(840.0), [(0.0, 840.0)]);
        let p = transcript_parts(1500.0);
        assert_eq!(p, [(0.0, 600.0), (600.0, 1200.0), (1200.0, 1500.0)]);
    }

    use super::*;

    #[test]
    fn words_heard_in_parts_played_together_go_back_to_their_place() {
        let w = |t: &str, s: f64, e: f64| Word {
            w: t.into(),
            s,
            e,
            speaker: Some("speaker_1".into()),
        };
        // parts 100-110 and 200-205 played back to back: 0-10, then 10-15
        let back = back_in_source(
            vec![w("un", 2.0, 2.5), w("deux", 11.0, 11.4)],
            &[(100.0, 110.0), (200.0, 205.0)],
        );
        assert_eq!(
            back.iter().map(|w| (w.s, w.e)).collect::<Vec<_>>(),
            vec![(102.0, 102.5), (201.0, 201.4)]
        );
        assert_eq!(back[1].speaker.as_deref(), Some("speaker_1"));
    }

    #[test]
    fn cameras_are_read_from_the_answer_and_nonsense_is_dropped() {
        let got = parse_cams(
            "Here: {\"cams\": [[0.75, 0.7, 0.22, 0.28], [0.02, 0.7, 0.22, 0.28], [0.9, 0.9, 0.5, 0.5]]}",
        );
        assert_eq!(got, vec![[0.02, 0.7, 0.22, 0.28], [0.75, 0.7, 0.22, 0.28]]);
        assert!(parse_cams("{\"cams\": []}").is_empty());
        assert!(parse_cams("no idea").is_empty());
    }

    fn moment(segs: &[(f64, f64)]) -> Moment {
        Moment {
            id: 0,
            tease: None,
            punch: None,
            keywords: vec![],
            segments: segs
                .iter()
                .map(|&(start, end)| Segment { start, end })
                .collect(),
            hook: "h".into(),
            caption: "c".into(),
            kind: String::new(),
            why: String::new(),
            score: 0.0,
            effects: Vec::new(),
        }
    }

    #[test]
    fn frame_times_follow_the_parts() {
        let m = moment(&[(100.0, 110.0), (200.0, 210.0)]);
        let t = Studio::frame_times(&m, 6);
        assert_eq!(t.len(), 6);
        assert!((t[0] - 100.6).abs() < 1e-9);
        assert!(t[5] > 209.0 && t[5] < 210.0);
        assert!(
            t.iter()
                .all(|x| (100.0..=110.0).contains(x) || (200.0..=210.0).contains(x))
        );
    }

    #[test]
    fn long_transcripts_are_cut_on_line_ends() {
        let text = "00:00.0 aaaa\n00:01.0 bbbb\n00:02.0 cccc\n";
        let w = windows(text, 28);
        assert_eq!(w, vec!["00:00.0 aaaa\n00:01.0 bbbb\n", "00:02.0 cccc\n"]);
    }

    #[test]
    fn verdicts_default_to_keep_when_unreadable() {
        assert_eq!(
            parse_verdict(r#"{"keep": false, "reason": "a menu"}"#),
            (false, "a menu".into())
        );
        assert_eq!(parse_verdict("looks fine"), (true, String::new()));
    }

    #[test]
    fn slugs_are_plain_and_short() {
        assert_eq!(
            slug("Quand t'as 6 étoiles dans GTA 6 ?"),
            "quand-t-as-6-etoiles-dans-gta-6"
        );
        assert_eq!(slug("💀"), "clip");
    }

    #[test]
    fn the_opening_on_the_peak_stays_inside_the_clip() {
        let segs = [
            Segment {
                start: 10.0,
                end: 20.0,
            },
            Segment {
                start: 30.0,
                end: 31.0,
            },
        ];
        let t = teaser(18.0, &segs).unwrap();
        assert!(
            (t.start - 17.7).abs() < 1e-9 && (t.end - 19.3).abs() < 1e-9,
            "{t:?}"
        );
        assert!(
            teaser(12.0, &segs).is_none(),
            "a peak in the first seconds already opens it"
        );
        assert!(teaser(25.0, &segs).is_none(), "a peak cut out of the clip");
        let short = teaser(30.5, &segs).unwrap();
        assert!(short.end <= 31.0 + 1e-9, "never past its part: {short:?}");
    }

    #[test]
    fn captions_md_keeps_one_section_per_clip() {
        let dir = std::env::temp_dir().join(format!("hive-studio-cap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut clip = Made {
            file: dir.join("01-a.mp4"),
            seconds: 20.0,
            moment: moment(&[(0.0, 20.0)]),
        };
        clip.moment.caption = "first #tag".into();
        write_caption(&dir, &clip, "Video").unwrap();
        clip.moment.caption = "second #tag".into();
        write_caption(&dir, &clip, "Video").unwrap();
        let text = fs::read_to_string(dir.join("captions.md")).unwrap();
        assert_eq!(text, "# Clips from \"Video\"\n\n## 01-a.mp4\nsecond #tag\n");
        fs::remove_dir_all(&dir).unwrap();
    }
}
