//! Word-timed transcription: ElevenLabs Scribe (fast, very good in French, paid per hour of
//! audio), whisper.cpp on this computer (free, faster with a GPU), or whisper.cpp's server on
//! another computer of the network that has the GPU.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use crate::words::Word;
use crate::{Error, Result};

pub trait Transcriber: Send + Sync {
    /// `audio`: 16 kHz mono WAV, as [`crate::media::Media::audio`] makes it.
    fn words(&self, audio: &Path, language: &str) -> Result<Vec<Word>>;
    fn name(&self) -> String;
}

pub struct ElevenLabs {
    key: String,
    model: String,
    url: String,
}

impl ElevenLabs {
    pub const DEFAULT_MODEL: &'static str = "scribe_v1";

    pub fn new(key: String, model: &str) -> Self {
        Self {
            key,
            model: model.to_owned(),
            url: "https://api.elevenlabs.io/v1/speech-to-text".into(),
        }
    }
}

impl Transcriber for ElevenLabs {
    fn words(&self, audio: &Path, language: &str) -> Result<Vec<Word>> {
        let fail = |message: String| Error::Transcribe {
            name: self.name(),
            message,
        };
        let data = fs::read(audio).map_err(|e| Error::read(audio, e))?;
        let boundary = format!("hive{:x}", data.len() as u64 ^ 0x5eed_cafe);
        let mut body = Vec::with_capacity(data.len() + 1024);
        for (k, v) in [
            ("model_id", self.model.as_str()),
            ("language_code", language),
            ("timestamps_granularity", "word"),
            ("tag_audio_events", "false"),
            // who says what: the clips' captions take a colour per voice
            ("diarize", "true"),
        ] {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(&data);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(1800)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut res = agent
            .post(&self.url)
            .header("xi-api-key", &self.key)
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .send(&body[..])
            .map_err(|e| fail(format!("isn't answering: {e}")))?;
        let status = res.status();
        let text = res
            .body_mut()
            .with_config()
            .limit(256 * 1024 * 1024)
            .read_to_string()
            .unwrap_or_default();
        if !status.is_success() {
            let hint = if status.as_u16() == 401 {
                " (check ELEVENLABS_API_KEY)"
            } else {
                ""
            };
            return Err(fail(format!(
                "refused it ({status}): {}{hint}",
                text.chars().take(300).collect::<String>()
            )));
        }
        let v: Value =
            serde_json::from_str(&text).map_err(|e| fail(format!("answered oddly: {e}")))?;
        Ok(v["words"]
            .as_array()
            .map(|ws| {
                ws.iter()
                    .filter(|w| w["type"].as_str().unwrap_or("word") == "word")
                    .filter_map(|w| {
                        let t = w["text"].as_str()?.trim();
                        (!t.is_empty()).then(|| Word {
                            w: t.to_owned(),
                            s: w["start"].as_f64().unwrap_or(0.0),
                            e: w["end"].as_f64().unwrap_or(0.0),
                            speaker: w["speaker_id"].as_str().map(str::to_owned),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    fn name(&self) -> String {
        format!("ElevenLabs {}", self.model)
    }
}

/// whisper.cpp's command line (`whisper-cli`), one word per segment.
pub struct WhisperCpp {
    bin: String,
    model: PathBuf,
}

impl WhisperCpp {
    pub fn new(bin: &str, model: PathBuf) -> Self {
        Self {
            bin: bin.to_owned(),
            model,
        }
    }
}

impl Transcriber for WhisperCpp {
    fn words(&self, audio: &Path, language: &str) -> Result<Vec<Word>> {
        if !self.model.is_file() {
            return Err(Error::Setup(format!(
                "no whisper model at {}: download one (ggml-large-v3-turbo.bin for instance) and set studio.whisper_model",
                self.model.display()
            )));
        }
        let out = audio.with_extension("whisper");
        let status = Command::new(&self.bin)
            .args(["-m"])
            .arg(&self.model)
            .args(["-f"])
            .arg(audio)
            // -mc 0, -sns: no leaning on the last window's words, no made-up words in the
            // silences; whisper repeats lines for minutes otherwise
            .args([
                "-l", language, "-ml", "1", "-sow", "-mc", "0", "-sns", "-oj", "-np", "-of",
            ])
            .arg(&out)
            .status()
            .map_err(|_| Error::Missing("whisper-cli (whisper.cpp)"))?;
        if !status.success() {
            return Err(Error::Tool {
                tool: "whisper-cli",
                message: format!("exited with {status}"),
            });
        }
        let json = out.with_extension("whisper.json");
        let text = fs::read_to_string(&json).map_err(|e| Error::read(&json, e))?;
        let _ = fs::remove_file(&json);
        parse_whisper(&text).map_err(|e| Error::read(json, e))
    }

    fn name(&self) -> String {
        format!("whisper.cpp {}", self.model.display())
    }
}

/// whisper.cpp's `whisper-server` on another computer (one with a GPU), asked for one word per
/// segment like the command line.
pub struct WhisperServer {
    url: String,
}

impl WhisperServer {
    /// `url`: the server, without `/inference` ("http://saturn:8178").
    pub fn new(url: &str) -> Self {
        Self {
            url: url.trim_end_matches('/').to_owned(),
        }
    }
}

impl Transcriber for WhisperServer {
    fn words(&self, audio: &Path, language: &str) -> Result<Vec<Word>> {
        let fail = |message: String| Error::Transcribe {
            name: self.name(),
            message,
        };
        let data = fs::read(audio).map_err(|e| Error::read(audio, e))?;
        let boundary = format!("hive{:x}", data.len() as u64 ^ 0x5eed_cafe);
        let mut body = Vec::with_capacity(data.len() + 1024);
        for (k, v) in [
            ("language", language),
            ("response_format", "verbose_json"),
            ("max_len", "1"),
            ("split_on_word", "true"),
            ("temperature", "0"),
            // whisper repeats a line for minutes when each window leans on the last one's
            // words, or when it never tries again hotter: on a 2-hour stream, 4 words in 10
            ("temperature_inc", "0.2"),
            ("max_context", "0"),
            ("suppress_nst", "true"),
        ] {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(&data);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(3600)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut res = agent
            .post(format!("{}/inference", self.url))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .send(&body[..])
            .map_err(|e| {
                fail(format!(
                    "isn't answering ({e}): is whisper-server running there?"
                ))
            })?;
        let status = res.status();
        let text = res
            .body_mut()
            .with_config()
            .limit(256 * 1024 * 1024)
            .read_to_string()
            .unwrap_or_default();
        if !status.is_success() {
            return Err(fail(format!(
                "refused it ({status}): {}",
                text.chars().take(300).collect::<String>()
            )));
        }
        parse_whisper_server(&text).map_err(|e| fail(format!("answered oddly: {e}")))
    }

    fn name(&self) -> String {
        format!("whisper-server {}", self.url)
    }
}

/// A word lasts at most this long when only the next word's start says where it ends.
const LONGEST_WORD: f64 = 1.5;

/// `whisper-server`'s verbose_json with max_len 1: one segment per word, times in seconds.
///
/// Its own word times lump a whole sentence on one instant, often a second or two before it is
/// said (where the last sentence ended): subtitles then run ahead of the voice. A server started
/// with `--dtw <model> -nfa` also aligns each token on the sound (`t_dtw`, in hundredths): those
/// times are taken when they are there, each word lasting until the next one starts.
fn parse_whisper_server(text: &str) -> Result<Vec<Word>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let segs = v["segments"].as_array().ok_or("no \"segments\" list")?;
    let mut words: Vec<(Word, bool)> = segs
        .iter()
        .filter_map(|s| {
            let t = s["text"].as_str()?.trim();
            if t.is_empty() || t.starts_with('[') {
                return None;
            }
            let aligned = s["words"].as_array().and_then(|tokens| {
                tokens
                    .iter()
                    .filter_map(|t| t["t_dtw"].as_f64())
                    .find(|&d| d >= 0.0)
                    .map(|d| d / 100.0)
            });
            let (start, end) = (s["start"].as_f64()?, s["end"].as_f64()?);
            Some((
                Word {
                    w: t.to_owned(),
                    s: aligned.unwrap_or(start),
                    e: end,
                    speaker: None,
                },
                aligned.is_some(),
            ))
        })
        .collect();
    for i in 0..words.len() {
        if !words[i].1 {
            continue;
        }
        // never before the word said before it
        if i > 0 && words[i].0.s < words[i - 1].0.s {
            words[i].0.s = words[i - 1].0.s;
        }
        let next = words.get(i + 1).filter(|n| n.1).map(|n| n.0.s);
        let w = &mut words[i].0;
        w.e = match next {
            Some(n) if n > w.s && n - w.s <= LONGEST_WORD => n,
            _ => w.s + (w.e - w.s).clamp(0.3, LONGEST_WORD),
        };
    }
    Ok(words.into_iter().map(|(w, _)| w).collect())
}

/// whisper.cpp's `-oj` output with `-ml 1`: one segment per word, times in milliseconds.
fn parse_whisper(text: &str) -> Result<Vec<Word>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let segs = v["transcription"]
        .as_array()
        .ok_or("no \"transcription\" list")?;
    Ok(segs
        .iter()
        .filter_map(|s| {
            let t = s["text"].as_str()?.trim();
            if t.is_empty() || t.starts_with('[') {
                return None;
            }
            Some(Word {
                w: t.to_owned(),
                s: s["offsets"]["from"].as_f64()? / 1000.0,
                e: s["offsets"]["to"].as_f64()? / 1000.0,
                speaker: None,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{parse_whisper, parse_whisper_server};

    #[test]
    fn reads_whisper_server_word_segments() {
        let json = r#"{"task":"transcribe","language":"french","duration":3.2,"text":" Salut tout le monde","segments":[
            {"id":0,"text":" Salut","start":0.0,"end":0.42,"words":[]},
            {"id":1,"text":" [Musique]","start":0.42,"end":1.0},
            {"id":2,"text":" monde","start":1.0,"end":1.38}]}"#;
        let w = parse_whisper_server(json).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!((w[0].w.as_str(), w[0].s, w[0].e), ("Salut", 0.0, 0.42));
        assert_eq!(w[1].w, "monde");
        assert!(parse_whisper_server("{}").is_err());
    }

    #[test]
    fn takes_the_aligned_times_over_a_sentence_lumped_on_one_instant() {
        // what whisper-server --dtw answered for "Ma mère est rentrée", said from 11.28 s
        let json = r#"{"segments":[
            {"text":" Ma","start":10.92,"end":10.92,"words":[{"word":" Ma","t_dtw":1128}]},
            {"text":" mère","start":10.92,"end":10.92,"words":[{"word":" mère","t_dtw":1138}]},
            {"text":" rentrée.","start":10.92,"end":12.26,"words":[
                {"word":" rent","t_dtw":1166},{"word":"rée","t_dtw":1174},{"word":".","t_dtw":1268}]},
            {"text":" J'ai","start":15.56,"end":15.78,"words":[{"word":" J","t_dtw":1568}]}]}"#;
        let w = parse_whisper_server(json).unwrap();
        let times: Vec<(f64, f64)> = w.iter().map(|w| (w.s, w.e)).collect();
        assert_eq!(
            times,
            vec![
                (11.28, 11.38),
                (11.38, 11.66),
                (11.66, 12.26),
                (15.68, 15.98)
            ]
        );
    }

    #[test]
    fn reads_whisper_cpp_word_segments() {
        let json = r#"{"transcription": [
            {"offsets": {"from": 0, "to": 320}, "text": " Salut"},
            {"offsets": {"from": 320, "to": 400}, "text": ""},
            {"offsets": {"from": 400, "to": 900}, "text": " [_BEG_]"},
            {"offsets": {"from": 900, "to": 1210}, "text": " tous."}]}"#;
        let w = parse_whisper(json).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0].w, "Salut");
        assert_eq!(w[1].s, 0.9);
        assert_eq!(w[1].e, 1.21);
    }
}
