//! One post, start to end, on whichever phone holds the account.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use hive_adb::{
    Adb, AdbDevice, GalleryKind, LEFTOVER_MIN, open_up, push_to_gallery, remove_from_gallery, rest,
    rest_here, sweep_gallery,
};
use hive_core::{
    Cancel, Device, Error, Handle, Media, Phone, PhoneMemory, PhoneNotes, Post, PostReport, Serial,
    Visibility, choose_phones,
};
use hive_tiktok::{
    App, OwnPost, PostAction, PostChange, ProfileChange, ProfileReport, ProfileSeen, Scroll,
    TikTok, Which,
};
use hive_uia2::{Session, ensure_installed};
use jiff::Zoned;
use serde::Serialize;

use crate::home::{Config, Home, read_json, write_json};

/// A phone as hive shows it: adb's view, what hive remembers, whether it is posting now.
#[derive(Debug, Clone, Serialize)]
pub struct PhoneView {
    #[serde(flatten)]
    pub phone: Phone,
    pub blocker: Option<String>,
    pub busy: bool,
    pub notes: PhoneNotes,
    /// Accounts set to post from this phone in the config.
    pub bound: Vec<Handle>,
}

/// A post that went through on a phone (or was left on it for a person to finish).
#[derive(Debug, Clone, Serialize)]
pub struct Posted {
    pub phone: Serial,
    pub report: PostReport,
}

pub struct Hive {
    pub home: Home,
    pub adb: Adb,
    pub app: App,
    memory: Mutex<()>,
}

