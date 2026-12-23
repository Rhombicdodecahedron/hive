//! The whole pipeline against a made-up video and a pretend LLM server: words in, clips out.
//! Skipped when ffmpeg isn't installed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use hive_studio::llm::{Anthropic, OpenAi};
use hive_studio::{Llm, Moment, Notes, Options, Part, Segment, Studio, Word};
use serde_json::{Value, json};

fn ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hive-studio-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 60 s of a bright test pattern with a tone, and 20 s of black from 60 s.
fn video(dir: &Path) -> PathBuf {
    let path = dir.join("source.mp4");
    let ok = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=60",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=640x360:r=30:d=20",
            "-f",
            "lavfi",
            "-i",
            "sine=f=440:d=80",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0[v]",
            "-map",
            "[v]",
            "-map",
            "2:a",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
        ])
        .arg(&path)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let words: Vec<Word> = (0..75)
        .map(|i| Word {
            w: if i % 7 == 6 {
                "boum.".into()
            } else {
                format!("mot{i}")
            },
            s: i as f64 + 0.1,
            e: i as f64 + 0.6,
            speaker: None,
        })
        .collect();
    hive_studio::words::save(&hive_studio::words::path_for(&path), &words).unwrap();
    path
}

/// A pretend server: answers each POST with the next canned body, and keeps what it was sent.
fn server(answers: Vec<Value>) -> (String, Arc<Mutex<Vec<Value>>>) {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", server.server_addr().to_ip().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    thread::spawn(move || {
        let mut answers = answers.into_iter();
        for mut req in server.incoming_requests() {
            let mut body = String::new();
            req.as_reader().read_to_string(&mut body).unwrap();
            log.lock().unwrap().push(json!({"url": req.url(), "body": serde_json::from_str::<Value>(&body).unwrap_or(Value::Null)}));
            let answer = answers.next().unwrap_or(json!({}));
            req.respond(tiny_http::Response::from_string(answer.to_string()))
                .unwrap();
        }
    });
    (addr, seen)
}

/// A clip transcriber that counts the parts it is given, each a short piece of audio.
struct Counting(Arc<AtomicUsize>);

impl hive_studio::Transcriber for Counting {
    fn words(
        &self,
        audio: &std::path::Path,
        _: &str,
    ) -> hive_studio::Result<Vec<hive_studio::Word>> {
        assert!(
            std::fs::metadata(audio).unwrap().len() < 16_000 * 2 * 30,
            "a part, not the video"
        );
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(vec![hive_studio::Word {
            w: "retranscrit".into(),
            s: 0.5,
            e: 0.9,
            speaker: None,
        }])
    }
    fn name(&self) -> String {
        "counting".into()
    }
}

fn chat(text: &str) -> Value {
    json!({"choices": [{"message": {"content": text}}]})
}

