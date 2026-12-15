//! hive: plug Android phones in, and they post your videos and slideshows to TikTok.

#[cfg(feature = "studio")]
mod clips;
mod engine;
mod home;
mod mcp;
mod queue;
mod serve;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use hive_core::{Handle, Media, Post, Serial, Visibility};
use hive_tiktok::{PostAction, Which};

use crate::engine::Hive;
use crate::queue::{Queue, local, parse_time};

/// "0.2.0 (870b7c0, 2026-12-09)": the release and the commit it was built from.
pub const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("HIVE_COMMIT"),
    ", ",
    env!("HIVE_COMMIT_DAY"),
    ")"
);

#[derive(Parser)]
#[command(
    name = "hive",
    version = VERSION,
    about = "Plug Android phones in, and they post your videos and slideshows to TikTok."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// The phones plugged in, and whether each one can post.
    Phones,
    /// Install hive's UI server on the phones (done by itself on first use).
    Setup {
        #[arg(long)]
        phone: Option<Serial>,
    },
    /// Open TikTok on a phone and read the account it is on.
    Check {
        #[arg(long)]
        phone: Option<Serial>,
    },
    /// Post a video, or pictures as a slideshow. With --at, plan it for `hive serve`.
    Post {
        /// One video, or pictures in the order they should show.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// The TikTok account to post on (@handle).
        #[arg(long, short)]
        account: Handle,
        /// The description, #hashtags included.
        #[arg(long, short, default_value = "", conflicts_with = "caption_file")]
        caption: String,
        /// Read the description from a file.
        #[arg(long)]
        caption_file: Option<PathBuf>,
        /// A slideshow's title.
        #[arg(long)]
        title: Option<String>,
        /// Search TikTok's sounds for this and use the first one.
        #[arg(long)]
        sound: Option<String>,
        /// Words to put on the video with TikTok's Text tool ("\\n" between lines).
        #[arg(long)]
        text: Option<String>,
        /// everyone, friends or only-you.
        #[arg(long, default_value = "everyone")]
        visibility: Visibility,
        /// Fill everything in but leave Post for you to tap.
        #[arg(long)]
        draft: bool,
        /// Use this phone only.
        #[arg(long)]
        phone: Option<Serial>,
        /// Plan it: "2026-11-27 18:00" (this computer's time zone).
        #[arg(long)]
        at: Option<String>,
    },
    /// The planned posts (`hive queue rm <id>` to remove one).
    Queue {
        #[command(subcommand)]
        action: Option<QueueAction>,
    },
    /// Run the planned posts, and serve the dashboard and the API.
    Serve {
        /// Where to listen (default from the config: 127.0.0.1:7878).
        #[arg(long)]
        address: Option<String>,
        /// Start again by itself when the hive binary is replaced.
        #[arg(long)]
        reload: bool,
    },
    /// Which phone posts for an account (or every account and its phone).
    Bind {
        account: Option<Handle>,
        /// The phone's serial; leave out to let any phone holding the account post.
        phone: Option<Serial>,
    },
    /// Add a TikTok account to a phone: TikTok mails a code to the address, you type it here.
    SignIn {
        /// The account's email address.
        email: String,
        #[arg(long)]
        phone: Option<Serial>,
    },
    /// An account's latest videos with their views, likes, comments, shares and saves, read on
    /// the phone (as JSON).
    Read {
        account: Handle,
        /// How many of the latest videos.
        #[arg(long, default_value_t = 30)]
        max: usize,
        /// For that many of the latest, their "Video analysis" too (total play time, average
        /// watch time, watched to the end, traffic): read off the screen by the studio's LLM.
        #[arg(long, default_value_t = 0)]
        insights: usize,
        #[arg(long)]
        phone: Option<Serial>,
    },
    /// The account's name and bio as "Edit profile" shows them; with --name, --username, --bio
    /// or --photo, change them.
    Profile {
        account: Handle,
        #[arg(long)]
        phone: Option<Serial>,
        /// The new name shown above the "@handle" (TikTok lets it change once every 7 days).
        #[arg(long)]
        name: Option<String>,
        /// The new handle, without its "@" (once every 30 days): the account goes by it after.
        #[arg(long)]
        username: Option<String>,
        /// The new bio (up to 160 characters; "" empties it).
        #[arg(long)]
        bio: Option<String>,
        /// The new profile photo (jpg, png or webp).
        #[arg(long)]
        photo: Option<PathBuf>,
        /// Every step but Save: the changes are typed and picked, then cancelled.
        #[arg(long)]
        draft: bool,
        /// Only reading: leave the phone on "Edit profile" (to read it with `hive screen --xml`).
        #[arg(long)]
        stay: bool,
    },
    /// Change who can see one of the account's videos, or delete it. The video is the newest
    /// (--nth 1, the default), or the one whose caption starts with --caption.
    Video {
        account: Handle,
        /// Its place in the Videos tab, newest first.
        #[arg(long, conflicts_with_all = ["caption", "all"])]
        nth: Option<usize>,
        /// The start of its caption, as TikTok shows it.
        #[arg(long, conflicts_with = "all")]
        caption: Option<String>,
        /// Every video in the Videos tab, one after the other (with --private only).
        #[arg(long)]
        all: bool,
        /// Only you can see it.
        #[arg(long, group = "action")]
        private: bool,
        /// Only your friends can see it.
        #[arg(long, group = "action")]
        friends: bool,
        /// Everyone can see it.
        #[arg(long, group = "action")]
        public: bool,
        /// Delete it for good (TikTok asks to confirm: hive answers Delete).
        #[arg(long, group = "action")]
        delete: bool,
        /// Every step but the last tap.
        #[arg(long)]
        draft: bool,
        #[arg(long)]
        phone: Option<Serial>,
    },
    /// A picture of the phone's screen, or its UI elements as XML (to fix a selector).
    Screen {
        #[arg(long)]
        phone: Option<Serial>,
        #[arg(long)]
        xml: bool,
        #[arg(long, short, default_value = "screen.png")]
        out: PathBuf,
        /// Keep every new screen while you use the phone, until Ctrl+C: its XML and picture,
        /// in the folder `--out` (`screens` by default), named `<watch>-01`, `-02`…
        #[arg(long, value_name = "NAME")]
        watch: Option<String>,
    },
    /// Use a phone over Wi-Fi: after `adb tcpip 5555` or Android's wireless debugging.
    Connect { address: String },
    /// Where hive keeps its config and data.
    Paths,
    /// Serve Hive's tools over MCP (stdio), for Claude and other MCP clients.
    Mcp,
    /// Make vertical clips from a long video: transcript, moments picked by an LLM, cuts.
    #[cfg(feature = "studio")]
    Clips {
        #[command(subcommand)]
        action: clips::ClipsAction,
    },
}