fn now() -> String {
    Zoned::now().strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A phone being driven by this process: the file says so to every other hive process.
struct PhoneLock(PathBuf);

impl PhoneLock {
    fn path(home: &Home, serial: &Serial) -> PathBuf {
        home.locks_dir()
            .join(format!("{}.lock", serial.as_str().replace(':', "_")))
    }

    fn holder_alive(path: &PathBuf) -> bool {
        let Ok(text) = fs::read_to_string(path) else {
            return false;
        };
        let pid = text.trim();
        if cfg!(target_os = "linux") {
            return PathBuf::from(format!("/proc/{pid}")).exists();
        }
        // elsewhere: trust a lock for 30 minutes
        fs::metadata(path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| {
                SystemTime::now().duration_since(t).unwrap_or_default() < Duration::from_secs(1800)
            })
    }

    fn busy(home: &Home, serial: &Serial) -> bool {
        let p = Self::path(home, serial);
        p.exists() && Self::holder_alive(&p)
    }

    fn take(home: &Home, serial: &Serial) -> Option<Self> {
        let p = Self::path(home, serial);
        fs::create_dir_all(home.locks_dir()).ok()?;
        if p.exists() && !Self::holder_alive(&p) {
            let _ = fs::remove_file(&p);
        }
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
            .ok()?;
        use std::io::Write;
        let _ = write!(f, "{}", std::process::id());
        Some(Self(p))
    }
}

impl Drop for PhoneLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Hive {
    pub fn open() -> Result<Self> {
        let home = Home::locate()?;
        let app = App::load(Some(&home.selectors_file()))?;
        Ok(Self {
            adb: Adb::find()?,
            app,
            home,
            memory: Mutex::new(()),
        })
    }

    pub fn config(&self) -> Result<Config> {
        self.home.config()
    }

    pub fn memory(&self) -> PhoneMemory {
        read_json(&self.home.phones_file()).unwrap_or_default()
    }

    fn remember(&self, f: impl FnOnce(&mut PhoneMemory)) {
        let _guard = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.memory();
        f(&mut m);
        let _ = write_json(&self.home.phones_file(), &m);
    }

    pub fn phones(&self) -> Result<Vec<PhoneView>> {
        let config = self.config()?;
        let memory = self.memory();
        Ok(self
            .adb
            .phones()?
            .into_iter()
            .map(|phone| PhoneView {
                blocker: phone.blocker().map(|b| b.to_string()),
                busy: PhoneLock::busy(&self.home, &phone.serial),
                notes: memory.get(&phone.serial).cloned().unwrap_or_default(),
                bound: config
                    .accounts
                    .iter()
                    .filter(|(_, a)| a.phone.as_ref() == Some(&phone.serial))
                    .map(|(h, _)| h.clone())
                    .collect(),
                phone,
            })
            .collect())
    }

    pub fn device(&self, serial: &Serial) -> AdbDevice {
        self.adb.device(serial.clone())
    }

    /// Make `post` on a phone that holds its account (only `only` when given). Errors with
    /// `NoPhone` when no phone could even try: plugged out, locked with a code, busy.
    pub fn post(
        &self,
        post: &Post,
        only: Option<&Serial>,
        cancel: &Cancel,
        say: &mut dyn FnMut(&str),
    ) -> Result<Posted, Error> {
        for f in post.media.files() {
            if !f.is_file() {
                return Err(Error::Invalid(format!("{} isn't a file", f.display())));
            }
        }
        let config = self.config().map_err(|e| Error::Invalid(e.to_string()))?;
        if !post.draft {
            self.hold(&post.account, &config)?;
        }
        let around = (!post.draft)
            .then(|| self.around_post(&post.account, &config))
            .flatten();
        let mut phones = self.adb.phones()?;
        if let Some(only) = only {
            phones.retain(|p| &p.serial == only);
        }
        let busy: Vec<Serial> = phones
            .iter()
            .filter(|p| PhoneLock::busy(&self.home, &p.serial))
            .map(|p| p.serial.clone())
            .collect();
        let bound = config
            .accounts
            .get(&post.account)
            .and_then(|a| a.phone.as_ref());
        let choice = choose_phones(
            &post.account,
            &phones,
            bound.or(only),
            &self.memory(),
            &busy,
        );
        let mut skipped = choice.skipped;
        for serial in choice.phones {
            cancel.check()?;
            let label = phones
                .iter()
                .find(|p| p.serial == serial)
                .map(|p| p.label().to_owned())
                .unwrap_or_default();
            let Some(_lock) = PhoneLock::take(&self.home, &serial) else {
                skipped.push(format!("{label}: busy posting"));
                continue;
            };
            match self.region_for(&serial, &post.account, &config) {
                Ok(Some(r)) if !r.verdict.ok() => {
                    skipped.push(format!(
                        "{label}: it doesn't look like it is in {} ({})",
                        r.country,
                        r.verdict.blocking.join("; ")
                    ));
                    continue;
                }
                Err(e) if e.is_waiting() => {
                    skipped.push(format!("{label}: {e}"));
                    continue;
                }
                Err(e) => return Err(e),
                Ok(_) => {}
            }
            say(&format!("{label} ({serial}): waking it up"));
            let dev = self.device(&serial);
            let restore = match open_up(&dev) {
                Ok(r) => r,
                Err(e) if e.is_waiting() => {
                    skipped.push(format!("{label}: {e}"));
                    continue;
                }
                Err(e) => return Err(e),
            };
            self.remember(|m| m.set_model(&serial, &label));
            let swept = sweep_gallery(&dev, LEFTOVER_MIN);
            if swept > 0 {
                say(&format!(
                    "deleted {swept} old videos hive had left on the phone"
                ));
            }
            match self.post_on(&dev, post, around, cancel, say) {
                Ok((report, pushed)) => {
                    if report.posted {
                        self.log_post(&post.account);
                        self.remember(|m| m.posted(&serial, &post.account, &now()));
                        remove_from_gallery(&dev, &pushed);
                        rest(&dev, &restore);
                    } else {
                        // left on the post screen for a person: keep the files and the screen
                        self.remember(|m| m.has(&serial, &post.account, &now()));
                    }
                    return Ok(Posted {
                        phone: serial,
                        report,
                    });
                }
                Err((Error::NotOnPhone { current, .. }, pushed)) => {
                    say(&format!(
                        "@{} isn't on {label} (TikTok is on {current}): next phone",
                        post.account
                    ));
                    let current = Handle::new(&current).ok();
                    self.remember(|m| m.lacks(&serial, &post.account, current.as_ref(), &now()));
                    remove_from_gallery(&dev, &pushed);
                    rest(&dev, &restore);
                    skipped.push(format!(
                        "{label}: @{} isn't logged in to its TikTok",
                        post.account
                    ));
                }
                Err((e, pushed)) => {
                    if matches!(e, Error::Cancelled) {
                        // drop the half-made post: TikTok reopens on its home screen
                        let _ = dev.shell(&format!("am force-stop {}", self.app.package));
                        say("cancelled: the half-made post was dropped, nothing was posted");
                    }
                    remove_from_gallery(&dev, &pushed);
                    rest(&dev, &restore);
                    if matches!(e, Error::PhoneGone(_)) {
                        skipped.push(format!("{label}: unplugged during the post"));
                        continue;
                    }
                    return Err(e);
                }
            }
        }
        Err(Error::NoPhone {
            handle: post.account.clone(),
            why: if skipped.is_empty() {
                "no phone plugged in".into()
            } else {
                skipped.join("; ")
            },
        })
    }

    /// The post on one phone that is awake and open: UI server, account, files, TikTok.
    fn post_on(
        &self,
        dev: &AdbDevice,
        post: &Post,
        around: Option<Scroll>,
        cancel: &Cancel,
        say: &mut dyn FnMut(&str),
    ) -> Result<(PostReport, hive_adb::Pushed), (Error, hive_adb::Pushed)> {
        let none = hive_adb::Pushed::default();
        cancel.check().map_err(|e| (e, none.clone()))?;
        match ensure_installed(dev, &self.home.apks_dir()) {
            Ok(true) => say("installed hive's UI server on the phone"),
            Ok(false) => {}
            Err(e) => return Err((e, none)),
        }
        say("starting the UI server");
        let mut session = Session::start(dev.clone()).map_err(|e| (e, none.clone()))?;
        let mut tiktok = TikTok::new(&mut session, dev, &self.app, say).with_cancel(cancel.clone());
        let stamp = Zoned::now().strftime("%Y%m%d-%H%M%S").to_string();
        if let Err(e) = tiktok.open_on(&post.account) {
            if !matches!(e, Error::NotOnPhone { .. } | Error::Cancelled) && !e.is_waiting() {
                let xml = tiktok.everything_xml();
                self.keep_wrong_screen(dev.serial(), &stamp, xml, say);
            }
            return Err((e, none));
        }
        // a new account scrolls a while before its video, and again after: how a person posts
        let mut scrolled = Vec::new();
        if let Some(plan) = around {
            match tiktok.scroll_for_you(plan) {
                Ok(r) => scrolled.extend(r.notes),
                Err(Error::Cancelled) => return Err((Error::Cancelled, none)),
                Err(e) => scrolled.push(format!("the scroll before stopped: {e}")),
            }
        }
        let (kind, files): (GalleryKind, Vec<&std::path::Path>) = match &post.media {
            Media::Video { file } => (GalleryKind::Video, vec![file.as_path()]),
            Media::Slideshow { images } => (
                GalleryKind::Image,
                images.iter().map(PathBuf::as_path).collect(),
            ),
        };
        let pushed = push_to_gallery(dev, kind, &files, &stamp).map_err(|e| (e, none.clone()))?;
        if let Err(e) = cancel.check() {
            return Err((e, pushed));
        }
        let mut tiktok = TikTok::new(&mut session, dev, &self.app, say).with_cancel(cancel.clone());
        let mut result = tiktok.publish_here(post);
        // TikTok got stuck on the way and Post was never tapped: nothing is out, so the same post
        // is made once more from a fresh start before anyone is asked to finish it by hand
        if !post.draft && again_is_safe(&result) {
            let why = match &result {
                Ok(r) => r.problems.join("; "),
                Err(e) => e.to_string(),
            };
            let xml = tiktok.everything_xml();
            drop(tiktok);
            self.keep_wrong_screen(dev.serial(), &stamp, xml, say);
            say(&format!("{why}: nothing was posted, starting over once"));
            tiktok = TikTok::new(&mut session, dev, &self.app, say).with_cancel(cancel.clone());
            result = tiktok
                .start_over(&post.account)
                .and_then(|()| tiktok.publish_here(post));
        }
        if let (Some(plan), Ok(report)) = (around, result.as_mut())
            && report.posted
        {
            report.notes.append(&mut scrolled);
            // the video is up: what's left can't undo it, so a cancel just ends the scroll
            if let Ok(r) = tiktok.scroll_for_you(plan) {
                report.notes.extend(r.notes);
            }
        }
        // what the phone showed when a step went wrong: what fixing it starts from
        if result.as_ref().map_or(true, |r| !r.problems.is_empty()) {
            let xml = tiktok.everything_xml();
            drop(tiktok);
            self.keep_wrong_screen(dev.serial(), &format!("{stamp}-end"), xml, say);
        }
        match result {
            Ok(report) => Ok((report, pushed)),
            Err(e) => Err((e, pushed)),
        }
    }

    fn keep_wrong_screen(
        &self,
        serial: &Serial,
        stamp: &str,
        xml: Result<String, Error>,
        say: &mut dyn FnMut(&str),
    ) {
        if let Ok(xml) = xml
            && let Some(path) = self.keep_screen(serial, stamp, &xml)
        {
            say(&format!("the phone's screen is kept in {}", path.display()));
        }
    }

    /// Keep the screen's XML of a post that went wrong, the last 30 only: it holds the
    /// account's notifications and handles, so it stays on this computer.
    fn keep_screen(&self, serial: &Serial, stamp: &str, xml: &str) -> Option<PathBuf> {
        let dir = self.home.data_dir.join("screens");
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{stamp}-{serial}.xml"));
        fs::write(&path, xml).ok()?;
        let mut all: Vec<PathBuf> = fs::read_dir(&dir)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "xml"))
            .collect();
        all.sort();
        for old in all.iter().rev().skip(30) {
            let _ = fs::remove_file(old);
        }
        Some(path)
    }

    /// Wake the phone, open TikTok and read the account it is on.
    pub fn check(&self, serial: &Serial, say: &mut dyn FnMut(&str)) -> Result<Handle, Error> {
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        let dev = self.device(serial);
        let restore = open_up(&dev)?;
        let result = (|| {
            if ensure_installed(&dev, &self.home.apks_dir())? {
                say("installed hive's UI server on the phone");
            }
            let mut session = Session::start(dev.clone())?;
            TikTok::new(&mut session, &dev, &self.app, say).current_account()
        })();
        rest(&dev, &restore);
        let handle = result?;
        self.remember(|m| m.has(serial, &handle, &now()));
        Ok(handle)
    }

    /// Sign another account in to TikTok, first half: up to the screen asking for the code
    /// TikTok mails to `email`. The phone is left there, for `sign_in_code`.
    pub fn sign_in(
        &self,
        serial: &Serial,
        email: &str,
        say: &mut dyn FnMut(&str),
    ) -> Result<(), Error> {
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        let dev = self.device(serial);
        let restore = open_up(&dev)?;
        let result = (|| {
            ensure_installed(&dev, &self.home.apks_dir())?;
            let mut session = Session::start(dev.clone())?;
            TikTok::new(&mut session, &dev, &self.app, say).start_sign_in(email)
        })();
        // the screen stays where it is: the code comes next, or a person looks at what's wrong
        rest_here(&dev, &restore);
        result
    }

    /// Sign-in, second half: the code from TikTok's email, then the account it signed in to.
    pub fn sign_in_code(
        &self,
        serial: &Serial,
        code: &str,
        say: &mut dyn FnMut(&str),
    ) -> Result<Handle, Error> {
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        let dev = self.device(serial);
        let restore = open_up(&dev)?;
        let result = (|| {
            let mut session = Session::start(dev.clone())?;
            TikTok::new(&mut session, &dev, &self.app, say).finish_sign_in(code)
        })();
        match &result {
            Ok(handle) => {
                rest(&dev, &restore);
                self.remember(|m| m.has(serial, handle, &now()));
            }
            // still on the code screen for another try
            Err(_) => rest_here(&dev, &restore),
        }
        result
    }

    /// The account's latest videos and their counts, read on a phone that holds it; for the
    /// `insights` latest, their "Video analysis" too, read by the studio's LLM once the phone
    /// is free again.
    pub fn read_posts(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        max: usize,
        insights: usize,
        say: &mut dyn FnMut(&str),
    ) -> Result<Vec<ReadPost>, Error> {
        let posts = self.read_on_phone(account, only, max, insights, say)?;
        let shot = posts.iter().filter(|p| !p.captures.is_empty()).count();
        let read = |p: &OwnPost, say: &mut dyn FnMut(&str)| -> Option<serde_json::Value> {
            // read box by box on the phone; pictures only when its words stayed hidden
            if let Some(i) = &p.insights {
                return serde_json::to_value(i).ok();
            }
            if p.captures.is_empty() {
                return None;
            }
            #[cfg(feature = "studio")]
            {
                match crate::clips::read_insights(&self.home, &p.captures) {
                    Ok(v) => v,
                    Err(e) => {
                        say(&format!("couldn't read an analysis: {e}"));
                        None
                    }
                }
            }
            #[cfg(not(feature = "studio"))]
            {
                let _ = say;
                None
            }
        };
        if shot > 0 {
            say(&format!("reading {shot} analyses off their pictures"));
        }
        let mut out = Vec::with_capacity(posts.len());
        for mut p in posts {
            let insights = read(&p, say);
            // the bar under a video may not say its views: its analysis does
            if p.views.is_none() {
                p.views = insights
                    .as_ref()
                    .and_then(|i| i["views"].as_f64())
                    .map(|v| v.round() as u64);
            }
            out.push(ReadPost { post: p, insights });
        }
        if shot > 0 && out.iter().all(|p| p.insights.is_none()) {
            say("no analysis read: set studio.llm in the config (hive built with the studio)");
        }
        Ok(out)
    }

    fn read_on_phone(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        max: usize,
        insights: usize,
        say: &mut dyn FnMut(&str),
    ) -> Result<Vec<OwnPost>, Error> {
        self.on_account_phone(account, only, false, &Cancel::new(), say, |tt| {
            tt.read_own_posts(account, max, insights)
        })
    }

    /// `work` on TikTok, on a phone holding `account` (locked meanwhile). With `stay`, the
    /// phone is left on the screen `work` ended on, for a person or `hive screen` to look at.
    pub(crate) fn on_account_phone<T>(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        stay: bool,
        cancel: &Cancel,
        say: &mut dyn FnMut(&str),
        work: impl FnOnce(&mut TikTok<'_, Session, AdbDevice>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let config = self.config().map_err(|e| Error::Invalid(e.to_string()))?;
        let mut phones = self.adb.phones()?;
        if let Some(only) = only {
            phones.retain(|p| &p.serial == only);
        }
        let busy: Vec<Serial> = phones
            .iter()
            .filter(|p| PhoneLock::busy(&self.home, &p.serial))
            .map(|p| p.serial.clone())
            .collect();
        let bound = config.accounts.get(account).and_then(|a| a.phone.as_ref());
        let choice = choose_phones(account, &phones, bound.or(only), &self.memory(), &busy);
        let Some(serial) = choice.phones.into_iter().next() else {
            return Err(Error::NoPhone {
                handle: account.clone(),
                why: choice.skipped.join("; "),
            });
        };
        let _lock = PhoneLock::take(&self.home, &serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        // TikTok opened from the wrong country places the account there for good
        if let Some(r) = self.region_for(&serial, account, &config)?
            && !r.verdict.ok()
        {
            return Err(Error::PhoneBlocked {
                serial,
                why: format!(
                    "it doesn't look like it is in {} yet: {}",
                    r.country,
                    r.verdict.blocking.join("; ")
                ),
            });
        }
        let dev = self.device(&serial);
        let restore = open_up(&dev)?;
        let result = (|| {
            ensure_installed(&dev, &self.home.apks_dir())?;
            let mut session = Session::start(dev.clone())?;
            work(&mut TikTok::new(&mut session, &dev, &self.app, say).with_cancel(cancel.clone()))
        })();
        if stay {
            rest_here(&dev, &restore);
        } else {
            rest(&dev, &restore);
        }
        if result.is_ok() {
            self.remember(|m| m.has(&serial, account, &now()));
        }
        result
    }

    /// The account's name and bio as "Edit profile" shows them.
    pub fn profile(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        stay: bool,
        say: &mut dyn FnMut(&str),
    ) -> Result<ProfileSeen, Error> {
        self.on_account_phone(account, only, stay, &Cancel::new(), say, |tt| {
            tt.open_edit_profile(account)?;
            tt.read_edit_profile()
        })
    }

    /// Change the account's name, username, bio and photo from "Edit profile". The photo is
    /// pushed into the phone's gallery for the picker, and taken out again once it's done.
    #[allow(clippy::too_many_arguments)]
    pub fn change_profile(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        name: Option<String>,
        username: Option<String>,
        bio: Option<String>,
        photo: Option<&std::path::Path>,
        draft: bool,
        say: &mut dyn FnMut(&str),
    ) -> Result<ProfileReport, Error> {
        if let Some(photo) = photo {
            let ext = photo
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                return Err(Error::Invalid(format!(
                    "{} isn't a picture TikTok takes (jpg, png or webp)",
                    photo.display()
                )));
            }
        }
        let change = ProfileChange {
            name,
            username,
            bio,
            photo: photo.is_some(),
            draft,
        };
        self.on_account_phone(account, only, false, &Cancel::new(), say, |tt| {
            tt.open_edit_profile(account)?;
            let pushed = match photo {
                Some(photo) => {
                    let stamp = Zoned::now().strftime("%Y%m%d-%H%M%S").to_string();
                    Some(push_to_gallery(
                        tt.device(),
                        GalleryKind::Image,
                        &[photo],
                        &stamp,
                    )?)
                }
                None => None,
            };
            let report = tt.change_profile(&change);
            if let Some(pushed) = &pushed {
                remove_from_gallery(tt.device(), pushed);
            }
            report
        })
    }

    /// Change who can see one of the account's videos, or delete it, on a phone holding it.
    pub fn change_post(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        which: &Which,
        action: PostAction,
        draft: bool,
        say: &mut dyn FnMut(&str),
    ) -> Result<PostChange, Error> {
        self.on_account_phone(account, only, false, &Cancel::new(), say, |tt| {
            tt.change_post(account, which, action, draft)
        })
    }

    /// Every video still in the account's Videos tab set to "Only you", newest first: each one
    /// leaves the tab once private, so the newest is always the next. Stops at the first that
    /// doesn't change, or that stays in the tab. A draft goes through the first only.
    pub fn hide_all(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        draft: bool,
        say: &mut dyn FnMut(&str),
    ) -> Result<Vec<PostChange>, Error> {
        self.on_account_phone(account, only, false, &Cancel::new(), say, |tt| {
            let mut done: Vec<PostChange> = Vec::new();
            loop {
                let r = match tt.change_post(
                    account,
                    &Which::Nth(1),
                    PostAction::Show(Visibility::OnlyYou),
                    draft,
                ) {
                    Ok(r) => r,
                    // nothing left in the Videos tab
                    Err(Error::Invalid(_)) => break,
                    Err(e) => return Err(e),
                };
                // private already yet still in the tab: going on would loop on it
                let stuck = r.notes.iter().any(|n| n.ends_with("already"));
                let stop = draft || !r.done || stuck;
                done.push(r);
                if stop {
                    break;
                }
            }
            Ok(done)
        })
    }

    /// Install the UI server on the phone. True when it was missing.
    pub fn setup(&self, serial: &Serial) -> Result<bool, Error> {
        let dev = self.device(serial);
        if ensure_installed(&dev, &self.home.apks_dir())? {
            return Ok(true);
        }
        // there, but does it start? One that doesn't is installed again
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        if Session::start(dev.clone()).is_ok() {
            return Ok(false);
        }
        hive_uia2::reinstall(&dev, &self.home.apks_dir())?;
        Session::start(dev)?;
        Ok(true)
    }

    /// The screen's elements as XML (to fix a selector).
    pub fn screen_xml(&self, serial: &Serial) -> Result<String, Error> {
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        let dev = self.device(serial);
        ensure_installed(&dev, &self.home.apks_dir())?;
        let mut session = Session::start(dev.clone())?;
        hive_core::Ui::source(&mut session)
    }

    /// Every new screen while someone uses the phone, until `stop`: its XML and its picture,
    /// `<prefix>-01.xml` and `.png`, then `-02`… in `dir`. A screen is new once its elements
    /// changed and stayed so for a moment (not every frame of a video playing). How a flow
    /// gets written: do it once by hand, then read the screens.
    pub fn watch_screens(
        &self,
        serial: &Serial,
        dir: &std::path::Path,
        prefix: &str,
        stop: &std::sync::atomic::AtomicBool,
        say: &mut dyn FnMut(&str),
    ) -> Result<usize, Error> {
        use std::sync::atomic::Ordering;
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        let dev = self.device(serial);
        ensure_installed(&dev, &self.home.apks_dir())?;
        let mut session = Session::start(dev.clone())?;
        fs::create_dir_all(dir)?;
        let mut saved = String::new();
        let mut seen = String::new();
        let mut n = 0;
        let mut moved = std::time::Instant::now();
        let mut looks = 0u32;
        while !stop.load(Ordering::Relaxed) {
            let xml = hive_core::Ui::source(&mut session)?;
            let print = screen_print(&xml);
            looks += 1;
            if looks == 1 {
                say("watching the screen");
            }
            if print == saved {
                moved = std::time::Instant::now();
            }
            // a new screen once it settled, or after two seconds when something on it never
            // stops moving (a video playing, a ticker)
            let settled = print == seen;
            if print != saved && (settled || moved.elapsed() >= Duration::from_secs(2)) {
                moved = std::time::Instant::now();
                n += 1;
                let name = format!("{prefix}-{n:02}");
                fs::write(dir.join(format!("{name}.xml")), &xml)?;
                if let Ok(png) = dev.screencap() {
                    let _ = fs::write(dir.join(format!("{name}.png")), png);
                }
                say(&format!("{name} saved"));
                saved = print.clone();
            }
            seen = print;
            std::thread::sleep(Duration::from_millis(600));
        }
        Ok(n)
    }

    /// The default phone when only one is plugged in and usable.
    pub fn only_phone(&self) -> Result<Serial, Error> {
        let phones = self.adb.phones()?;
        match phones
            .iter()
            .filter(|p| p.state == "device")
            .collect::<Vec<_>>()
            .as_slice()
        {
            [one] => Ok(one.serial.clone()),
            [] => Err(Error::Invalid(
                "no phone plugged in (adb devices lists none)".into(),
            )),
            _ => Err(Error::Invalid(
                "several phones are plugged in: say which with --phone".into(),
            )),
        }
    }

    /// A person's hand on the phone from afar (the dashboard, Clipdeck): refused while a post
    /// runs on it, so a tap never lands in the middle of one.
    pub fn hand(&self, serial: &Serial, hand: &Hand) -> Result<(), Error> {
        let _lock = PhoneLock::take(&self.home, serial).ok_or_else(|| Error::PhoneBlocked {
            serial: serial.clone(),
            why: "busy posting".into(),
        })?;
        self.device(serial).shell(&hand.script()?).map(drop)
    }

    pub fn wake(&self, serial: &Serial) -> Result<(), Error> {
        self.device(serial)
            .shell("input keyevent KEYCODE_WAKEUP")
            .map(drop)
    }

    pub fn sleep(&self, serial: &Serial) -> Result<(), Error> {
        self.device(serial)
            .shell("input keyevent KEYCODE_SLEEP")
            .map(drop)
    }
}