#[test]
fn makes_the_clips_the_llm_picks_and_leaves_out_the_dark_one() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    let dir = temp("auto");
    let src = video(&dir);
    // a viewer clipped the start of the stream
    std::fs::write(
        src.with_extension("clips.json"),
        r#"[{"t": 3, "duration": 20, "views": 42, "title": "boum"}]"#,
    )
    .unwrap();
    let moments = json!({"moments": [
        {"segments": [["00:02.0", "00:12.0"], ["00:30.0", "00:38.0"]], "hook": "Quand ça part en vrille dans GTA 6 ?", "caption": "Boum 💥 #gta6 #fail", "kind": "fail", "why": "it explodes", "score": 9},
        {"segments": [["01:02.0", "01:19.0"]], "hook": "La nuit noire", "caption": "On voit rien #gta6", "score": 8},
        {"segments": [["00:40.0", "00:56.0"]], "hook": "Le deuxième", "caption": "Deux #gta6", "score": 6},
        {"segments": [["00:41.0", "00:55.0"]], "hook": "Le même", "caption": "doublon", "score": 5},
        {"segments": [["00:14.0", "00:29.0"]], "hook": "Le troisième", "caption": "Trois #gta6", "score": 4}
    ]});
    let (base, seen) = server(vec![
        // a first look at the whole video
        chat("A test card with a tone, nobody playing. Good moments: the booms."),
        chat(&format!("Voici :\n```json\n{moments}\n```")),
        // the second look recuts the first from its setup to its reaction, with its effects
        chat(
            r#"{"keep": true, "segments": [["00:01.0", "00:20.0"]], "hook": "Ça part en vrille",
                "effects": [{"kind": "zoom", "at": "00:06.0"}, {"kind": "face", "at": "00:08.0", "until": "00:11.0"}, {"kind": "face", "at": "01:30.0"}],
                "scores": {"hook": 8, "story": 8, "emotion": 7, "alone": 7}, "why": "setup, boum, reaction"}"#,
        ),
        // read as heard, a line talks about what came just before: the cut starts earlier
        chat(
            r#"{"ok": false, "loose": ["\"t'as vu ça\": what he saw is before the clip"],
                "segments": [["00:00.5", "00:20.0"]], "drop": false, "story": "missing its start"}"#,
        ),
        chat(
            r#"{"ok": true, "loose": [], "segments": [], "story": "he sees it, it blows up, he laughs"}"#,
        ),
        chat(r#"{"keep": false, "why": "no payoff inside"}"#),
        chat(
            r#"{"keep": true, "scores": {"hook": 6, "story": 6, "emotion": 6, "alone": 6}, "why": "fine"}"#,
        ),
        chat(r#"{"ok": true, "loose": [], "segments": [], "story": "it holds"}"#),
        // a viewer watches each finished clip
        chat(
            r#"{"story": "it blows up, he laughs", "missing": [], "verdict": "good", "watch": 8}"#,
        ),
        chat(r#"{"story": "a third one", "missing": [], "verdict": "good", "watch": 6}"#),
    ]);
    let llm: Box<dyn Llm> = Box::new(OpenAi::new(
        &format!("{base}/v1"),
        Some("k".into()),
        "test-model",
    ));
    let parts = Arc::new(AtomicUsize::new(0));
    let studio = Studio::new(dir.join("work"), Some(llm), None)
        .with_clip_transcriber(Some(Box::new(Counting(parts.clone()))));
    let out = dir.join("clips");
    let opts = Options {
        count: 2,
        ..Options::default()
    };
    let made = studio
        .auto(&src, &out, &opts, &|line| eprintln!("  {line}"))
        .unwrap();

    assert_eq!(
        made.len(),
        2,
        "two clips: the dark one, the duplicate and the one without a payoff are left out"
    );
    assert_eq!(
        made[0].file.file_name().unwrap(),
        "01-ca-part-en-vrille.mp4",
        "the best of the second look first, with its hook"
    );
    assert!(
        (made[0].seconds - 19.5).abs() < 1.5,
        "cut again from its setup to its reaction, then from a little earlier to tie its \
         thread, about 19.5 s: {}",
        made[0].seconds
    );
    assert_eq!(made[0].moment.segments[0].start, 0.5);
    assert_eq!(made[0].moment.why, "he sees it, it blows up, he laughs");
    assert_eq!(made[1].moment.hook, "Le troisième");
    let kinds: Vec<&str> = made[0]
        .moment
        .effects
        .iter()
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(
        kinds,
        ["zoom", "face"],
        "placed by the second look, inside the clip"
    );
    assert_eq!(
        std::fs::read_to_string(src.with_extension("about.txt")).unwrap(),
        "A test card with a tone, nobody playing. Good moments: the booms.",
        "the first look is kept for the next run"
    );
    let probe = Command::new("ffprobe")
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
        .arg(&made[0].file)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "1080,1920");
    let captions = std::fs::read_to_string(out.join("captions.md")).unwrap();
    assert!(captions.contains("## 01-ca-part-en-vrille.mp4\nBoum 💥 #gta6 #fail"));
    assert!(out.join("moments.json").is_file());

    assert_eq!(
        parts.load(Ordering::SeqCst),
        2,
        "each clip's parts are transcribed again, together: one request per clip"
    );
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen.len(),
        10,
        "a first look, one pick, then one look per bright moment (the dark one never asked), \
         a thread check per kept one, again after a recut, and a viewer per clip made"
    );
    let viewer = seen[8]["body"]["messages"][0]["content"].as_str().unwrap();
    assert!(viewer.contains("never seen this streamer"), "{viewer}");
    // each step is in events.jsonl beside the clips, the moment it is about named
    let steps: Vec<serde_json::Value> = std::fs::read_to_string(out.join("events.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let kinds: Vec<&str> = steps.iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"proposed") && kinds.contains(&"kept") && kinds.contains(&"viewed"));
    assert_eq!(
        kinds.iter().filter(|k| **k == "made").count(),
        made.len(),
        "{kinds:?}"
    );
    assert!(
        steps
            .iter()
            .filter(|s| s["kind"] == "made")
            .all(|s| s["id"].as_u64() > Some(0))
    );
    let thread_system = seen[3]["body"]["messages"][0]["content"].as_str().unwrap();
    assert!(thread_system.contains("loose threads"), "{thread_system}");
    let text_of = |i: usize| {
        seen[i]["body"]["messages"][1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|c| c["text"].as_str())
            .unwrap()
            .to_owned()
    };
    let heard = text_of(3);
    assert!(
        seen[3]["body"]["messages"][1]["content"][0]["type"] == "image_url",
        "the screen where each part starts and ends comes with the words"
    );
    assert!(
        heard.contains("Part 1 (00:01.0 to 00:20.0)")
            && heard.contains("Said in the stream before the clip"),
        "{heard}"
    );
    let again = text_of(4);
    assert!(again.contains("Part 1 (00:00.5 to 00:20.0)"), "{again}");
    assert_eq!(seen[0]["url"], "/v1/chat/completions");
    let pick = seen[1]["body"]["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap();
    assert!(pick.contains("00:00.1 mot0 mot1"));
    assert!(
        pick.contains("00:03.0 [viewers] a viewer clipped from here (20 s, 42 views): \"boum\""),
        "{pick}"
    );
    let system = seen[1]["body"]["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.contains("[viewers]"),
        "the LLM is told what the marks mean"
    );
    assert!(
        system.contains("About this video (from a first look at it):\nA test card"),
        "{system}"
    );
    let image = &seen[2]["body"]["messages"][1]["content"][0];
    assert!(
        image["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,iVBOR")
    );
    let look = seen[2]["body"]["messages"][1]["content"][1]["text"]
        .as_str()
        .unwrap();
    assert!(
        look.contains("The frames go from 00:00.0 to 00:53.0") && look.contains("[viewers]"),
        "{look}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn anthropic_sends_pictures_as_base64_blocks() {
    let (base, seen) = server(vec![json!({"content": [{"type": "text", "text": "ok"}]})]);
    let llm = Anthropic::with_base(&base, "key".into(), "claude-test");
    let answer = llm
        .ask(
            "sys",
            &[Part::Png(b"\x89PNG".to_vec()), Part::Text("hi".into())],
        )
        .unwrap();
    assert_eq!(answer, "ok");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0]["url"], "/v1/messages");
    assert_eq!(seen[0]["body"]["system"], "sys");
    assert_eq!(
        seen[0]["body"]["messages"][0]["content"][0]["source"]["data"],
        "iVBORw=="
    );
}

#[test]
fn a_refusing_llm_says_what_to_check() {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}/v1", server.server_addr().to_ip().unwrap());
    thread::spawn(move || {
        for req in server.incoming_requests() {
            let _ = req.respond(
                tiny_http::Response::from_string(r#"{"error": {"message": "bad key"}}"#)
                    .with_status_code(401),
            );
        }
    });
    let err = OpenAi::new(&base, None, "m")
        .ask("s", &[Part::Text("x".into())])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("bad key") && err.contains("check the API key"),
        "{err}"
    );
}