#[derive(Subcommand)]
enum QueueAction {
    Rm { id: String },
}

fn say(line: &str) {
    println!("  {line}");
}

fn pick_phone(hive: &Hive, phone: Option<Serial>) -> Result<Serial> {
    Ok(match phone {
        Some(p) => p,
        None => hive.only_phone()?,
    })
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Paths => {
            let home = home::Home::locate()?;
            println!("config: {}", home.config_dir.display());
            println!("data:   {}", home.data_dir.display());
        }
        Command::Phones => {
            let hive = Hive::open()?;
            let phones = hive.phones()?;
            if phones.is_empty() {
                println!(
                    "No phone plugged in. Plug one in with USB debugging on (Developer options)."
                );
            }
            for v in phones {
                let p = &v.phone;
                let state = match (&v.blocker, v.busy) {
                    (_, true) => "posting right now".to_owned(),
                    (Some(b), _) => b.clone(),
                    (None, _) => "ready".to_owned(),
                };
                println!("{}  {}  {state}", p.label(), p.serial);
                if let Some(s) = &p.status {
                    let lock = match (s.lock.secure, s.lock.showing) {
                        (Some(true), _) => "code",
                        (Some(false), _) => "no code",
                        _ => "?",
                    };
                    println!(
                        "    Android {}, battery {}%{}, screen {}, lock: {lock}, TikTok {}",
                        s.android,
                        s.battery.map_or("?".into(), |b| b.to_string()),
                        if s.charging { " charging" } else { "" },
                        if s.awake == Some(true) { "on" } else { "off" },
                        if s.tiktok.is_some() {
                            "installed"
                        } else {
                            "missing"
                        },
                    );
                }
                if let Some(c) = &v.notes.current {
                    let seen: Vec<String> =
                        v.notes.accounts.keys().map(|h| format!("@{h}")).collect();
                    println!("    TikTok on @{c}; accounts seen: {}", seen.join(", "));
                }
                if !v.bound.is_empty() {
                    let bound: Vec<String> = v.bound.iter().map(|h| format!("@{h}")).collect();
                    println!("    posts for {}", bound.join(", "));
                }
            }
        }
        Command::Setup { phone } => {
            let hive = Hive::open()?;
            let phones = match phone {
                Some(p) => vec![p],
                None => hive
                    .phones()?
                    .into_iter()
                    .filter(|v| v.phone.state == "device")
                    .map(|v| v.phone.serial)
                    .collect(),
            };
            if phones.is_empty() {
                bail!("no phone plugged in");
            }
            for p in phones {
                let installed = hive.setup(&p)?;
                println!(
                    "{p}: UI server {}",
                    if installed {
                        "installed"
                    } else {
                        "already there"
                    }
                );
            }
        }
        Command::Check { phone } => {
            let hive = Hive::open()?;
            let p = pick_phone(&hive, phone)?;
            let h = hive.check(&p, &mut say)?;
            println!("TikTok on {p} is on @{h}");
        }
        Command::Post {
            files,
            account,
            caption,
            caption_file,
            title,
            sound,
            text,
            visibility,
            draft,
            phone,
            at,
        } => {
            let caption = match caption_file {
                Some(f) => std::fs::read_to_string(&f)
                    .with_context(|| format!("reading {}", f.display()))?,
                None => caption,
            };
            let files = files
                .into_iter()
                .map(|f| {
                    std::fs::canonicalize(&f).with_context(|| format!("{} not found", f.display()))
                })
                .collect::<Result<Vec<_>>>()?;
            let post = Post {
                account,
                media: Media::from_files(files)?,
                caption,
                title,
                sound,
                text: text
                    .map(|t| t.replace("\\n", "\n"))
                    .filter(|t| !t.trim().is_empty()),
                visibility,
                draft,
            };
            let hive = Hive::open()?;
            if let Some(at) = at {
                let entry = Queue::new(&hive.home).add(post, parse_time(&at)?)?;
                println!(
                    "planned for {} ({}): `hive serve` will post it",
                    local(entry.at),
                    entry.id
                );
                return Ok(());
            }
            println!("posting on @{}", post.account);
            let cancel = hive_core::Cancel::new();
            let on_stop = cancel.clone();
            // first Ctrl+C: stop at the next step and clean the phone up; second: quit now
            let _ = ctrlc::set_handler(move || {
                if on_stop.is_cancelled() {
                    std::process::exit(130);
                }
                eprintln!("\ncancelling at the next step (Ctrl+C again to quit now)");
                on_stop.cancel();
            });
            let done = hive.post(&post, phone.as_ref(), &cancel, &mut say)?;
            for n in &done.report.notes {
                say(n);
            }
            for p in &done.report.problems {
                println!("  to finish on the phone: {p}");
            }
            println!(
                "{}",
                if done.report.posted {
                    "posted"
                } else {
                    "left on the phone for you to finish"
                }
            );
        }
        Command::Queue { action } => {
            let hive = Hive::open()?;
            let q = Queue::new(&hive.home);
            match action {
                Some(QueueAction::Rm { id }) => {
                    let e = q.remove(&id)?;
                    println!("removed {} ({})", e.id, local(e.at));
                }
                None => {
                    let entries = q.entries()?;
                    if entries.is_empty() {
                        println!("nothing planned");
                    }
                    for e in entries {
                        let status = format!("{:?}", e.status).to_lowercase();
                        let first = e.post.media.files()[0]
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        println!(
                            "{}  {}  {status:<8} @{}  {first}  {}",
                            e.id,
                            local(e.at),
                            e.post.account,
                            e.note
                        );
                    }
                }
            }
        }
        Command::Serve { address, reload } => serve::serve(Hive::open()?, address, reload)?,
        Command::Mcp => mcp::run()?,
        #[cfg(feature = "studio")]
        Command::Clips { action } => clips::run(action)?,
        Command::Bind { account, phone } => {
            let home = home::Home::locate()?;
            let mut config = home.config()?;
            match account {
                None => {
                    if config.accounts.is_empty() {
                        println!("no account bound: any phone holding an account posts for it");
                    }
                    for (h, a) in &config.accounts {
                        println!(
                            "@{h}  {}",
                            a.phone
                                .as_ref()
                                .map_or("any phone".into(), |p| p.to_string())
                        );
                    }
                }
                Some(h) => {
                    config.accounts.entry(h.clone()).or_default().phone = phone.clone();
                    home.save_config(&config)?;
                    match phone {
                        Some(p) => println!("@{h} posts from {p}"),
                        None => println!("@{h} posts from any phone that holds it"),
                    }
                }
            }
        }
        Command::Read {
            account,
            max,
            insights,
            phone,
        } => {
            let hive = Hive::open()?;
            let mut say = |s: &str| eprintln!("{s}");
            let posts = hive.read_posts(&account, phone.as_ref(), max, insights, &mut say)?;
            println!("{}", serde_json::to_string_pretty(&posts)?);
        }
        Command::Profile {
            account,
            phone,
            name,
            username,
            bio,
            photo,
            draft,
            stay,
        } => {
            let hive = Hive::open()?;
            let mut say = |s: &str| eprintln!("{s}");
            if name.is_none() && username.is_none() && bio.is_none() && photo.is_none() {
                let seen = hive.profile(&account, phone.as_ref(), stay, &mut say)?;
                println!("{}", serde_json::to_string_pretty(&seen)?);
            } else {
                let report = hive.change_profile(
                    &account,
                    phone.as_ref(),
                    name,
                    username,
                    bio,
                    photo.as_deref(),
                    draft,
                    &mut say,
                )?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
        }
        Command::Video {
            account,
            nth,
            caption,
            all,
            private,
            friends,
            public,
            delete,
            draft,
            phone,
        } => {
            let action = if delete {
                PostAction::Delete
            } else if private {
                PostAction::Show(Visibility::OnlyYou)
            } else if friends {
                PostAction::Show(Visibility::Friends)
            } else if public {
                PostAction::Show(Visibility::Everyone)
            } else {
                bail!("say what to do with it: --private, --friends, --public or --delete");
            };
            let hive = Hive::open()?;
            let mut say = |s: &str| eprintln!("{s}");
            if all {
                // the others stay in the Videos tab, deleting all is never one command
                if action != PostAction::Show(Visibility::OnlyYou) {
                    bail!("--all goes with --private only");
                }
                let done = hive.hide_all(&account, phone.as_ref(), draft, &mut say)?;
                println!("{}", serde_json::to_string_pretty(&done)?);
            } else {
                let which = match caption {
                    Some(c) => Which::Caption(c),
                    None => Which::Nth(nth.unwrap_or(1).max(1)),
                };
                let report =
                    hive.change_post(&account, phone.as_ref(), &which, action, draft, &mut say)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
        }
        Command::SignIn { email, phone } => {
            let hive = Hive::open()?;
            let p = pick_phone(&hive, phone)?;
            let mut say = |s: &str| println!("{s}");
            hive.sign_in(&p, &email, &mut say)?;
            print!("the code TikTok mailed to {email}: ");
            std::io::Write::flush(&mut std::io::stdout())?;
            let mut code = String::new();
            std::io::stdin().read_line(&mut code)?;
            let h = hive.sign_in_code(&p, code.trim(), &mut say)?;
            println!("@{h} is on the phone");
        }
        Command::Screen {
            phone,
            xml,
            out,
            watch,
        } => {
            let hive = Hive::open()?;
            let p = pick_phone(&hive, phone)?;
            if let Some(name) = watch {
                let dir = if out.as_os_str() == "screen.png" {
                    PathBuf::from("screens")
                } else {
                    out
                };
                let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let on_stop = stop.clone();
                let _ = ctrlc::set_handler(move || {
                    on_stop.store(true, std::sync::atomic::Ordering::Relaxed)
                });
                println!(
                    "use the phone: every new screen goes to {}/ (Ctrl+C when done)",
                    dir.display()
                );
                let n = hive.watch_screens(&p, &dir, &name, &stop, &mut |l| println!("  {l}"))?;
                println!("{n} screens in {}", dir.display());
            } else if xml {
                let out = if out.as_os_str() == "screen.png" {
                    PathBuf::from("screen.xml")
                } else {
                    out
                };
                std::fs::write(&out, hive.screen_xml(&p)?)?;
                println!("saved {}", out.display());
            } else {
                std::fs::write(&out, hive.device(&p).screencap()?)?;
                println!("saved {}", out.display());
            }
        }
        Command::Connect { address } => {
            let hive = Hive::open()?;
            println!("{}", hive.adb.connect(&address)?.trim());
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hive: {e:#}");
            ExitCode::FAILURE
        }
    }
}