/// What a person can do on a phone from afar, in screen pixels (those of `screencap`).
#[derive(Debug, Clone, PartialEq)]
pub enum Hand {
    Tap {
        x: u32,
        y: u32,
    },
    Swipe {
        x1: u32,
        y1: u32,
        x2: u32,
        y2: u32,
        ms: u32,
    },
    Back,
    Home,
    Enter,
    Erase,
    Text(String),
}

impl Hand {
    fn script(&self) -> Result<String, Error> {
        Ok(match self {
            Hand::Tap { x, y } => format!("input tap {x} {y}"),
            Hand::Swipe { x1, y1, x2, y2, ms } => {
                format!("input swipe {x1} {y1} {x2} {y2} {}", ms.clamp(&50, &3000))
            }
            Hand::Back => "input keyevent KEYCODE_BACK".into(),
            Hand::Home => "input keyevent KEYCODE_HOME".into(),
            Hand::Enter => "input keyevent KEYCODE_ENTER".into(),
            Hand::Erase => "input keyevent KEYCODE_DEL".into(),
            Hand::Text(t) => {
                // `input text` takes plain ASCII only and reads %s as a space
                if t.is_empty()
                    || t.len() > 200
                    || !t.chars().all(|c| c.is_ascii_graphic() || c == ' ')
                    || t.contains('%')
                {
                    return Err(Error::Invalid(
                        "only plain letters, digits and signs can be typed from afar (no accents, no %), 200 at most".into(),
                    ));
                }
                format!(
                    "input text '{}'",
                    t.replace('\'', "'\\''").replace(' ', "%s")
                )
            }
        })
    }
}