#[test]
fn a_streams_clip_has_its_webcam_on_top_and_ends_on_the_channel() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    let dir = temp("stream");
    let src = video(&dir);
    let stream = hive_studio::render::Stream::new([0.7, 0.0, 0.3, 0.3], "skeesox", None).unwrap();
    let studio = Studio::new(dir.join("work"), None, None).with_stream(Some(stream));
    let m = hive_studio::Moment {
        id: 0,
        tease: None,
        punch: None,
        keywords: vec![],
        segments: vec![hive_studio::Segment {
            start: 5.0,
            end: 15.0,
        }],
        hook: "Quand le chat devient fou".into(),
        caption: "#twitch".into(),
        kind: String::new(),
        why: String::new(),
        score: 8.0,
        effects: Vec::new(),
    };
    let out = dir.join("clip.mp4");
    let made = studio.make(&src, &[], &m, &out).unwrap();
    assert!(
        (made.seconds - 12.5).abs() < 0.6,
        "10 s, 1.2 s for the reaction to end and the 1.3 s card to follow: {}",
        made.seconds
    );
    let probe = Command::new("ffprobe")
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
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&probe.stdout).trim(), "1080,1920");
}

#[test]
fn a_clip_that_opens_on_its_peak_plays_it_first_then_the_story() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    let dir = temp("tease");
    let src = video(&dir);
    let studio = Studio::new(dir.join("work"), None, None);
    let m = hive_studio::Moment {
        id: 0,
        tease: Some(12.0),
        punch: None,
        keywords: vec![],
        segments: vec![hive_studio::Segment {
            start: 4.0,
            end: 14.0,
        }],
        hook: "Il crie".into(),
        caption: "#backrooms".into(),
        kind: String::new(),
        why: String::new(),
        score: 8.0,
        effects: Vec::new(),
    };
    let made = studio.make(&src, &[], &m, &dir.join("clip.mp4")).unwrap();
    assert!(
        (made.seconds - 12.8).abs() < 0.6,
        "1.6 s of the peak, then the 10 s story and 1.2 s of reaction: {}",
        made.seconds
    );
    assert_eq!(made.moment.tease, Some(12.0));
    assert_eq!(
        made.moment.segments.len(),
        1,
        "the story's parts, the opening apart"
    );
}

