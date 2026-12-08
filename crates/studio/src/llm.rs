//! The LLM port, and its adapters: any OpenAI-compatible server (OpenAI, Ollama, OpenRouter,
//! Groq, LM Studio…), Anthropic's Messages API, and Claude Code's `claude -p` (a Claude
//! subscription instead of an API key).

use std::time::Duration;

use serde_json::{Value, json};

use crate::b64;
use crate::{Error, Result};

/// A piece of what the LLM is shown.
#[derive(Debug, Clone)]
pub enum Part {
    Text(String),
    /// A PNG picture (frames of a moment).
    Png(Vec<u8>),
}

pub trait Llm: Send + Sync {
    /// One question, one answer.
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String>;
    /// For messages: "anthropic claude-sonnet-5-5".
    fn name(&self) -> String;
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(600)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn post(
    req: ureq::RequestBuilder<ureq::typestate::WithBody>,
    body: Value,
    name: &str,
) -> Result<Value> {
    let mut res = req.send_json(body).map_err(|e| Error::Llm {
        name: name.to_owned(),
        message: format!("isn't answering: {e}"),
    })?;
    let status = res.status();
    let text = res.body_mut().read_to_string().unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let why = v["error"]["message"]
            .as_str()
            .or_else(|| v["error"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| text.chars().take(300).collect());
        let hint = match status.as_u16() {
            401 | 403 => " (check the API key)",
            404 => " (check the model name and the base URL)",
            429 => " (rate limited: wait a bit)",
            _ => "",
        };
        return Err(Error::Llm {
            name: name.to_owned(),
            message: format!("refused it ({status}): {why}{hint}"),
        });
    }
    Ok(v)
}

/// Any server speaking OpenAI's `/chat/completions`.
pub struct OpenAi {
    base: String,
    key: Option<String>,
    model: String,
    agent: ureq::Agent,
}

impl OpenAi {
    /// `base`: up to `/v1`, like `https://api.openai.com/v1` or `http://saturn:11434/v1`.
    pub fn new(base: &str, key: Option<String>, model: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            key,
            model: model.to_owned(),
            agent: agent(),
        }
    }
}

impl Llm for OpenAi {
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String> {
        let content: Vec<Value> = parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => json!({"type": "text", "text": t}),
                Part::Png(png) => json!({"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", b64::encode(png))}}),
            })
            .collect();
        let body = json!({
            "model": self.model,
            "temperature": 0.4,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": content}],
        });
        let mut req = self.agent.post(format!("{}/chat/completions", self.base));
        if let Some(key) = &self.key {
            req = req.header("Authorization", format!("Bearer {key}"));
        }
        let v = post(req, body, &self.name())?;
        v["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| Error::Llm {
                name: self.name(),
                message: "answered without any text".into(),
            })
    }

    fn name(&self) -> String {
        format!("{} at {}", self.model, self.base)
    }
}

/// Anthropic's Messages API.
pub struct Anthropic {
    base: String,
    key: String,
    model: String,
    agent: ureq::Agent,
}

impl Anthropic {
    pub const DEFAULT_MODEL: &'static str = "claude-sonnet-5-5";

    pub fn new(key: String, model: &str) -> Self {
        Self::with_base("https://api.anthropic.com", key, model)
    }

    /// For tests: a local stand-in for the API.
    pub fn with_base(base: &str, key: String, model: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            key,
            model: model.to_owned(),
            agent: agent(),
        }
    }
}

impl Llm for Anthropic {
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String> {
        let content: Vec<Value> = parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => json!({"type": "text", "text": t}),
                Part::Png(png) => json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": b64::encode(png)}}),
            })
            .collect();
        let body = json!({
            "model": self.model,
            "max_tokens": 4096,
            "system": system,
            "messages": [{"role": "user", "content": content}],
        });
        let req = self
            .agent
            .post(format!("{}/v1/messages", self.base))
            .header("x-api-key", &self.key)
            .header("anthropic-version", "2023-06-01");
        let v = post(req, body, &self.name())?;
        let text: String = v["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        if text.is_empty() {
            return Err(Error::Llm {
                name: self.name(),
                message: "answered without any text".into(),
            });
        }
        Ok(text)
    }

    fn name(&self) -> String {
        format!("anthropic {}", self.model)
    }
}