#[cfg(test)]
mod hand_tests {
    use super::*;

    #[test]
    fn typing_is_quoted_for_the_shell_and_spaces_survive() {
        assert_eq!(
            Hand::Text("a b@c.ch".into()).script().unwrap(),
            "input text 'a%sb@c.ch'"
        );
        assert_eq!(
            Hand::Text("it's".into()).script().unwrap(),
            "input text 'it'\\''s'"
        );
        assert!(Hand::Text("été".into()).script().is_err());
        assert!(Hand::Text("100%".into()).script().is_err());
        assert!(Hand::Text(String::new()).script().is_err());
        assert_eq!(
            Hand::Swipe {
                x1: 1,
                y1: 2,
                x2: 3,
                y2: 4,
                ms: 9
            }
            .script()
            .unwrap(),
            "input swipe 1 2 3 4 50"
        );
    }
}

/// Whether a post that went wrong can be made again without any chance of being out twice: Post
/// was never tapped, and the phone and the account are still there. (`publish_here` never errors
/// once Post is tapped: it reports it.)
fn again_is_safe(result: &Result<PostReport, Error>) -> bool {
    match result {
        Ok(r) => !r.posted && !r.tapped && !r.problems.is_empty(),
        Err(e) => !e.is_waiting() && !matches!(e, Error::Cancelled | Error::NotOnPhone { .. }),
    }
}