#[test]
fn two_creators_cameras_go_on_top_and_nothing_is_added_at_the_end() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    let dir = temp("cams");
    let src = video(&dir);
    let cams = hive_studio::render::Stream::cams(
        vec![[0.02, 0.65, 0.25, 0.3], [0.73, 0.65, 0.25, 0.3]],
        None,
        None,
    )
    .unwrap();
    let studio = Studio::new(dir.join("work"), None, None).with_stream(Some(cams));
    let m = hive_studio::Moment {
        id: 0,
        tease: None,
        punch: None,
        keywords: vec![],
        segments: vec![hive_studio::Segment {
            start: 5.0,
            end: 15.0,
        }],
        hook: "Le duel s'est joué là".into(),
        caption: "#duel".into(),
        kind: String::new(),
        why: String::new(),
        score: 8.0,
        effects: Vec::new(),
    };
    let out = dir.join("clip.mp4");
    let made = studio.make(&src, &[], &m, &out).unwrap();
    assert!(
        (made.seconds - 11.2).abs() < 0.6,
        "10 s and 1.2 s for the reaction to end, no end card: {}",
        made.seconds
    );
    // a video whose cameras were already found isn't looked at again, even without an LLM
    std::fs::write(
        src.with_extension("cams.json"),
        r#"{"cams": [[0.02, 0.65, 0.25, 0.3]]}"#,
    )
    .unwrap();
    assert_eq!(
        studio.find_cams(&src, &|_| {}).unwrap(),
        vec![[0.02, 0.65, 0.25, 0.3]]
    );
}

/// A picture with transparency, for the logo, the banner and the end card.
fn picture(dir: &Path, name: &str, size: &str, colour: &str) -> PathBuf {
    let path = dir.join(name);
    let ok = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg(format!("color=c={colour}@0.8:s={size},format=rgba"))
        .args(["-frames:v", "1"])
        .arg(&path)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    path
}

