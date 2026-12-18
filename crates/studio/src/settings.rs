//! The `[studio]` table of hive's config.toml. Keys never go in the file: it names the
//! environment variable that holds them.
//!
//! ```toml
//! [studio]
//! llm = "openai"                       # or "anthropic", or "claude" (Claude Code, no API key)
//! base_url = "http://saturn:11434/v1"  # Ollama; default https://api.openai.com/v1
//! model = "qwen2.5vl:7b"
//! transcriber = "elevenlabs"           # or "whisper"
//! language = "fr"
//! guidelines = "Hashtags: #gta6 #lasalle #gta6fr. Tutoie."
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::llm::{Anthropic, ClaudeCode, Llm, OpenAi};
use crate::studio::Options;
use crate::transcribe::{ElevenLabs, Transcriber, WhisperCpp, WhisperServer};
use crate::{Error, Result};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "openai" (any OpenAI-compatible server), "anthropic", or "claude" (`claude -p`, signed
    /// in with a Claude subscription); none: an MCP client picks.
    pub llm: Option<String>,
    /// For "claude": Claude Code's command (default "claude").
    pub claude_bin: Option<String>,
    pub model: Option<String>,
    /// For "openai": the server, up to /v1.
    pub base_url: Option<String>,
    /// The environment variable holding the LLM's key (default OPENAI_API_KEY or
    /// ANTHROPIC_API_KEY).
    pub api_key_env: Option<String>,
    /// "elevenlabs" (ELEVENLABS_API_KEY) or "whisper" (whisper.cpp).
    pub transcriber: Option<String>,
    /// The words shown on each clip transcribed again from the clip's own parts only, once the
    /// moments are picked: "elevenlabs" after a free "whisper" pass costs minutes of audio
    /// instead of the whole video. None: the first transcript's words.
    pub clip_transcriber: Option<String>,
    /// ElevenLabs' model (default scribe_v1).
    pub transcriber_model: Option<String>,
    /// whisper.cpp's `whisper-server` on another computer ("http://saturn:8178"): used instead
    /// of the command when set, for a GPU this computer doesn't have.
    pub whisper_url: Option<String>,
    /// whisper.cpp's command (default whisper-cli) and model file.
    pub whisper_bin: Option<String>,
    pub whisper_model: Option<PathBuf>,
    /// The videos' language, for the transcriber (default "fr").
    pub language: Option<String>,
    /// Clips per video (default 6; 0: as many as the LLM finds worth it), and their length in
    /// seconds (default 15 to 40).
    pub count: Option<usize>,
    pub min_seconds: Option<f64>,
    pub max_seconds: Option<f64>,
    /// The account's own rules, added to the LLM's: hashtags, tone, what worked.
    pub guidelines: Option<String>,
    /// Show the LLM frames of each moment before making it (default true).
    pub review: Option<bool>,
    /// Make dark moments too (a horror game).
    pub keep_dark: Option<bool>,
    /// The clip's punch line written big when it is said (true unless set to false).
    pub punchline: Option<bool>,
    /// Stories told over two clips on top of the others (0, the default: none).
    pub teasers: Option<usize>,
    /// Readers of the transcript, each from its own angle, then a conductor who chooses (3 by
    /// default; 1: one reader, no conductor).
    pub scouts: Option<usize>,
    /// Names the captions spell this way (a streamer's, a game's), whatever was heard.
    #[serde(default)]
    pub vocabulary: Vec<String>,
    /// The edit around the cut: pauses cut, punch ins, the face big on a reaction, sounds
    /// (true unless set to false).
    pub montage: Option<bool>,
    /// The silences between lines cut: for talk (a podcast), off by default since on gameplay
    /// every cut shows as a jump.
    pub pauses: Option<bool>,
    /// The sounds' folder, with its sounds.json (default <data>/sounds).
    pub sounds: Option<PathBuf>,
    /// Keys of the table that are none of the above, a typo most often: said, then ignored.
    #[serde(flatten, skip_serializing)]
    pub unknown: std::collections::BTreeMap<String, serde_json::Value>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

impl Settings {
    pub fn llm(&self) -> Result<Option<Box<dyn Llm>>> {
        match self.llm.as_deref().map(str::trim) {
            None | Some("") | Some("none") => Ok(None),
            Some("anthropic") => {
                let var = self.api_key_env.as_deref().unwrap_or("ANTHROPIC_API_KEY");
                let key = env(var).ok_or_else(|| {
                    Error::Setup(format!("studio.llm is anthropic: put the API key in {var}"))
                })?;
                let model = self.model.as_deref().unwrap_or(Anthropic::DEFAULT_MODEL);
                Ok(Some(Box::new(Anthropic::new(key, model))))
            }
            Some("openai") => {
                let model = self.model.as_deref().ok_or_else(|| {
                    Error::Setup("studio.llm is openai: set studio.model (and studio.base_url for Ollama or another server)".into())
                })?;
                let base = self
                    .base_url
                    .as_deref()
                    .unwrap_or("https://api.openai.com/v1");
                let key = env(self.api_key_env.as_deref().unwrap_or("OPENAI_API_KEY"));
                Ok(Some(Box::new(OpenAi::new(base, key, model))))
            }
            Some("claude") => {
                let bin = self.claude_bin.as_deref().unwrap_or("claude");
                let model = self.model.as_deref().unwrap_or("sonnet");
                Ok(Some(Box::new(ClaudeCode::new(bin, model))))
            }
            Some(other) => Err(Error::Setup(format!(
                "studio.llm is \"{other}\": use \"openai\", \"anthropic\" or \"claude\""
            ))),
        }
    }

    /// None when no transcriber is set up: videos then need their `.words.json` already.
    pub fn transcriber(&self) -> Result<Option<Box<dyn Transcriber>>> {
        let which = self.transcriber.as_deref().map(str::trim).or_else(|| {
            if env("ELEVENLABS_API_KEY").is_some() {
                Some("elevenlabs")
            } else if self.whisper_model.is_some() || self.whisper_url.is_some() {
                Some("whisper")
            } else {
                None
            }
        });
        self.make_transcriber(which, "transcriber")
    }

    /// The transcriber for the clips' own words, when one is set.
    pub fn clip_transcriber(&self) -> Result<Option<Box<dyn Transcriber>>> {
        self.make_transcriber(
            self.clip_transcriber.as_deref().map(str::trim),
            "clip_transcriber",
        )
    }

    fn make_transcriber(
        &self,
        which: Option<&str>,
        key: &str,
    ) -> Result<Option<Box<dyn Transcriber>>> {
        match which {
            None | Some("") | Some("none") => Ok(None),
            Some("elevenlabs") => {
                let key = env("ELEVENLABS_API_KEY").ok_or_else(|| {
                    Error::Setup(format!(
                        "studio.{key} is elevenlabs: put the API key in ELEVENLABS_API_KEY"
                    ))
                })?;
                let model = self
                    .transcriber_model
                    .as_deref()
                    .unwrap_or(ElevenLabs::DEFAULT_MODEL);
                Ok(Some(Box::new(ElevenLabs::new(key, model))))
            }
            Some("whisper") if self.whisper_url.is_some() => Ok(Some(Box::new(
                WhisperServer::new(self.whisper_url.as_deref().unwrap_or_default()),
            ))),
            Some("whisper") => {
                let model = self.whisper_model.clone().ok_or_else(|| {
                    Error::Setup(format!(
                        "studio.{key} is whisper: set studio.whisper_model to a ggml model file"
                    ))
                })?;
                let bin = self.whisper_bin.as_deref().unwrap_or("whisper-cli");
                Ok(Some(Box::new(WhisperCpp::new(bin, model))))
            }
            Some(other) => Err(Error::Setup(format!(
                "studio.{key} is \"{other}\": use \"elevenlabs\" or \"whisper\""
            ))),
        }
    }

    /// What a person running hive should know about these settings, from `file`: where they
    /// come from, keys that aren't settings, and a transcription left on this computer.
    pub fn notes(&self, file: &Path) -> Vec<String> {
        let file = file.display();
        let mut out = vec![format!("studio settings from {file}")];
        for k in self.unknown.keys() {
            let hint = if k.contains("whisper") || k.contains("url") || k.contains("server") {
                " (the whisper server's address is whisper_url)"
            } else {
                ""
            };
            out.push(format!(
                "studio.{k} in {file} isn't a setting, ignored{hint}"
            ));
        }
        let local = matches!(self.transcriber.as_deref().map(str::trim), Some("whisper"))
            && self.whisper_url.is_none();
        if local {
            out.push(format!(
                "transcribing on this computer: no studio.whisper_url in {file} (whisper_url = \"http://saturn:8178\" sends it to another one)"
            ));
        }
        out
    }

    pub fn options(&self) -> Options {
        let d = Options::default();
        Options {
            count: self.count.unwrap_or(d.count),
            min: self.min_seconds.unwrap_or(d.min),
            max: self.max_seconds.unwrap_or(d.max),
            language: self.language.clone().unwrap_or(d.language),
            guidelines: self.guidelines.clone().unwrap_or_default(),
            rules: d.rules,
            review: self.review.unwrap_or(d.review),
            keep_dark: self.keep_dark.unwrap_or(d.keep_dark),
            punchline: self.punchline.unwrap_or(d.punchline),
            teasers: self.teasers.unwrap_or(d.teasers),
            genre: d.genre,
            scouts: self.scouts.unwrap_or(crate::prompt::SCOUTS.len()).max(1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelt_key_and_a_transcription_left_here_are_said() {
        let s: Settings = serde_json::from_str(
            r#"{"transcriber": "whisper", "whisper_model": "/m.bin", "whisper-url": "http://saturn:8178"}"#,
        )
        .unwrap();
        let n = s.notes(Path::new("/h/config.toml"));
        assert_eq!(n[0], "studio settings from /h/config.toml");
        assert!(
            n[1].starts_with("studio.whisper-url in /h/config.toml isn't a setting"),
            "{n:?}"
        );
        assert!(
            n[2].starts_with("transcribing on this computer: no studio.whisper_url"),
            "{n:?}"
        );

        let ok: Settings = serde_json::from_str(
            r#"{"transcriber": "whisper", "whisper_url": "http://saturn:8178"}"#,
        )
        .unwrap();
        assert_eq!(ok.notes(Path::new("/c.toml")).len(), 1);
        assert_eq!(ok.whisper_url.as_deref(), Some("http://saturn:8178"));
    }
}
