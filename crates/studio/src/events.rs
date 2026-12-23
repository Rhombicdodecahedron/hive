//! What each agent did with each moment, one JSON line per step, in `events.jsonl` beside the
//! clips: a moment proposed, judged, recut, left out, made, watched. A page can follow a run
//! moment by moment from it, and two runs (two models, two sets of instructions) can be
//! compared step by step.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::moment::Moment;

/// The file the steps go to; none: nothing is written.
#[derive(Debug, Default)]
pub struct Events {
    file: Mutex<Option<File>>,
}

/// Who did a step: the role, as the pages name it.
pub mod by {
    /// Reads the transcript and the signals, proposes the moments.
    pub const SEARCHER: &str = "chercheur";
    /// Looks at the frames of each moment, scores it, recuts it, picks its effects.
    pub const JUDGE: &str = "juge";
    /// Reads the cut as it will be heard, with what is said around it.
    pub const THREAD: &str = "fil";
    /// Decides how the clip is played: sped up, seen again, commented, its title.
    pub const DIRECTOR: &str = "réalisateur";
    /// Makes the clip's file: no LLM.
    pub const EDIT: &str = "montage";
    /// Watches the finished clip with nothing else.
    pub const VIEWER: &str = "viewer";
    /// Finds the stories told in two parts.
    pub const TEASERS: &str = "teasers";
    /// Chooses among every scout's moments which become clips, and in which order.
    pub const CONDUCTOR: &str = "chef";
}

impl Events {
    /// Steps from now on go to `path`, started anew.
    pub fn start(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .ok();
        if let Ok(mut f) = self.file.lock() {
            *f = file;
        }
    }

    /// A step about one moment: `kind` (proposed, judging, kept, recut, left_out, making,
    /// made, viewed, set_aside), who did it, the agent behind it, and what it said.
    pub fn moment(&self, kind: &str, by: &str, agent: &str, m: &Moment, said: Value) {
        let mut line = Map::new();
        line.insert("id".into(), json!(m.id));
        line.insert("hook".into(), json!(m.hook));
        line.insert(
            "segments".into(),
            json!(
                m.segments
                    .iter()
                    .map(|s| [round(s.start), round(s.end)])
                    .collect::<Vec<_>>()
            ),
        );
        line.insert("score".into(), json!(round(m.score)));
        self.write(kind, by, agent, line, said);
    }

    /// A step about the whole run (the notes taken, the run over).
    pub fn run(&self, kind: &str, by: &str, agent: &str, said: Value) {
        self.write(kind, by, agent, Map::new(), said);
    }

    fn write(&self, kind: &str, by: &str, agent: &str, mut line: Map<String, Value>, said: Value) {
        let Ok(mut file) = self.file.lock() else {
            return;
        };
        let Some(f) = file.as_mut() else {
            return;
        };
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        line.insert("at".into(), json!((at * 1000.0).round() / 1000.0));
        line.insert("kind".into(), json!(kind));
        line.insert("by".into(), json!(by));
        if !agent.is_empty() {
            line.insert("agent".into(), json!(agent));
        }
        line.insert("hive".into(), json!(env!("CARGO_PKG_VERSION")));
        if let Value::Object(said) = said {
            line.extend(said);
        }
        // best effort: a step not written never stops the clips
        let _ = writeln!(f, "{}", Value::Object(line));
        let _ = f.flush();
    }
}

fn round(t: f64) -> f64 {
    (t * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moment::Segment;

    #[test]
    fn each_step_is_one_line_with_the_moment_and_who_did_it() {
        let dir = std::env::temp_dir().join(format!("hive-events-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("events.jsonl");
        let events = Events::default();
        let m = Moment {
            id: 3,
            segments: vec![Segment {
                start: 12.04,
                end: 40.0,
            }],
            hook: "Il saute".into(),
            caption: String::new(),
            kind: String::new(),
            why: String::new(),
            score: 7.25,
            effects: Vec::new(),
            tease: None,
            punch: None,
            keywords: Vec::new(),
        };
        events.moment("kept", by::JUDGE, "opus", &m, json!({"why": "ça tient"}));
        events.start(&path);
        events.moment("kept", by::JUDGE, "opus", &m, json!({"why": "ça tient"}));
        events.run("done", by::EDIT, "", json!({"made": 1}));
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "nothing before start: {text}");
        assert_eq!(lines[0]["id"], 3);
        assert_eq!(lines[0]["by"], "juge");
        assert_eq!(lines[0]["agent"], "opus");
        assert_eq!(lines[0]["segments"], json!([[12.0, 40.0]]));
        assert_eq!(lines[0]["why"], "ça tient");
        assert_eq!(lines[1]["kind"], "done");
        assert!(lines[1].get("agent").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