/// `claude -p` on this computer, signed in with a Claude subscription: no API key. Pictures
/// are written next to it and read with Claude Code's Read tool; nothing else is allowed.
pub struct ClaudeCode {
    bin: String,
    model: String,
}

impl ClaudeCode {
    pub fn new(bin: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            bin: bin.into(),
            model: model.into(),
        }
    }

    fn fail(&self, message: impl Into<String>) -> Error {
        Error::Llm {
            name: self.name(),
            message: message.into(),
        }
    }
}

impl Llm for ClaudeCode {
    fn ask(&self, system: &str, parts: &[Part]) -> Result<String> {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let dir = std::env::temp_dir().join(format!(
            "hive-claude-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).map_err(|e| Error::Write {
            path: dir.clone(),
            message: e.to_string(),
        })?;
        let mut prompt = String::new();
        let mut pictures = 0;
        for p in parts {
            match p {
                Part::Text(t) => {
                    prompt.push_str(t);
                    prompt.push_str("\n\n");
                }
                Part::Png(png) => {
                    pictures += 1;
                    let name = format!("picture-{pictures}.png");
                    std::fs::write(dir.join(&name), png).map_err(|e| Error::Write {
                        path: dir.join(&name),
                        message: e.to_string(),
                    })?;
                    prompt.push_str(&format!("[picture: ./{name}]\n\n"));
                }
            }
        }
        if pictures > 0 {
            prompt.push_str(
                "Open every [picture: …] above with the Read tool and look at it before you answer.\n",
            );
        }
        let tools = if pictures > 0 { "Read" } else { "" };
        let child = Command::new(&self.bin)
            .current_dir(&dir)
            .args(["-p", "--model", &self.model, "--output-format", "text"])
            .args(["--system-prompt", system])
            .args(["--tools", tools, "--allowedTools", tools])
            .args([
                "--no-session-persistence",
                "--strict-mcp-config",
                "--max-turns",
                "12",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let result = (|| {
            let mut child = child.map_err(|_| Error::Missing("claude (Claude Code)"))?;
            child
                .stdin
                .take()
                .ok_or_else(|| self.fail("couldn't be given the question"))?
                .write_all(prompt.as_bytes())
                .map_err(|e| self.fail(e.to_string()))?;
            let out = child
                .wait_with_output()
                .map_err(|e| self.fail(e.to_string()))?;
            let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !out.status.success() || text.is_empty() {
                let said = String::from_utf8_lossy(&out.stderr);
                let said = if said.trim().is_empty() {
                    &text
                } else {
                    said.trim()
                };
                return Err(self.fail(format!(
                    "didn't answer ({}): is `claude` signed in on this computer? Run `claude` once to sign in",
                    said.lines().last().unwrap_or("no message")
                )));
            }
            Ok(text)
        })();
        let _ = std::fs::remove_dir_all(&dir);
        result
    }

    fn name(&self) -> String {
        format!("claude code {}", self.model)
    }
}

#[cfg(all(test, unix))]
mod claude_code_tests {
    use super::*;

    #[test]
    fn claude_p_gets_the_question_on_stdin_and_the_pictures_beside_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("hive-fake-claude-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("claude");
        // says its model, whether the picture is there, and the question's first line
        std::fs::write(
            &bin,
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = --model ] && m=$2; shift; done\n\
             test -f picture-1.png && p=yes || p=no\nprintf '%s %s ' \"$m\" \"$p\"; head -n1\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let c = ClaudeCode::new(bin.to_str().unwrap(), "opus");
        let got = c
            .ask(
                "pick moments",
                &[Part::Text("first line".into()), Part::Png(vec![1, 2, 3])],
            )
            .unwrap();
        assert_eq!(got, "opus yes first line");
        let none = ClaudeCode::new(dir.join("missing").to_str().unwrap(), "sonnet");
        assert!(matches!(none.ask("s", &[]), Err(Error::Missing(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