#[test]
fn a_clip_follows_its_template() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    use hive_studio::template::{ChatZone, Intro, Outro, Sound, Template, Zone};
    let dir = temp("template");
    let src = video(&dir);
    std::fs::write(
        dir.join("source.chat.json"),
        r#"[{"t": 6.0, "user": "kiki", "text": "MDR le saut"}, {"t": 9.0, "user": "zz", "text": "trop fort"}]"#,
    )
    .unwrap();
    let zone = |name: &str, at: [f64; 4], source: Option<[f64; 4]>| Zone {
        name: name.into(),
        at,
        source,
        auto: false,
        picture: None,
        border: None,
        face: None,
    };
    let t = Template {
        background: "#101418".into(),
        zones: vec![
            zone("game", [0.0, 0.32, 1.0, 0.68], None),
            zone("cam", [0.0, 0.0, 0.5, 0.3], Some([0.7, 0.0, 0.3, 0.3])),
            zone("guest", [0.5, 0.0, 0.5, 0.3], Some([0.0, 0.7, 0.3, 0.3])),
            Zone {
                picture: Some(picture(&dir, "logo.png", "300x120", "white")),
                ..zone("logo", [0.68, 0.9, 0.3, 0.08], None)
            },
        ],
        chat: Some(ChatZone {
            at: [0.02, 0.62, 0.6, 0.15],
            lines: 3,
            size: 38,
            style: "bubbles".into(),
            font: "inter".into(),
        }),
        captions: Some(hive_studio::template::CaptionStyle {
            plate: Some("#FFE14D".into()),
            plate_edge: Some("#111111".into()),
            highlight: "#111111".into(),
            tilt: -3.0,
            pop: true,
            font: "archivo".into(),
            uppercase: false,
            ..Default::default()
        }),
        intro: Some(Intro {
            picture: picture(&dir, "banner.png", "700x140", "0x9146FF"),
            at: [0.05, 0.33, 0.7, 0.08],
            seconds: 2.5,
            motion: "rise".into(),
        }),
        outro: Some(Outro {
            picture: Some(picture(&dir, "end.png", "1080x1920", "0x9146FF")),
            follow: None,
            seconds: 1.5,
            fade: true,
        }),
        sound: Some(Sound {
            play: "whoosh".into(),
            volume: 0.6,
        }),
        ..Template::default()
    }
    .checked()
    .unwrap();
    let studio = Studio::new(dir.join("work"), None, None).with_template(Some(t));
    let m = hive_studio::Moment {
        id: 0,
        tease: None,
        punch: None,
        keywords: vec![],
        // two parts: a cut at 5 s of the clip, and every effect
        segments: vec![
            hive_studio::Segment {
                start: 5.0,
                end: 10.0,
            },
            hive_studio::Segment {
                start: 20.0,
                end: 25.0,
            },
        ],
        hook: "Le saut le plus fou".into(),
        caption: "#gta6".into(),
        kind: String::new(),
        why: String::new(),
        score: 8.0,
        effects: vec![
            hive_studio::moment::Effect {
                kind: "scare".into(),
                at: 6.0,
                until: None,
                size: None,
                text: None,
                speed: None,
                x: None,
            },
            hive_studio::moment::Effect {
                kind: "zoom".into(),
                at: 7.0,
                until: Some(9.0),
                size: None,
                text: None,
                speed: None,
                x: None,
            },
            hive_studio::moment::Effect {
                kind: "cam".into(),
                at: 21.0,
                until: Some(24.0),
                size: None,
                text: None,
                speed: None,
                x: None,
            },
        ],
    };
    let out = dir.join("clip.mp4");
    let said = ["il", "a", "sauté", "par", "dessus"]
        .iter()
        .enumerate()
        .map(|(i, w)| hive_studio::Word {
            w: (*w).into(),
            s: 5.8 + i as f64 * 0.35,
            e: 6.1 + i as f64 * 0.35,
            speaker: None,
        })
        .collect::<Vec<_>>();
    let made = studio.make(&src, &said, &m, &out).unwrap();
    assert!(
        (made.seconds - 12.7).abs() < 0.6,
        "the clip, its 1.2 s to end on the reaction, and its card: {}",
        made.seconds
    );
    let frame = dir.join("frame.png");
    let ok = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-ss",
            "1.5",
            "-i",
        ])
        .arg(&out)
        .args(["-frames:v", "1"])
        .arg(&frame)
        .status()
        .unwrap()
        .success();
    assert!(ok && frame.is_file());
    println!("frame at {}", frame.display());
    for at in ["1.1", "3.0", "7.5"] {
        let f = dir.join(format!("frame-{at}.png"));
        let ok = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", at, "-i"])
            .arg(&out)
            .args(["-frames:v", "1"])
            .arg(&f)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        println!("frame at {}", f.display());
    }
}

/// A horror game: nearly black, but a lamp lights part of the picture.
fn lit_dark(dir: &Path) -> PathBuf {
    let path = dir.join("lamp.mp4");
    let ok = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
        .arg("color=0x060606:s=640x360:r=30:d=20,drawbox=x=220:y=100:w=220:h=150:color=0x8a7a50:t=fill")
        .args(["-f", "lavfi", "-i", "color=black:s=640x360:r=30:d=20"])
        .args(["-filter_complex", "[0][1]concat=n=2:v=1:a=0", "-c:v", "libx264", "-preset", "veryfast"])
        .arg(&path)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    path
}

