//! Hive's studio: a long video and its transcript in, vertical clips ready to post out.
//!
//! The pipeline, each step usable on its own:
//!
//! 1. words: a word-timed transcript (`<video>.words.json`), from ElevenLabs or whisper.cpp;
//! 2. moments: an LLM reads the transcript, with the chat's reactions, the viewers' clips, the
//!    parts watched again and the loud moments written in, and proposes moments worth a clip;
//! 3. judge: each moment's frames, black or not by their brightness (unless keep_dark); then,
//!    when the LLM can see pictures, a second look at the frames around it and what was said and
//!    done by the audience there: kept when it tells a story, cut from its setup to its reaction,
//!    scored;
//! 4. render: ffmpeg cuts the parts, stacks them 9:16 over a blurred copy, writes the hook on
//!    top and the words underneath, as they are said.
//!
//! The LLM is a port ([`Llm`]): any OpenAI-compatible server (OpenAI, Ollama, OpenRouter…) or
//! Anthropic's API. With none configured, an MCP client (Claude) can do step 2 itself through
//! `hive mcp`, from the same transcript and pictures.

pub mod b64;
pub mod chat;
pub mod edges;
pub mod edit;
mod error;
pub mod events;
pub mod insights;
pub mod llm;
pub mod loud;
pub mod media;
pub mod moment;
pub mod prompt;
pub mod render;
pub mod scene;
mod settings;
pub mod signals;
pub mod stage;
mod studio;
pub mod template;
pub mod transcribe;
pub mod words;

pub use error::{Error, Result};
pub use llm::{Llm, Part};
pub use moment::{Moment, Segment};
pub use settings::Settings;
pub use studio::{Made, Notes, Options, Studio, Verdict, slug, write_caption};
pub use transcribe::Transcriber;
pub use words::Word;