/// What a screen is made of, without what moves on its own: the elements' kinds, ids and
/// words, the status bar and clock left out, numbers blurred (a counter, a video's time).
fn screen_print(xml: &str) -> String {
    let attr = |node: &str, name: &str| {
        let key = format!(" {name}=\"");
        node.find(&key).map(|i| {
            let rest = &node[i + key.len()..];
            rest[..rest.find('"').unwrap_or(rest.len())].to_owned()
        })
    };
    // every element, whatever its tag (the phone names them by class: <android.widget.Button)
    xml.split('<')
        .skip(1)
        .filter(|n| !n.starts_with('/') && !n.starts_with('?') && !n.starts_with("hierarchy"))
        .filter(|n| attr(n, "package").is_none_or(|p| p != "com.android.systemui"))
        .map(|n| {
            let words = format!(
                "{}|{}|{}|{}",
                attr(n, "class").unwrap_or_default(),
                attr(n, "resource-id").unwrap_or_default(),
                attr(n, "text").unwrap_or_default(),
                attr(n, "content-desc").unwrap_or_default()
            );
            words
                .chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod screen_tests {
    use super::{Error, PostReport, again_is_safe, screen_print};

    #[test]
    fn a_post_is_made_again_only_when_post_was_never_tapped() {
        let stuck = PostReport {
            problems: vec!["the editor's Next button wasn't there".into()],
            ..PostReport::default()
        };
        assert!(again_is_safe(&Ok(stuck.clone())));
        assert!(!again_is_safe(&Ok(PostReport {
            tapped: true,
            ..stuck
        })));
        assert!(again_is_safe(&Err(Error::Ui("stale element".into()))));
        assert!(!again_is_safe(&Err(Error::Cancelled)));
    }

    #[test]
    fn a_screen_is_the_same_while_only_numbers_and_the_status_bar_move() {
        let a = r#"<node class="a.B" resource-id="x:id/views" text="1.2K" package="com.zhiliaoapp.musically"/><node package="com.android.systemui" text="12:01"/>"#;
        let b = r#"<node class="a.B" resource-id="x:id/views" text="1.3K" package="com.zhiliaoapp.musically"/><node package="com.android.systemui" text="12:02"/>"#;
        let c = r#"<node class="a.B" resource-id="x:id/insights" text="Overview" package="com.zhiliaoapp.musically"/>"#;
        assert_eq!(screen_print(a), screen_print(b));
        assert_ne!(screen_print(a), screen_print(c));
        // as the phone writes it: elements named by their class
        let d = r#"<?xml version="1.0"?><hierarchy rotation="0"><android.widget.FrameLayout class="android.widget.FrameLayout" package="com.zhiliaoapp.musically"><android.widget.TextView class="android.widget.TextView" text="Overview" package="com.zhiliaoapp.musically"/></android.widget.FrameLayout></hierarchy>"#;
        let e = d.replace("Overview", "Viewers");
        assert!(!screen_print(d).is_empty());
        assert_ne!(screen_print(d), screen_print(&e));
    }
}

/// One video read on the phone: its counts, and what its analysis said when it was read.
#[derive(Debug, Clone, Serialize)]
pub struct ReadPost {
    #[serde(flatten)]
    pub post: OwnPost,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insights: Option<serde_json::Value>,
}