#[test]
fn a_dark_game_lit_by_a_lamp_is_kept_a_black_screen_isnt_unless_asked() {
    if !ffmpeg() {
        eprintln!("ffmpeg isn't installed: skipped");
        return;
    }
    let dir = temp("dark");
    let src = lit_dark(&dir);
    let studio = Studio::new(dir.join("work"), None, None);
    let moment = |a: f64, b: f64| Moment {
        id: 0,
        tease: None,
        punch: None,
        keywords: vec![],
        segments: vec![Segment { start: a, end: b }],
        hook: "h".into(),
        caption: String::new(),
        kind: String::new(),
        why: String::new(),
        score: 5.0,
        effects: Vec::new(),
    };
    let opts = Options::default();
    assert!(
        studio.check(&src, &moment(2.0, 18.0), &opts).unwrap().keep,
        "a lamp in the dark"
    );
    let black = studio.check(&src, &moment(22.0, 38.0), &opts).unwrap();
    assert!(!black.keep && black.reason.contains("black"), "{black:?}");
    let keep_dark = Options {
        keep_dark: true,
        ..Options::default()
    };
    assert!(
        studio
            .check(&src, &moment(22.0, 38.0), &keep_dark)
            .unwrap()
            .keep
    );
}

#[test]
fn three_scouts_read_at_once_and_the_conductor_chooses() {
    if !ffmpeg() {
        return;
    }
    let dir = temp("scouts");
    let src = video(&dir);
    let one = |start: &str, end: &str, hook: &str| {
        chat(
            &json!({"moments": [{"segments": [[start, end]], "hook": hook, "caption": "x #gta6",
                "kind": "surprise", "why": "ça part", "score": 7}]})
            .to_string(),
        )
    };
    let (base, seen) = server(vec![
        one("00:00.5", "00:19.0", "Premier"),
        one("00:19.5", "00:38.0", "Deuxième"),
        one("00:38.5", "00:57.0", "Troisième"),
        chat(
            r#"{"keep": [{"id": 3, "why": "le plus fort"}, {"id": 1, "why": "bon début"}],
                "drop": [{"id": 2, "why": "même scène que le 3"}]}"#,
        ),
    ]);
    let llm: Box<dyn Llm> = Box::new(OpenAi::new(
        &format!("{base}/v1"),
        Some("k".into()),
        "test-model",
    ));
    let studio = Studio::new(dir.join("work"), Some(llm), None);
    let notes = Notes {
        transcript: "00:00.1 mot0 mot1\n00:30.0 boum".into(),
        chat: false,
        loud: false,
        audience: false,
        about: String::new(),
    };
    let opts = Options {
        scouts: 3,
        count: 2,
        guidelines: "Les teasers en parties : à éviter.".into(),
        ..Options::default()
    };
    let chosen = studio
        .moments_from(&src, &notes, &opts, &|line| eprintln!("  {line}"))
        .unwrap();

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 4, "three scouts, then the conductor");
    let system = |i: usize| {
        seen[i]["body"]["messages"][0]["content"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mut angles: Vec<&str> = (0..3)
        .filter_map(|i| {
            let s = system(i);
            ["surprises", "stakes with an outcome", "comment and share"]
                .into_iter()
                .find(|a| s.contains(a))
        })
        .collect();
    angles.sort_unstable();
    assert_eq!(
        angles,
        ["comment and share", "stakes with an outcome", "surprises"],
        "each scout its own angle"
    );
    assert!(system(3).contains("You choose which ones become clips"));
    let asked = seen[3]["body"]["messages"][1]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        asked.contains("Les teasers en parties : à éviter."),
        "{asked}"
    );
    // which hook the conductor saw as 1 and 3 depends on which scout answered first
    let hook_of = |n: usize| {
        let at = asked.find(&format!("\n{n}. [")).map(|i| i + 1).unwrap_or(0);
        let block = &asked[at..];
        let line = block.lines().find(|l| l.starts_with("Hook: ")).unwrap();
        line.trim_start_matches("Hook: ").to_owned()
    };
    let hooks: Vec<&str> = chosen.iter().map(|m| m.hook.as_str()).collect();
    assert_eq!(
        hooks,
        [hook_of(3), hook_of(1)],
        "in the conductor's order, without what it left out"
    );
    assert!(chosen[0].why.contains("le plus fort") || chosen[0].why.contains("bon début"));
    assert_eq!(
        chosen.iter().map(|m| m.id).collect::<Vec<_>>(),
        [3, 1],
        "each keeps the number it had in the conductor's list"
    );
}
