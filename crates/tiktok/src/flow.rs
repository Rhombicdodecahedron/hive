use std::thread;
use std::time::{Duration, Instant};

use hive_core::{
    Cancel, Device, Direction, ElementId, Error, Handle, Media, Post, PostReport, Rect, Result,
    Selector, Ui, Visibility, keycode,
};
use rand::Rng;

use crate::analysis::{PostInsights, Reader};
use crate::app::{App, OwnPosts};
use crate::screen::{self, Node};

/// The picker's box and its selection circles, each with its text.
type Circles = (Rect, Vec<(Rect, String)>);

const POLL: Duration = Duration::from_millis(300);
/// Times a list is read again when the app redraws it mid-read.
const REDRAWS: u32 = 5;

/// TikTok on one phone, driven step by step. Every step looks before it taps, and anything it
/// can't do becomes a problem in the report rather than a guess: with any problem, Post is never
/// tapped, and the phone is left on the post screen for a person to finish.
pub struct TikTok<'a, U: Ui, D: Device> {
    ui: &'a mut U,
    dev: &'a D,
    app: &'a App,
    say: &'a mut dyn FnMut(&str),
    cancel: Cancel,
}

fn sel(s: &str) -> Selector {
    Selector::ui(s)
}

fn first_line(e: &Error) -> String {
    e.to_string().lines().next().unwrap_or_default().to_owned()
}

/// Grid cells top to bottom, then left to right, as a person reads them.
fn in_order(mut cells: Vec<(ElementId, Rect)>) -> Vec<(ElementId, Rect)> {
    cells.sort_by_key(|(_, r)| (r.y, r.x));
    cells
}

/// Whether the cells reach the picker's bottom: there may be more below.
fn fills(grid: Rect, boxes: &[Rect]) -> bool {
    boxes
        .iter()
        .map(Rect::bottom)
        .max()
        .is_some_and(|b| b >= grid.bottom())
}

/// What "Edit profile" shows of the account.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ProfileSeen {
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub bio: Option<String>,
}

/// What to change on the account's profile: the photo is the newest picture in the gallery.
#[derive(Debug, Clone, Default)]
pub struct ProfileChange {
    /// The name shown above the "@handle" (TikTok lets it change once every 7 days).
    pub name: Option<String>,
    /// The handle itself, without its "@" (once every 30 days).
    pub username: Option<String>,
    pub bio: Option<String>,
    pub photo: bool,
    pub draft: bool,
}

/// What "Edit profile" showed before and after, and how it went.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ProfileReport {
    pub before: ProfileSeen,
    pub after: ProfileSeen,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
}

/// Which of the account's own videos, as its Videos tab lists them (newest first).
#[derive(Debug, Clone, PartialEq)]
pub enum Which {
    /// 1 is the newest.
    Nth(usize),
    /// The video whose caption starts with this (case and spaces aside).
    Caption(String),
}

fn squashed(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// How many videos a caption is looked for in before giving up.
const LOOK_AT: usize = 80;

impl Which {
    fn is(&self, p: &OwnPost, nth: usize) -> bool {
        match self {
            Which::Nth(n) => *n == nth,
            Which::Caption(want) => {
                let (want, shown) = (squashed(want), squashed(&p.caption));
                !want.is_empty()
                    && (shown.starts_with(&want)
                        || p.cut && !shown.is_empty() && want.starts_with(&shown))
            }
        }
    }

    fn past(&self, seen: usize) -> bool {
        match self {
            Which::Nth(n) => seen >= *n,
            Which::Caption(_) => seen >= LOOK_AT,
        }
    }

    fn describe(&self) -> String {
        match self {
            Which::Nth(n) => format!("number {n}, newest first"),
            Which::Caption(c) => format!("caption starting \"{c}\""),
        }
    }
}

/// What to do with one of the account's own videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostAction {
    Show(Visibility),
    Delete,
}

/// The video changed (its caption as shown), and how it went.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct PostChange {
    pub caption: String,
    pub done: bool,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
}

/// A stretch of "For You" scrolled like a person: how long, and how many videos to like.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scroll {
    pub minutes: f64,
    pub likes: u32,
}

/// How a stretch of scrolling went.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct ScrollReport {
    pub minutes: f64,
    pub watched: u32,
    pub liked: u32,
    /// LIVEs and ads glanced at and swiped past.
    pub skipped: u32,
    pub notes: Vec<String>,
    pub problems: Vec<String>,
}

/// The bio as "Edit profile" shows it may be cut short ("…") or have its lines joined.
fn same_bio(want: &str, shown: &str) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (want, shown) = (squash(want), squash(shown));
    let shown = shown.trim_end_matches(['…', '.']).trim_end();
    !shown.is_empty() && want.starts_with(shown) || want.is_empty() && shown.is_empty()
}

/// What one of the account's own videos shows under it and beside it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct OwnPost {
    /// Its "Video analysis", read box by box, when asked for.
    #[serde(skip)]
    pub insights: Option<PostInsights>,
    /// Pictures of that analysis when its words couldn't be read, for an LLM to.
    #[serde(skip)]
    pub captures: Vec<Vec<u8>>,
    /// The caption as shown; `cut` when TikTok cut it ("…more"): then it is its start only.
    pub caption: String,
    pub cut: bool,
    /// None when the bar under the video no longer says them (TikTok 2026-12: "See who viewed
    /// your posts") and the profile's grid didn't show this one.
    pub views: Option<u64>,
    pub likes: u64,
    pub comments: u64,
    pub shares: u64,
    pub saves: u64,
}

/// The count TikTok shows just right of the bar's `icon`.
fn count_right_of(nodes: &[Node], icon: &str) -> Option<u64> {
    let i = nodes.iter().rev().find(|n| n.desc == icon)?;
    let middle = i.rect.y + i.rect.height / 2;
    nodes
        .iter()
        .filter(|n| n.rect.x >= i.rect.right() && n.rect.y <= middle && middle <= n.rect.bottom())
        .min_by_key(|n| n.rect.x)
        .and_then(|n| screen::count(&n.text))
}

/// The first number in a content-desc after its words ("Like video. 23 likes" → 23).
fn count_in_desc(nodes: &[Node], prefix: &str) -> Option<u64> {
    let n = nodes.iter().find(|n| n.desc.starts_with(prefix))?;
    Some(
        n.desc[prefix.len()..]
            .split_whitespace()
            .next()
            .and_then(screen::count)
            .unwrap_or(0),
    )
}

/// One's own video in the player, read off the screen's XML.
fn read_player(nodes: &[Node], o: &OwnPosts) -> Option<OwnPost> {
    // the bar under one's own video: its icon is there even when no count follows it
    if !nodes.iter().any(|n| n.desc == o.views_icon) {
        return None;
    }
    let views = count_right_of(nodes, &o.views_icon);
    let raw = nodes
        .iter()
        .find(|n| n.id.ends_with(&o.caption_id))
        .map(|n| n.text.trim().to_owned())
        .unwrap_or_default();
    // "…⁠more": an ellipsis, often a word joiner, then the word
    let without = raw.strip_suffix(o.cut.as_str()).map(|r| {
        r.trim_end_matches(['\u{2060}', '\u{200b}', ' '])
            .trim_end_matches(['…', '.'])
            .trim_end()
            .to_owned()
    });
    let saves = nodes
        .iter()
        .find(|n| n.desc == o.favorites_desc)
        .and_then(|f| {
            nodes
                .iter()
                .filter(|n| {
                    n.rect.x >= f.rect.x
                        && n.rect.right() <= f.rect.right()
                        && n.rect.y >= f.rect.y
                        && n.rect.bottom() <= f.rect.bottom()
                })
                .find_map(|n| screen::count(&n.text))
        })
        .unwrap_or(0);
    Some(OwnPost {
        insights: None,
        captures: Vec::new(),
        cut: without.is_some(),
        caption: without.unwrap_or(raw),
        views,
        likes: count_in_desc(nodes, &o.likes_prefix).unwrap_or(0),
        comments: count_in_desc(nodes, &o.comments_prefix).unwrap_or(0),
        shares: count_right_of(nodes, &o.shares_icon).unwrap_or(0),
        saves,
    })
}

const PICK_FIX: &str = "pick the files yourself in TikTok's picker (the newest ones), in order";
const VISIBILITY_FIX: &str = "choose who can see the post yourself";

impl<'a, U: Ui, D: Device> TikTok<'a, U, D> {
    pub fn new(ui: &'a mut U, dev: &'a D, app: &'a App, say: &'a mut dyn FnMut(&str)) -> Self {
        Self {
            ui,
            dev,
            app,
            say,
            cancel: Cancel::new(),
        }
    }

    /// Stop at the next step once `cancel` is cancelled (never after Post is tapped).
    pub fn with_cancel(mut self, cancel: Cancel) -> Self {
        self.cancel = cancel;
        self
    }

    // --- looking and tapping ----------------------------------------------------------------

    fn pause_range(&self, min: u64, max: u64) {
        if max > 0 {
            let ms = rand::rng().random_range(min.min(max)..=max);
            thread::sleep(Duration::from_millis(ms));
        }
    }

    fn pause(&self) {
        self.pause_range(self.app.pauses.min, self.app.pauses.max);
    }

    /// The first element one of `selectors` (tried in order) finds, waiting up to `timeout`.
    /// Halfway through a wait, whatever covers the screen (a popup, another app) is cleared once.
    fn find(&mut self, selectors: &[Selector], timeout: f64) -> Result<Option<ElementId>> {
        let start = Instant::now();
        let deadline = start + App::secs(timeout);
        let mut cleared = false;
        loop {
            self.cancel.check()?;
            for s in selectors {
                if let Some(e) = self.ui.find_all(s, None)?.into_iter().next() {
                    return Ok(Some(e));
                }
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            if !cleared && now >= start + App::secs(timeout / 2.0) {
                cleared = true;
                if self.clear_obstacles()? {
                    continue;
                }
            }
            thread::sleep(POLL);
        }
    }

    /// Something in the way of the next step: one of TikTok's popups, closed with the button that
    /// changes nothing, the notification shade, or another app in front (a notification opened by
    /// a tap meant for TikTok), left for TikTok again. Whether anything was cleared.
    fn clear_obstacles(&mut self) -> Result<bool> {
        for s in self.app.obstacles.dismiss.clone() {
            if let Some(b) = self.ui.find_all(&sel(&s), None)?.into_iter().next() {
                let what = self.ui.text(&b).unwrap_or_default();
                (self.say)(&format!("closing a popup (\"{}\")", what.trim()));
                self.tap(&b)?;
                return Ok(true);
            }
        }
        for s in self.app.obstacles.keep.clone() {
            if let Some(b) = self.ui.find_all(&sel(&s), None)?.into_iter().next() {
                (self.say)("a post left half made was in the way: kept in TikTok's drafts");
                self.tap(&b)?;
                return Ok(true);
            }
        }
        // one round trip, filtered on the phone: a full dumpsys window is megabytes
        let focus = self
            .dev
            .shell("cmd statusbar collapse; dumpsys window | grep -m1 mCurrentFocus")
            .unwrap_or_default();
        // "mCurrentFocus=Window{… com.whatsapp/com.whatsapp.Main}": an app's window has a "/"
        if focus.contains('/') && !focus.contains(&self.app.package) {
            (self.say)("another app came over TikTok: back to TikTok");
            self.launch()?;
            return Ok(true);
        }
        Ok(false)
    }

    fn find1(&mut self, selector: &str, timeout: f64) -> Result<Option<ElementId>> {
        self.find(&[sel(selector)], timeout)
    }

    fn tap(&mut self, el: &ElementId) -> Result<()> {
        self.pause();
        self.cancel.check()?;
        self.ui.click(el)
    }

    fn tap_at(&mut self, x: i32, y: i32, picking: bool) -> Result<()> {
        if picking {
            self.pause_range(self.app.pauses.pick_min, self.app.pauses.pick_max);
        } else {
            self.pause();
        }
        self.cancel.check()?;
        self.ui.tap(x, y)
    }

    fn back(&mut self) -> Result<()> {
        self.pause();
        self.ui.key(keycode::BACK)
    }

    fn double_tap_at(&mut self, x: i32, y: i32) -> Result<()> {
        self.pause();
        self.cancel.check()?;
        self.ui.double_tap(x, y)
    }

    /// A wait that a cancel ends early.
    fn wait(&self, how_long: Duration) -> Result<()> {
        let end = Instant::now() + how_long;
        loop {
            self.cancel.check()?;
            let now = Instant::now();
            if now >= end {
                return Ok(());
            }
            thread::sleep((end - now).min(Duration::from_millis(250)));
        }
    }

    /// Whether `selector` stops finding anything within `timeout`.
    fn gone(&mut self, selector: &str, timeout: f64) -> Result<bool> {
        let deadline = Instant::now() + App::secs(timeout);
        while !self.ui.find_all(&sel(selector), None)?.is_empty() {
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(POLL);
        }
        Ok(true)
    }

    /// Once Post is tapped: the post screen goes away. TikTok may first ask to confirm posting to
    /// everyone, which Post asked for: confirmed (twice at most, a dialog that comes back isn't
    /// that question).
    fn posted_after(&mut self, post: &str, timeout: f64) -> Result<bool> {
        let deadline = Instant::now() + App::secs(timeout);
        let (asks, confirm) = (
            self.app.post_screen.confirm_asks.clone(),
            self.app.post_screen.confirm.clone(),
        );
        let mut confirmed = 0;
        loop {
            self.cancel.check()?;
            if self.ui.find_all(&sel(post), None)?.is_empty()
                && (asks.is_empty() || self.ui.find_all(&sel(&asks), None)?.is_empty())
            {
                return Ok(true);
            }
            if confirmed < 2 && !asks.is_empty() && !confirm.is_empty() {
                let question = self.ui.find_all(&sel(&asks), None)?.into_iter().next();
                let button = self.ui.find_all(&sel(&confirm), None)?.into_iter().next();
                if let (Some(q), Some(b)) = (question, button) {
                    let what = self.ui.text(&q).unwrap_or_default();
                    (self.say)(&format!(
                        "TikTok asked to confirm posting to everyone (\"{}\"): confirmed",
                        what.trim()
                    ));
                    self.tap(&b)?;
                    confirmed += 1;
                    continue;
                }
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(POLL);
        }
    }

    // --- the app and its account ------------------------------------------------------------

    /// Open TikTok (or bring it to the front).
    pub fn launch(&mut self) -> Result<()> {
        let out = self.dev.shell(&format!(
            "monkey -p {} -c android.intent.category.LAUNCHER 1",
            self.app.package
        ))?;
        if out.contains("No activities found") {
            return Err(Error::App(format!(
                "TikTok ({}) isn't installed on the phone",
                self.app.package
            )));
        }
        Ok(())
    }

    fn restart(&mut self) -> Result<()> {
        self.dev
            .shell(&format!("am force-stop {}", self.app.package))?;
        self.launch()
    }

    /// The Profile tab scrolled to the top, and its "@handle" label. With `restart`, TikTok stuck
    /// on a screen without its tabs (the camera, a half-made post) or on a profile without its
    /// handle is restarted once.
    fn profile_top(&mut self, restart: bool) -> Result<Option<(ElementId, String)>> {
        let t = self.app.timeouts.clone();
        let mut tab = self.find1(&self.app.profile.tab.clone(), t.switch)?;
        // stuck elsewhere: restarted; still covered (a pop-up at launch): back, then once more
        for back in [false, true, false] {
            if tab.is_some() || !restart {
                break;
            }
            if back {
                self.ui.key(keycode::BACK)?;
                self.launch()?;
            } else {
                self.restart()?;
            }
            tab = self.find1(&self.app.profile.tab.clone(), t.launch)?;
        }
        let Some(tab) = tab else {
            return Err(Error::App(
                "couldn't find TikTok's Profile tab: is the app on its home screen, and in English?".into(),
            ));
        };
        self.tap(&tab)?;
        for _ in 0..3 {
            if let Some((label, text)) = self.account_label(t.field)? {
                if self.app.is_placeholder(&text) {
                    return self.real_handle(label, text, restart);
                }
                return Ok(Some((label, text)));
            }
            if self.clear_banner()? {
                continue;
            }
            let (w, h) = self.ui.screen_size()?;
            self.ui.swipe(
                Rect {
                    x: w / 10,
                    y: h / 4,
                    width: w * 8 / 10,
                    height: h / 2,
                },
                Direction::Down,
            )?;
        }
        // the profile drawn without the account's name and handle: it stays so until TikTok
        // starts afresh, however long one waits
        if restart {
            (self.say)("the profile shows no account: restarting TikTok");
            self.restart()?;
            return self.profile_top(false);
        }
        Ok(None)
    }

    /// TikTok's banner about a half-made post, over the profile's name and handle: Android doesn't
    /// tell what a window covers, so the profile reads as if it had no account. Kept in the
    /// drafts, as [`Self::clear_obstacles`] does. Whether it was there.
    fn clear_banner(&mut self) -> Result<bool> {
        let keep = self.app.obstacles.keep_banner.clone();
        if keep.is_empty() {
            return Ok(false);
        }
        self.ui.all_windows(true)?;
        let done = match self.ui.find_all(&Selector::XPath(keep), None) {
            Ok(found) => match found.into_iter().next() {
                Some(b) => {
                    (self.say)("a post left half made hid the account: kept in TikTok's drafts");
                    self.tap(&b).map(|()| true)
                }
                None => Ok(false),
            },
            Err(e) => Err(e),
        };
        self.ui.all_windows(false)?;
        done
    }

    /// The profile's "@handle" label and what it says, read again when the profile redraws it
    /// between the find and the read (it does while it loads).
    fn account_label(&mut self, timeout: f64) -> Result<Option<(ElementId, String)>> {
        let mut last = None;
        for _ in 0..REDRAWS {
            let Some(label) = self.find1(&self.app.profile.account_label.clone(), timeout)? else {
                return Ok(None);
            };
            match self.ui.text(&label) {
                Ok(text) => return Ok(Some((label, label_handle(&text)))),
                Err(e) if e.is_waiting() => return Err(e),
                Err(e) => last = Some(e),
            }
            thread::sleep(POLL);
        }
        Err(last.unwrap_or_else(|| Error::App("the profile didn't settle".into())))
    }

    /// TikTok labels the profile "@user" and digits now and then (often right after a switch)
    /// until it reloads it. Pull the profile down to reload it a few times; failing that, the
    /// handle beside "Username" in "Edit profile"; failing that, TikTok restarted once. What
    /// comes back may still be the made-up one: callers never take it for an account.
    fn real_handle(
        &mut self,
        mut label: ElementId,
        mut text: String,
        restart: bool,
    ) -> Result<Option<(ElementId, String)>> {
        let t = self.app.timeouts.clone();
        (self.say)(&format!(
            "TikTok shows {text} instead of the account's handle: reloading the profile"
        ));
        for _ in 0..3 {
            let (w, h) = self.ui.screen_size()?;
            self.ui.swipe(
                Rect {
                    x: w / 10,
                    y: h / 4,
                    width: w * 8 / 10,
                    height: h / 2,
                },
                Direction::Down,
            )?;
            thread::sleep(Duration::from_millis(1500));
            if let Some(read) = self.account_label(t.field)? {
                (label, text) = read;
                if !self.app.is_placeholder(&text) {
                    return Ok(Some((label, text)));
                }
            }
        }
        if let Some(handle) = self.handle_in_edit_profile()? {
            return Ok(Some((label, handle)));
        }
        if restart {
            self.restart()?;
            return self.profile_top(false);
        }
        Ok(Some((label, text)))
    }

    /// "Edit profile" opened on `handle`'s profile.
    pub fn open_edit_profile(&mut self, handle: &Handle) -> Result<()> {
        self.open_on(handle)?;
        if !self.tap_edit_profile()? {
            return Err(Error::App(
                "couldn't find how to open \"Edit profile\" on the profile (the pencil, top left)"
                    .into(),
            ));
        }
        if self
            .find1(
                &self.app.profile.username_row.clone(),
                self.app.timeouts.launch,
            )?
            .is_none()
        {
            return Err(Error::App("\"Edit profile\" didn't open".into()));
        }
        Ok(())
    }

    /// From the profile: the "Edit profile" button, or the pencil above the account's name.
    fn tap_edit_profile(&mut self) -> Result<bool> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        if let Some(edit) = self.find1(&p.edit_profile, 0.0)? {
            self.tap(&edit)?;
            return Ok(true);
        }
        let Some(label) = self.find1(&p.account_label, t.field)? else {
            return Ok(false);
        };
        let top = self.ui.rect(&label)?.y;
        let (w, _) = self.ui.screen_size()?;
        let mut best: Option<(ElementId, i32)> = None;
        for e in self.ui.find_all(&sel(&p.edit_pencil), None)? {
            let r = self.ui.rect(&e)?;
            // above the name and the "@handle", in the left quarter: not a picture of the grid
            if r.bottom() < top - 60
                && r.right() < w / 4
                && best.as_ref().is_none_or(|(_, x)| r.x < *x)
            {
                best = Some((e, r.x));
            }
        }
        match best {
            Some((pencil, _)) => {
                self.tap(&pencil)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// What "Edit profile" shows beside a row's word (`Name`, `Bio`): the value right of it.
    fn row_text(&mut self, row: &str) -> Result<Option<String>> {
        let Some(row) = self.find1(row, 0.0)? else {
            return Ok(None);
        };
        let r = self.ui.rect(&row)?;
        let middle = r.y + r.height / 2;
        for v in self.ui.find_all(&sel(&self.app.profile.row_value), None)? {
            let vr = self.ui.rect(&v)?;
            // the value's box starts where the word's ends
            if vr.x >= r.right() - 4 && vr.y <= middle && middle <= vr.bottom() {
                return Ok(Some(self.ui.text(&v)?.trim().to_owned()));
            }
        }
        Ok(None)
    }

    /// The name and bio "Edit profile" shows, once they stay the same: it opens on what the app
    /// kept, which may be an old bio, and corrects it a moment later.
    pub fn read_edit_profile(&mut self) -> Result<ProfileSeen> {
        let mut seen = self.read_edit_profile_once()?;
        for _ in 0..3 {
            thread::sleep(App::secs(self.app.timeouts.profile));
            let again = self.read_edit_profile_once()?;
            if again == seen {
                break;
            }
            seen = again;
        }
        Ok(seen)
    }

    fn read_edit_profile_once(&mut self) -> Result<ProfileSeen> {
        let p = self.app.profile.clone();
        let bio = self.row_text(&p.bio_row)?.map(|b| {
            if b.starts_with(&p.bio_empty) {
                String::new()
            } else {
                b
            }
        });
        Ok(ProfileSeen {
            name: self.row_text(&p.name_row)?,
            username: self.row_text(&p.username_row)?,
            bio,
        })
    }

    /// Change the bio and the photo (the newest picture in the gallery) from "Edit profile",
    /// already open. A draft does every step but the Save taps.
    pub fn change_profile(&mut self, change: &ProfileChange) -> Result<ProfileReport> {
        let p = self.app.profile.clone();
        let mut report = ProfileReport {
            before: self.read_edit_profile()?,
            ..Default::default()
        };
        if let Some(name) = &change.name {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > p.name_max {
                return Err(Error::Invalid(format!(
                    "a name holds 1 to {} characters, this one has {}",
                    p.name_max,
                    name.chars().count()
                )));
            }
            if report.before.name.as_deref() == Some(name) {
                report.notes.push("the name was already that".into());
            } else {
                self.change_field(&p.name_row, "name", name, change.draft, &mut report)?;
            }
        }
        if let Some(username) = &change.username {
            let username = username.trim().trim_start_matches('@');
            // letters, digits, "_" and "." only: what a handle may hold
            Handle::new(username)?;
            if username.chars().count() > p.username_max {
                return Err(Error::Invalid(format!(
                    "a username holds at most {} characters, this one has {}",
                    p.username_max,
                    username.chars().count()
                )));
            }
            if report.before.username.as_deref() == Some(username) {
                report.notes.push("the username was already that".into());
            } else {
                self.change_field(
                    &p.username_row,
                    "username",
                    username,
                    change.draft,
                    &mut report,
                )?;
            }
        }
        if let Some(bio) = &change.bio {
            let bio = bio.trim();
            if bio.chars().count() > p.bio_max {
                return Err(Error::Invalid(format!(
                    "a bio holds at most {} characters, this one has {}",
                    p.bio_max,
                    bio.chars().count()
                )));
            }
            if report.before.bio.as_deref() == Some(bio) {
                report.notes.push("the bio was already that".into());
            } else {
                self.change_bio(bio, change.draft, &mut report)?;
            }
        }
        if change.photo {
            self.change_photo(change.draft, &mut report)?;
        }
        report.after = self.read_edit_profile()?;
        if !change.draft {
            for (what, want, shown) in [
                ("name", &change.name, &report.after.name),
                ("username", &change.username, &report.after.username),
            ] {
                let want = want.as_deref().map(|w| w.trim().trim_start_matches('@'));
                if let Some(want) = want
                    && shown.as_deref() != Some(want)
                    && !report.problems.iter().any(|p| {
                        p.contains(&format!("the {what} ")) || p.contains(&format!("the {what}'s"))
                    })
                {
                    report.problems.push(format!(
                        "the {what} shows \"{}\" after Save: check the profile",
                        shown.clone().unwrap_or_default()
                    ));
                }
            }
            if let Some(u) = &change.username
                && report.after.username.as_deref() == Some(u.trim().trim_start_matches('@'))
            {
                report.notes.push(format!(
                    "the account is @{} now: hive and the apps using it know it by that handle from here on",
                    u.trim().trim_start_matches('@')
                ));
            }
        }
        if let (Some(want), false) = (&change.bio, change.draft) {
            let shown = report.after.bio.clone().unwrap_or_default();
            if !same_bio(want.trim(), &shown) {
                report.problems.push(format!(
                    "the bio shows \"{shown}\" after Save: check the profile"
                ));
            }
        }
        Ok(report)
    }

    /// Name or Username: its row opens a screen with one box; Save asks to confirm. A draft
    /// types it, then Cancel. A username TikTok won't take yet (once every 30 days), or at all
    /// (taken), is a problem in the report, and the screen is left as it was.
    fn change_field(
        &mut self,
        row: &str,
        what: &str,
        value: &str,
        draft: bool,
        report: &mut ProfileReport,
    ) -> Result<()> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        let Some(r) = self.find1(row, t.field)? else {
            return Err(Error::App(format!("no {what} row in \"Edit profile\"")));
        };
        (self.say)(&format!("changing the {what}"));
        self.tap(&r)?;
        let Some(field) = self.find1(&p.field_box, t.launch)? else {
            return Err(Error::App(format!("the {what}'s box didn't open")));
        };
        if let Some(lock) = self.find1(&p.username_locked, 0.0)? {
            let says = self.ui.text(&lock)?.trim().to_owned();
            report.problems.push(format!(
                "the {what} can't change yet: TikTok says \"{says}\""
            ));
            return self.leave_field(what);
        }
        self.tap(&field)?;
        self.ui.set_text(&field, value)?;
        if draft {
            self.leave_field(what)?;
            report
                .notes
                .push(format!("draft: the {what} was typed, then Cancel"));
            return Ok(());
        }
        let Some(save) = self.find1(&p.field_save, t.field)? else {
            report.problems.push(format!(
                "no Save on the {what}'s screen: nothing was changed"
            ));
            return self.leave_field(what);
        };
        self.tap(&save)?;
        if let Some(confirm) = self.find1(&p.field_confirm, t.field)? {
            self.tap(&confirm)?;
        }
        if self.find1(&p.username_row, t.launch)?.is_none() {
            // Save did nothing: TikTok refused the value (a username already taken)
            report.problems.push(format!(
                "TikTok didn't take the {what} \"{value}\" (already taken?): nothing was changed"
            ));
            return self.leave_field(what);
        }
        report.notes.push(format!("{what} saved"));
        Ok(())
    }

    /// Out of a Name or Username screen without saving, back on "Edit profile".
    fn leave_field(&mut self, what: &str) -> Result<()> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        if let Some(cancel) = self.find1(&p.field_cancel, t.field)? {
            self.tap(&cancel)?;
        } else {
            self.back()?;
        }
        // Cancel once something was typed may ask whether to keep it: no
        if let Some(discard) = self.find1(&p.bio_discard, 1.0)? {
            self.tap(&discard)?;
        }
        if self.find1(&p.username_row, t.launch)?.is_none() {
            return Err(Error::App(format!(
                "the {what}'s screen didn't close: look at the phone"
            )));
        }
        Ok(())
    }

    fn change_bio(&mut self, bio: &str, draft: bool, report: &mut ProfileReport) -> Result<()> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        let Some(row) = self.find1(&p.bio_row, t.field)? else {
            return Err(Error::App("no Bio row in \"Edit profile\"".into()));
        };
        (self.say)("writing the bio");
        self.tap(&row)?;
        let Some(field) = self.find1(&p.bio_field, t.launch)? else {
            return Err(Error::App("the bio's box didn't open".into()));
        };
        self.tap(&field)?;
        self.ui.set_text(&field, bio)?;
        let button = if draft { &p.bio_cancel } else { &p.bio_save };
        let Some(b) = self.find1(button, t.field)? else {
            self.back()?;
            return Err(Error::App("no Save on the bio's screen".into()));
        };
        self.tap(&b)?;
        // Cancel after typing asks "Save bio?" first
        if draft && let Some(discard) = self.find1(&p.bio_discard, t.field)? {
            self.tap(&discard)?;
        }
        if self.find1(&p.username_row, t.launch)?.is_none() {
            return Err(Error::App(
                "the bio's screen didn't close: look at the phone".into(),
            ));
        }
        report.notes.push(if draft {
            "draft: the bio was typed, then Cancel".into()
        } else {
            "bio saved".into()
        });
        Ok(())
    }

    fn change_photo(&mut self, draft: bool, report: &mut ProfileReport) -> Result<()> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        let Some(change) = self.find1(&p.change_photo, t.field)? else {
            return Err(Error::App("no \"Change photo\" in \"Edit profile\"".into()));
        };
        (self.say)("changing the photo");
        self.tap(&change)?;
        let Some(upload) = self.find1(&p.upload_photo, t.field)? else {
            self.back()?;
            return Err(Error::App(
                "no \"Upload photo\" under \"Change photo\"".into(),
            ));
        };
        self.tap(&upload)?;
        let (grid, boxes) = self.cell_boxes(1)?;
        if let Some(problem) = self.select_cells(1, grid, &boxes)? {
            report.problems.push(problem);
            return Ok(());
        }
        let Some(next) = self.find1(&self.app.picker.next.clone(), t.field)? else {
            report
                .problems
                .push("the picker's Next wasn't there: pick the photo yourself".into());
            return Ok(());
        };
        self.tap(&next)?;
        if self.find1(&p.crop_screen, t.editor)?.is_none() {
            return Err(Error::App("the photo's Crop screen didn't open".into()));
        }
        // the photo goes to the profile only, never to the Story as well
        if let Some(ticked) = self.find1(&p.crop_story_ticked, 0.0)? {
            self.tap(&ticked)?;
            if self.find1(&p.crop_story_ticked, 0.0)?.is_some() {
                report.problems.push(
                    "\"Post this photo to Story\" stayed ticked: nothing was saved, finish it yourself"
                        .into(),
                );
                return Ok(());
            }
        }
        let button = if draft { &p.crop_cancel } else { &p.crop_save };
        let Some(b) = self.find1(button, t.field)? else {
            report
                .problems
                .push("no Save under the photo's Crop: finish it yourself".into());
            return Ok(());
        };
        self.tap(&b)?;
        if !draft && !self.gone(&p.crop_screen, t.posted)? {
            report
                .problems
                .push("the photo's Crop screen stayed after Save: check the phone".into());
            return Ok(());
        }
        if self.find1(&p.username_row, t.launch)?.is_none() {
            // the picker stays open under a cancelled Crop
            self.back()?;
        }
        report.notes.push(if draft {
            "draft: the photo was picked and cropped, then Cancel".into()
        } else {
            "photo saved".into()
        });
        Ok(())
    }

    /// The handle beside "Username" in "Edit profile", then back to the profile.
    fn handle_in_edit_profile(&mut self) -> Result<Option<String>> {
        let (t, p) = (self.app.timeouts.clone(), self.app.profile.clone());
        if !self.tap_edit_profile()? {
            return Ok(None);
        }
        let mut found = None;
        if let Some(row) = self.find1(&p.username_row, t.launch)? {
            let r = self.ui.rect(&row)?;
            let middle = r.y + r.height / 2;
            for v in self.ui.find_all(&sel(&p.row_value), None)? {
                let vr = self.ui.rect(&v)?;
                if vr.x >= r.right() - 4 && vr.y <= middle && middle <= vr.bottom() {
                    let text = label_handle(&format!(
                        "@{}",
                        self.ui.text(&v)?.trim().trim_start_matches('@')
                    ));
                    if text.len() > 1 && !self.app.is_placeholder(&text) {
                        found = Some(text);
                        break;
                    }
                }
            }
        }
        self.back()?;
        self.find1(&p.account_label, t.field)?;
        Ok(found)
    }

    /// Why the account can't be told: the made-up handle stayed. Waiting fixes it (TikTok loads
    /// the real one sooner or later), so the post is tried again later.
    fn placeholder_stays(&self, shown: &str) -> Error {
        Error::PhoneBlocked {
            serial: self.dev.serial().clone(),
            why: format!(
                "TikTok shows {shown} instead of the account's handle, so hive can't tell which account \
                 it is on: open the Profile tab on the phone until the real handle shows"
            ),
        }
    }

    /// The account TikTok is on.
    pub fn current_account(&mut self) -> Result<Handle> {
        self.launch()?;
        match self.profile_top(true)? {
            Some((_, text)) if self.app.is_placeholder(&text) => Err(self.placeholder_stays(&text)),
            Some((_, text)) => Handle::new(&text),
            None => Err(Error::App(
                "couldn't read which account TikTok is on".into(),
            )),
        }
    }

    /// The account's name: the button with text just above the "@handle", over its middle ("Edit"
    /// sits beside the name, just as high).
    fn name_above(&mut self, label: &ElementId) -> Result<Option<ElementId>> {
        let l = self.ui.rect(label)?;
        let middle = l.x + l.width / 2;
        let mut best: Option<(ElementId, i32)> = None;
        for b in self
            .ui
            .find_all(&sel(&self.app.profile.named_button), None)?
        {
            let r = self.ui.rect(&b)?;
            let over = r.x <= middle && middle <= r.right();
            if over
                && (l.y - 80..=l.y + 10).contains(&r.bottom())
                && !self.ui.text(&b)?.trim().is_empty()
                && best.as_ref().is_none_or(|(_, bottom)| r.bottom() > *bottom)
            {
                best = Some((b, r.bottom()));
            }
        }
        Ok(best.map(|(b, _)| b))
    }

    /// Make sure TikTok is on `handle`, switching among the app's accounts. Never leaves a post
    /// on another account: fails with `NotOnPhone` when the app doesn't hold it.
    pub fn switch_to(&mut self, handle: &Handle) -> Result<()> {
        let t = self.app.timeouts.clone();
        let Some((label, text)) = self.profile_top(true)? else {
            return Err(Error::App(
                "couldn't read which account TikTok is on".into(),
            ));
        };
        if Handle::new(&text).ok().as_ref() == Some(handle) {
            return Ok(());
        }
        if self.app.is_placeholder(&text) {
            // which account it really is gets checked after the switch, as for any other
            (self.say)(&format!(
                "TikTok doesn't show which account it is on: switching to @{handle}"
            ));
        } else {
            (self.say)(&format!("TikTok is on {text}: switching to @{handle}"));
        }
        // a second look before saying the account isn't there: another app or a pop-up over
        // TikTok, or a sheet still sliding in, hides an account that is
        let mut choice = None;
        for look in 0..2 {
            let label = if look == 0 {
                label.clone()
            } else {
                match self.profile_top(false)? {
                    Some((l, _)) => l,
                    None => break,
                }
            };
            let switcher = self.name_above(&label)?;
            if let Some(s) = &switcher {
                self.tap(s)?;
                if self
                    .find1(&self.app.profile.switch_sheet.clone(), t.field)?
                    .is_some()
                {
                    choice = self.find(&[self.app.account_choice(handle)], t.field)?;
                }
            }
            if choice.is_some() {
                break;
            }
            if switcher.is_some() {
                self.back()?;
            }
        }
        let Some(choice) = choice else {
            return Err(Error::NotOnPhone {
                handle: handle.clone(),
                serial: self.dev.serial().clone(),
                current: text,
            });
        };
        self.tap(&choice)?;
        let deadline = Instant::now() + App::secs(t.switch);
        let mut last = String::new();
        // the made-up "@user…" handle shows most often right after a switch: the first look may
        // restart TikTok once to get the real one back, as when reading the account
        let mut may_restart = true;
        loop {
            let seen = self.profile_top(may_restart)?;
            may_restart = false;
            if let Some((_, now)) = seen {
                if Handle::new(&now).ok().as_ref() == Some(handle) {
                    return Ok(());
                }
                last = now;
            }
            if Instant::now() >= deadline {
                if self.app.is_placeholder(&last) {
                    return Err(self.placeholder_stays(&last));
                }
                return Err(Error::App(format!(
                    "TikTok didn't switch to @{handle}: switch to it in the app yourself"
                )));
            }
            thread::sleep(POLL);
        }
    }

    // --- signing in another account -----------------------------------------------------------

    /// Profile, the account's name, "Add account", then the email and Continue: up to the
    /// screen asking for the code TikTok mails to that address. The phone is left there for
    /// `finish_sign_in`; anything else (a puzzle, a password asked) is left for a person.
    pub fn start_sign_in(&mut self, email: &str) -> Result<()> {
        let t = self.app.timeouts.clone();
        let s = self.app.sign_in.clone();
        let email = email.trim();
        if !email.contains('@') || email.contains(char::is_whitespace) {
            return Err(Error::Invalid(format!(
                "\"{email}\" isn't an email address"
            )));
        }
        self.launch()?;
        let Some((label, _)) = self.profile_top(true)? else {
            return Err(Error::App("couldn't open TikTok's profile".into()));
        };
        let Some(name) = self.name_above(&label)? else {
            return Err(Error::App(
                "couldn't find the account's name on the profile (it opens Switch account)".into(),
            ));
        };
        self.tap(&name)?;
        if self
            .find1(&self.app.profile.switch_sheet.clone(), t.field)?
            .is_none()
        {
            return Err(Error::App("Switch account didn't open".into()));
        }
        let Some(add) = self.find1(&s.add_account, t.field)? else {
            self.back()?;
            return Err(Error::App("no \"Add account\" in Switch account".into()));
        };
        (self.say)("adding an account");
        self.tap(&add)?;
        let way = self.find(&[sel(&s.phone_email), sel(&s.another_account)], t.launch)?;
        if way.is_some() && self.find1(&s.phone_email, 0.0)?.is_none() {
            // "Welcome back" to an account signed in before
            if let Some(another) = self.find1(&s.another_account, 0.0)? {
                self.tap(&another)?;
            }
        }
        let Some(phone_email) = self.find1(&s.phone_email, t.launch)? else {
            return Err(Error::App(
                "TikTok didn't offer to log in with an email: look at the phone".into(),
            ));
        };
        self.tap(&phone_email)?;
        let Some(tab) = self.find1(&s.email_tab, t.launch)? else {
            return Err(Error::App("no Email tab on TikTok's log-in screen".into()));
        };
        self.tap(&tab)?;
        let Some(field) = self.find1(&s.email_field, t.field)? else {
            return Err(Error::App(
                "no box for the email on TikTok's log-in screen".into(),
            ));
        };
        self.tap(&field)?;
        self.ui.set_text(&field, email)?;
        let Some(next) = self.find1(&s.next, t.field)? else {
            return Err(Error::App("no Continue button after the email".into()));
        };
        self.tap(&next)?;
        (self.say)("email sent: waiting for TikTok to ask for the code");
        if self.find1(&s.code_screen, t.code)?.is_none() {
            return Err(Error::App(
                "TikTok didn't ask for a code: check the address, or look at the phone (a puzzle to solve, a password asked)".into(),
            ));
        }
        Ok(())
    }

    /// The code from the email into "Verify email"; then the account TikTok is now on.
    pub fn finish_sign_in(&mut self, code: &str) -> Result<Handle> {
        let t = self.app.timeouts.clone();
        let s = self.app.sign_in.clone();
        let code = code.trim();
        if !(4..=8).contains(&code.len()) || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::Invalid(
                "the code is the 4 to 8 letters or digits in TikTok's email".into(),
            ));
        }
        if self.find1(&s.code_screen, t.field)?.is_none() {
            return Err(Error::App(
                "the phone isn't asking for a code anymore: start again".into(),
            ));
        }
        let Some(field) = self.find1(&s.code_field, t.field)? else {
            return Err(Error::App("no box for the code".into()));
        };
        self.tap(&field)?;
        self.ui.set_text(&field, code)?;
        if !self.gone(&s.code_screen, t.code)? {
            return Err(Error::Invalid(
                "TikTok didn't take the code: check it, or ask for a new one".into(),
            ));
        }
        (self.say)("signed in: reading which account it is");
        self.hide_keyboard()?;
        for _ in 0..3 {
            self.close_welcome_sheets()?;
            if let Some((_, text)) = self.profile_top(false)? {
                if self.app.is_placeholder(&text) {
                    return Err(self.placeholder_stays(&text));
                }
                return Handle::new(&text);
            }
        }
        Err(Error::App(
            "signed in, but couldn't read which account it is: look at the phone".into(),
        ))
    }

    fn close_welcome_sheets(&mut self) -> Result<()> {
        for s in self.app.sign_in.welcome_sheets.clone() {
            if !self.ui.find_all(&sel(&s), None)?.is_empty() {
                (self.say)("closing a welcome sheet");
                self.back()?;
            }
        }
        Ok(())
    }

    // --- one's own videos ------------------------------------------------------------------

    /// The account's latest videos (at most `max`, newest first) with what TikTok shows of
    /// them: its own grid's first video opened, then a swipe up for each next one.
    /// `insights`: for that many of the latest, pictures of their "Video analysis" too.
    pub fn read_own_posts(
        &mut self,
        handle: &Handle,
        max: usize,
        insights: usize,
    ) -> Result<Vec<OwnPost>> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        self.launch()?;
        self.switch_to(handle)?;
        self.find1(&o.tile_views, t.launch)?;
        let mut tiles = Vec::new();
        for e in self.ui.find_all(&sel(&o.tile_views), None)? {
            let r = self.ui.rect(&e)?;
            tiles.push((e, r));
        }
        let tiles = in_order(tiles);
        // the grid says each video's views: the player's bar may not any more
        let mut grid = Vec::with_capacity(tiles.len());
        for (e, _) in &tiles {
            grid.push(screen::count(&self.ui.text(e)?));
        }
        let Some((first, _)) = tiles.into_iter().next() else {
            (self.say)(&format!("@{handle} has no posted video"));
            return Ok(vec![]);
        };
        self.tap(&first)?;
        if self.find1(&o.own_marker, t.video)?.is_none() {
            return Err(Error::App(
                "the video didn't open from the profile: look at the phone".into(),
            ));
        }
        let (w, h) = self.ui.screen_size()?;
        let mut posts: Vec<OwnPost> = Vec::new();
        let mut last: Option<OwnPost> = None;
        loop {
            // after a swipe, wait for the next video: the same one means the last was reached
            let deadline = Instant::now() + App::secs(t.video);
            let next = loop {
                self.cancel.check()?;
                let nodes = screen::nodes(&self.ui.source()?);
                let p = read_player(&nodes, &o);
                if p.is_some() && p != last {
                    break p;
                }
                if Instant::now() >= deadline {
                    break None;
                }
                thread::sleep(POLL);
            };
            let Some(mut p) = next else { break };
            last = Some(p.clone());
            p.views = p.views.or(grid.get(posts.len()).copied().flatten());
            (self.say)(&format!(
                "{} views: {}",
                p.views.map_or("?".into(), |v| v.to_string()),
                p.caption.chars().take(40).collect::<String>()
            ));
            if posts.len() < insights {
                (p.insights, p.captures) = self.analysis()?;
            }
            posts.push(p);
            if posts.len() >= max {
                break;
            }
            self.pause();
            self.ui.swipe(
                Rect {
                    x: w / 10,
                    y: h / 4,
                    width: w * 8 / 10,
                    height: h / 2,
                },
                Direction::Up,
            )?;
        }
        self.back()?;
        Ok(posts)
    }

    /// Change who can see one of the account's own videos, or delete it. The video is found by
    /// its place (newest first) or its caption's start, opened from the profile, and changed
    /// from its Share sheet. A draft goes as far as the last tap and leaves it untapped.
    pub fn change_post(
        &mut self,
        handle: &Handle,
        which: &Which,
        action: PostAction,
        draft: bool,
    ) -> Result<PostChange> {
        self.launch()?;
        self.switch_to(handle)?;
        if let (PostAction::Show(Visibility::OnlyYou), Which::Nth(n)) = (action, which) {
            let mut report = PostChange::default();
            if self.make_private_from_grid(*n, draft, &mut report)? {
                return Ok(report);
            }
        }
        let post = self.open_own_post(handle, which)?;
        let mut report = PostChange {
            caption: post.caption.clone(),
            ..Default::default()
        };
        match action {
            PostAction::Show(v) => self.set_post_visibility(v, draft, &mut report)?,
            PostAction::Delete => self.delete_post(draft, &mut report)?,
        }
        // out of the player, back on the profile
        let p = self.app.profile.clone();
        for _ in 0..3 {
            if self.find1(&p.account_label, 1.0)?.is_some() {
                break;
            }
            self.back()?;
        }
        Ok(report)
    }

    /// "Only you" the short way: a long press on the video in the profile's grid opens a menu
    /// with "Make private"; once tapped, the video leaves the Videos tab. False when the video
    /// isn't on screen or the menu has no "Make private": the Share sheet does it then.
    fn make_private_from_grid(
        &mut self,
        nth: usize,
        draft: bool,
        report: &mut PostChange,
    ) -> Result<bool> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        self.find1(&o.tile_views, t.launch)?;
        let tiles = self.grid_tiles()?;
        let Some(r) = tiles.get(nth.saturating_sub(1)).copied() else {
            return Ok(false);
        };
        let (_, h) = self.ui.screen_size()?;
        // a tile cut by the bottom bar: the Share sheet finds it by swiping instead
        if r.bottom() > h * 85 / 100 {
            return Ok(false);
        }
        let (x, y) = r.center();
        self.pause();
        self.cancel.check()?;
        self.ui.long_press(x, y, o.long_press_ms)?;
        // the menu is a window of its own: looked for there, then back to TikTok's only
        self.ui.all_windows(true)?;
        let found = self.find(&[Selector::XPath(o.make_private.clone())], t.field);
        let found = match found {
            Ok(Some(item)) if !draft => {
                (self.say)("making it private from the grid");
                self.tap(&item).map(|_| true)
            }
            other => other.map(|f| f.is_some()),
        };
        self.ui.all_windows(false)?;
        let found = found?;
        if !found {
            // a plain tap opened the video, or the menu has no such line
            self.back()?;
            self.find1(&self.app.profile.account_label.clone(), t.field)?;
            return Ok(false);
        }
        report.caption = format!("video {nth} of the Videos tab");
        if draft {
            self.back()?;
            report
                .notes
                .push("draft: the long press menu opened, \"Make private\" left untapped".into());
            return Ok(true);
        }
        // it leaves the tab: one tile fewer
        let deadline = Instant::now() + App::secs(t.video);
        loop {
            self.cancel.check()?;
            // only counted: the grid redraws meanwhile, its tiles go stale before their box is read
            if self.ui.find_all(&sel(&o.tile_views), None)?.len() < tiles.len() {
                report.notes.push("now \"Only you\"".into());
                report.done = true;
                return Ok(true);
            }
            if Instant::now() >= deadline {
                report.problems.push(
                    "the video stayed in the Videos tab after \"Make private\": check it yourself"
                        .into(),
                );
                return Ok(true);
            }
            thread::sleep(POLL);
        }
    }

    /// The profile grid's videos, top to bottom then left to right; read again when the grid
    /// redraws mid-read.
    fn grid_tiles(&mut self) -> Result<Vec<Rect>> {
        let o = self.app.own_posts.clone();
        let mut last = None;
        for _ in 0..REDRAWS {
            let read = (|| -> Result<Vec<(ElementId, Rect)>> {
                let mut v = Vec::new();
                for e in self.ui.find_all(&sel(&o.tile_views), None)? {
                    let r = self.ui.rect(&e)?;
                    v.push((e, r));
                }
                Ok(v)
            })();
            match read {
                Ok(v) => return Ok(in_order(v).into_iter().map(|(_, r)| r).collect()),
                Err(e) => last = Some(e),
            }
            thread::sleep(POLL);
        }
        Err(last.unwrap_or_else(|| Error::App("the profile's grid didn't settle".into())))
    }

    /// The video `which` names, open in the player: the grid's first opened, then a swipe up
    /// for each next one until it is found.
    fn open_own_post(&mut self, handle: &Handle, which: &Which) -> Result<OwnPost> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        self.find1(&o.tile_views, t.launch)?;
        let tiles = {
            let mut v = Vec::new();
            for e in self.ui.find_all(&sel(&o.tile_views), None)? {
                let r = self.ui.rect(&e)?;
                v.push((e, r));
            }
            in_order(v)
        };
        let Some((first, _)) = tiles.into_iter().next() else {
            return Err(Error::Invalid(format!(
                "@{handle} has no video in its Videos tab"
            )));
        };
        self.tap(&first)?;
        if self.find1(&o.own_marker, t.video)?.is_none() {
            return Err(Error::App(
                "the video didn't open from the profile: look at the phone".into(),
            ));
        }
        let (w, h) = self.ui.screen_size()?;
        let mut last: Option<OwnPost> = None;
        let mut seen = 0usize;
        loop {
            let deadline = Instant::now() + App::secs(t.video);
            let next = loop {
                self.cancel.check()?;
                let p = read_player(&screen::nodes(&self.ui.source()?), &o);
                if p.is_some() && p != last {
                    break p;
                }
                if Instant::now() >= deadline {
                    break None;
                }
                thread::sleep(POLL);
            };
            let Some(p) = next else { break };
            seen += 1;
            if which.is(&p, seen) {
                (self.say)(&format!(
                    "found it: {}",
                    p.caption.chars().take(50).collect::<String>()
                ));
                return Ok(p);
            }
            last = Some(p);
            if which.past(seen) {
                break;
            }
            self.pause();
            self.ui.swipe(
                Rect {
                    x: w / 10,
                    y: h / 4,
                    width: w * 8 / 10,
                    height: h / 2,
                },
                Direction::Up,
            )?;
        }
        self.back()?;
        Err(Error::Invalid(format!(
            "@{handle} has no such video ({}): {seen} looked at",
            which.describe()
        )))
    }

    /// From the open video: its Share sheet, then `item` in the sheet's last row, which
    /// scrolls sideways (left first, then back right). False when it isn't there.
    fn tap_in_share_sheet(&mut self, item: &str) -> Result<bool> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        let Some(share) = self.find1(&o.share, t.field)? else {
            return Err(Error::App("the video's Share button wasn't there".into()));
        };
        self.tap(&share)?;
        let (w, h) = self.ui.screen_size()?;
        for k in 0..12 {
            if let Some(e) = self.find1(item, if k == 0 { t.field } else { 0.0 })? {
                self.tap(&e)?;
                return Ok(true);
            }
            // the last row: the lowest buttons named by a description
            let row = screen::nodes(&self.ui.source()?)
                .into_iter()
                .filter(|n| !n.desc.is_empty() && n.rect.y > h / 2)
                .map(|n| n.rect.y + n.rect.height / 2)
                .max();
            let Some(y) = row else { break };
            let (from, to) = if k < 6 {
                (w * 85 / 100, w * 40 / 100)
            } else {
                (w * 15 / 100, w * 60 / 100)
            };
            self.pause();
            self.ui.drag((from, y), (to, y), 1500)?;
            thread::sleep(Duration::from_millis(600));
        }
        self.back()?;
        Ok(false)
    }

    fn set_post_visibility(
        &mut self,
        v: Visibility,
        draft: bool,
        report: &mut PostChange,
    ) -> Result<()> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        let name = self.app.visibility_name(v).to_owned();
        if !self.tap_in_share_sheet(&o.privacy_settings)? {
            report.problems.push(
                "no \"Privacy settings\" in the video's Share sheet: change it yourself".into(),
            );
            return Ok(());
        }
        if self.find1(&o.privacy_sheet, t.launch)?.is_none() {
            return Err(Error::App("\"Privacy settings\" didn't open".into()));
        }
        let Some(line) = self.find(&[self.app.visibility_choice(v)], t.field)? else {
            report.problems.push(format!(
                "no \"{name}\" in \"Privacy settings\": change it yourself"
            ));
            return self.close_sheet();
        };
        let ticked = |me: &mut Self| -> Result<bool> {
            let l = me.ui.rect(&line)?;
            let middle = l.y + l.height / 2;
            for r in me.ui.find_all(&sel(&o.radio_checked), None)? {
                let rr = me.ui.rect(&r)?;
                if rr.y <= middle && middle <= rr.bottom() {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        if ticked(self)? {
            report.notes.push(format!("\"{name}\" already"));
            report.done = true;
            return self.close_sheet();
        }
        if draft {
            report.notes.push(format!(
                "draft: \"Privacy settings\" opened, \"{name}\" left untapped"
            ));
            return self.close_sheet();
        }
        (self.say)(&format!("who can view it: {name}"));
        self.tap(&line)?;
        let deadline = Instant::now() + App::secs(t.field);
        while !ticked(self)? {
            if Instant::now() >= deadline {
                report.problems.push(format!(
                    "\"{name}\" didn't show as chosen: check the video's privacy yourself"
                ));
                return self.close_sheet();
            }
            thread::sleep(POLL);
        }
        report.notes.push(format!("now \"{name}\""));
        report.done = true;
        self.close_sheet()
    }

    fn close_sheet(&mut self) -> Result<()> {
        let o = self.app.own_posts.clone();
        match self.find1(&o.sheet_close, 1.0)? {
            Some(c) => self.tap(&c),
            None => self.back(),
        }
    }

    fn delete_post(&mut self, draft: bool, report: &mut PostChange) -> Result<()> {
        let t = self.app.timeouts.clone();
        let o = self.app.own_posts.clone();
        if !self.tap_in_share_sheet(&o.delete)? {
            report
                .problems
                .push("no Delete in the video's Share sheet: delete it yourself".into());
            return Ok(());
        }
        // Delete opens its own sheet first: only its Delete deletes
        if self.find1(&o.delete_asks, t.field)?.is_none() {
            report.problems.push(
                "TikTok's Delete sheet didn't open: nothing was deleted, look at the phone".into(),
            );
            self.back()?;
            return Ok(());
        }
        let button = if draft {
            &o.delete_cancel
        } else {
            &o.delete_confirm
        };
        let Some(b) = self.find1(button, t.field)? else {
            report.problems.push(
                "no Delete in TikTok's Delete sheet: nothing was deleted, look at the phone".into(),
            );
            return Ok(());
        };
        if !draft {
            (self.say)("deleting it");
        }
        self.tap(&b)?;
        if draft {
            report
                .notes
                .push("draft: TikTok's Delete sheet opened, then closed".into());
            return Ok(());
        }
        if !self.gone(&o.delete_asks, t.posted)? {
            report
                .problems
                .push("TikTok's Delete sheet stayed after Delete: look at the phone".into());
            return Ok(());
        }
        report.notes.push("deleted".into());
        report.done = true;
        Ok(())
    }

    /// The open video's "Video analysis", read box by box (each tab, scrolled down), then
    /// back to the video; pictures of it instead when its words stay hidden. Nothing when the
    /// video has none yet (too young): its counts are enough.
    fn analysis(&mut self) -> Result<(Option<PostInsights>, Vec<Vec<u8>>)> {
        let o = self.app.own_posts.clone();
        let t = self.app.timeouts.clone();
        let Some(more) = self.find1(&o.insights_more, 0.0)? else {
            return Ok((None, Vec::new()));
        };
        self.tap(&more)?;
        thread::sleep(App::secs(t.insights));
        let mut reader = Reader::default();
        // a screen reader just started needs longer before the page declares its words
        let mut revealed = false;
        for wait in [t.reveal, t.reveal * 2.0] {
            if !self.reveal(wait)? {
                break;
            }
            if screen::nodes(&self.ui.source()?)
                .iter()
                .any(|n| !n.text.trim().is_empty())
            {
                revealed = true;
                break;
            }
        }
        if revealed {
            self.read_tab(&mut reader)?;
            for tab in &o.insights_tabs {
                let nodes = screen::nodes(&self.ui.source()?);
                let Some(n) = nodes.iter().find(|n| n.text.trim() == tab) else {
                    continue;
                };
                let (x, y) = n.rect.center();
                self.tap_at(x, y, false)?;
                thread::sleep(Duration::from_millis(1500));
                // a tab opens where the last one was scrolled to: from its top
                self.scroll_to_top()?;
                reader.next_tab();
                self.read_tab(&mut reader)?;
            }
        }
        let read = reader.done();
        let mut shots = Vec::new();
        if read.is_none() {
            let (w, h) = self.ui.screen_size()?;
            for k in 0..o.insights_screens.max(1) {
                self.cancel.check()?;
                if k > 0 {
                    self.ui.swipe(scroll_area(w, h), Direction::Up)?;
                    thread::sleep(Duration::from_millis(1200));
                }
                shots.push(self.dev.screencap()?);
            }
        }
        self.back()?;
        if self.find1(&o.own_marker, t.video)?.is_none() {
            return Err(Error::App(
                "back from a video's analysis, its video didn't show again: look at the phone"
                    .into(),
            ));
        }
        (self.say)(&if read.is_some() {
            "its analysis read".to_owned()
        } else {
            format!("{} pictures of its analysis", shots.len())
        });
        Ok((read, shots))
    }

    /// One tab of the analysis, scrolled down a third of the screen at a time until nothing
    /// new shows.
    fn read_tab(&mut self, reader: &mut Reader) -> Result<()> {
        // a tab just opened may still be loading its top: give it a few looks before scrolling
        for _ in 0..3 {
            self.cancel.check()?;
            if reader.read(&screen::nodes(&self.ui.source()?)) {
                break;
            }
            thread::sleep(Duration::from_millis(1500));
        }
        for _ in 0..14 {
            self.scroll(true)?;
            self.cancel.check()?;
            if !reader.read(&screen::nodes(&self.ui.source()?)) {
                break;
            }
        }
        Ok(())
    }

    /// Back to the top of the analysis: scrolled up until it no longer moves.
    fn scroll_to_top(&mut self) -> Result<()> {
        let words = |s: &str| -> Vec<String> {
            screen::nodes(s)
                .into_iter()
                .map(|n| n.text)
                .filter(|t| !t.is_empty())
                .collect()
        };
        let mut before = words(&self.ui.source()?);
        for _ in 0..12 {
            self.cancel.check()?;
            self.scroll(false)?;
            let now = words(&self.ui.source()?);
            if now == before {
                break;
            }
            before = now;
        }
        Ok(())
    }

    /// A slow drag of a third of the screen, down the page (`down`) or back up: a quick swipe
    /// flings it further and skips lines.
    fn scroll(&mut self, down: bool) -> Result<()> {
        let (w, h) = self.ui.screen_size()?;
        let (from, to) = if down {
            (h * 2 / 3, h / 3)
        } else {
            (h / 3, h * 2 / 3)
        };
        self.dev
            .shell(&format!("input swipe {x} {from} {x} {to} 700", x = w / 2))?;
        thread::sleep(Duration::from_millis(900));
        Ok(())
    }

    /// TikTok's analysis declares its words to Android only once a screen reader was on while
    /// someone connected to its accessibility: the first reader installed is turned on for a
    /// moment, the UI session connects anew meanwhile, then everything is put back as it was
    /// and what the reader left on top (its tutorial, a permission it asks for) goes away.
    /// False when the phone has none.
    fn reveal(&mut self, wait: f64) -> Result<bool> {
        let o = self.app.own_posts.clone();
        let installed = self.dev.shell("pm list packages")?;
        let has = |svc: &&String| {
            let pkg = svc.split('/').next().unwrap_or_default();
            installed
                .lines()
                .any(|l| l.trim() == format!("package:{pkg}"))
        };
        let Some(svc) = o.screen_readers.iter().find(has).cloned() else {
            return Ok(false);
        };
        let pkg = svc.split('/').next().unwrap_or_default().to_owned();
        let before = setting(
            &self
                .dev
                .shell("settings get secure enabled_accessibility_services")?,
        );
        let was_on = setting(
            &self
                .dev
                .shell("settings get secure accessibility_enabled")?,
        );
        if before.split(':').any(|s| s == svc) {
            // already on: the words are there
            return Ok(true);
        }
        let list = if before.is_empty() {
            svc.clone()
        } else {
            format!("{before}:{svc}")
        };
        let on = self.dev.shell(&format!(
            "settings put secure enabled_accessibility_services {list}; settings put secure accessibility_enabled 1"
        ));
        thread::sleep(App::secs(wait));
        // TikTok looks at what is switched on when someone connects to its accessibility anew:
        // connect while the reader is on (then again once it is off, to read)
        let fresh = self.ui.reconnect();
        // put back as it was, whatever happened above
        let services = if before.is_empty() {
            "settings delete secure enabled_accessibility_services".to_owned()
        } else {
            format!("settings put secure enabled_accessibility_services {before}")
        };
        let enabled = if was_on.is_empty() {
            "0"
        } else {
            was_on.as_str()
        };
        self.dev.shell(&format!(
            "{services}; settings put secure accessibility_enabled {enabled}; am force-stop {pkg}"
        ))?;
        on?;
        fresh?;
        thread::sleep(Duration::from_millis(1500));
        for _ in 0..2 {
            let front = self.dev.shell("dumpsys window | grep mCurrentFocus")?;
            if !(front.contains("permissioncontroller") || front.contains(&pkg)) {
                break;
            }
            self.ui.key(keycode::BACK)?;
            thread::sleep(Duration::from_millis(800));
        }
        self.ui.reconnect()?;
        Ok(true)
    }

    // --- the picker ---------------------------------------------------------------------------

    /// How many files are picked: what "Next (n)" says, or, beside a Next that doesn't count, the
    /// highest number in the circles (each pick writes its place in the post in its own).
    fn picked_count(&mut self) -> Result<usize> {
        if let Some(next) = self.find1(&self.app.picker.next.clone(), 0.0)? {
            let text = self.ui.text(&next)?;
            return Ok(text
                .split(['(', ')'])
                .nth(1)
                .and_then(|n| n.trim().parse().ok())
                .unwrap_or(0));
        }
        if self.plain_next()?.is_none() {
            return Ok(0);
        }
        let mut last = None;
        for _ in 0..REDRAWS {
            match self.highest_circle() {
                Ok(n) => return Ok(n),
                Err(e) if e.is_waiting() => return Err(e),
                // the grid redrew under the read
                Err(e) => last = Some(e),
            }
            thread::sleep(POLL);
        }
        Err(last.unwrap_or_else(|| Error::App("TikTok's picker didn't settle".into())))
    }

    fn highest_circle(&mut self) -> Result<usize> {
        let Some((grid, _)) = self.biggest_grid()? else {
            return Ok(0);
        };
        let mut most = 0;
        for c in self
            .ui
            .find_all(&sel(&self.app.picker.pick_circle.clone()), Some(&grid))?
        {
            most = most.max(self.ui.text(&c)?.trim().parse().unwrap_or(0));
        }
        Ok(most)
    }

    /// The picker's Next when it doesn't count: the widest one, over half the screen. The camera's
    /// own, behind the picker, is small.
    fn plain_next(&mut self) -> Result<Option<ElementId>> {
        let s = self.app.picker.next_plain.clone();
        if s.is_empty() {
            return Ok(None);
        }
        let (w, _) = self.ui.screen_size()?;
        for b in self.ui.find_all(&sel(&s), None)? {
            // gone between the two calls: looked for again by whoever waits for it
            if self.ui.rect(&b).is_ok_and(|r| r.width > w / 2) {
                return Ok(Some(b));
            }
        }
        Ok(None)
    }

    /// The picker's Next, whichever this phone has.
    fn picker_next(&mut self) -> Result<Option<ElementId>> {
        let deadline = Instant::now() + App::secs(self.app.timeouts.field);
        loop {
            if let Some(b) = self.find1(&self.app.picker.next.clone(), 0.0)? {
                return Ok(Some(b));
            }
            if let Some(b) = self.plain_next()? {
                return Ok(Some(b));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            thread::sleep(POLL);
        }
    }

    fn picked_becomes(&mut self, n: usize) -> Result<bool> {
        let deadline = Instant::now() + App::secs(self.app.timeouts.field);
        while self.picked_count()? != n {
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(POLL);
        }
        Ok(true)
    }

    /// The biggest list on the screen: the picker.
    fn biggest_grid(&mut self) -> Result<Option<(ElementId, Rect)>> {
        let mut best: Option<(ElementId, Rect)> = None;
        for s in self.app.picker.grids.clone() {
            for g in self.ui.find_all(&sel(&s), None)? {
                let r = self.ui.rect(&g)?;
                if best.as_ref().is_none_or(|(_, b)| r.area() > b.area()) {
                    best = Some((g, r));
                }
            }
        }
        Ok(best)
    }

    /// The picker's box and its cells, in reading order, once at least `count` are there or they
    /// fill the picker. The picker redraws while it loads, which loses the cells mid-read.
    fn cell_boxes(&mut self, count: usize) -> Result<(Rect, Vec<Rect>)> {
        let deadline = Instant::now() + App::secs(self.app.timeouts.gallery);
        let mut redraws = 0;
        loop {
            let read: Result<(Rect, Vec<Rect>)> = (|| {
                let Some((grid, rect)) = self.biggest_grid()? else {
                    return Ok((Rect::default(), vec![]));
                };
                let mut cells = Vec::new();
                for c in self
                    .ui
                    .find_all(&Selector::XPath("/*/*".into()), Some(&grid))?
                {
                    let r = self.ui.rect(&c)?;
                    cells.push((c, r));
                }
                Ok((rect, in_order(cells).into_iter().map(|(_, r)| r).collect()))
            })();
            match read {
                Ok((grid, boxes)) => {
                    if boxes.len() >= count || fills(grid, &boxes) || Instant::now() >= deadline {
                        return Ok((grid, boxes));
                    }
                }
                Err(_) if redraws < REDRAWS => redraws += 1,
                Err(e) => return Err(e),
            }
            thread::sleep(POLL);
        }
    }

    /// The picker's box, and the selection circles whole on the screen, in reading order, each
    /// with its text: its pick's number, or "".
    fn circles(&mut self) -> Result<Circles> {
        let deadline = Instant::now() + App::secs(self.app.timeouts.gallery);
        loop {
            let read: Result<Option<Circles>> = (|| {
                let Some((grid, rect)) = self.biggest_grid()? else {
                    return Ok(None);
                };
                let mut circles = Vec::new();
                for c in self
                    .ui
                    .find_all(&sel(&self.app.picker.pick_circle.clone()), Some(&grid))?
                {
                    let r = self.ui.rect(&c)?;
                    let t = self.ui.text(&c)?.trim().to_owned();
                    circles.push((c, r, t));
                }
                circles.sort_by_key(|(_, r, _)| (r.y, r.x));
                // a circle cut off by an edge is narrower one way than the other
                let whole = circles
                    .iter()
                    .map(|(_, r, _)| r.width.max(r.height))
                    .max()
                    .unwrap_or(0);
                Ok(Some((
                    rect,
                    circles
                        .into_iter()
                        .filter(|(_, r, _)| r.width >= whole - 2 && r.height >= whole - 2)
                        .map(|(_, r, t)| (r, t))
                        .collect(),
                )))
            })();
            if let Ok(Some(found)) = read {
                return Ok(found);
            }
            if Instant::now() >= deadline {
                return Ok((Rect::default(), vec![]));
            }
            thread::sleep(POLL);
        }
    }

    /// Select the first `count` cells in reading order, one at a time: each tap has to take
    /// ("Next (n)" counts it) before the next. The picker moves under the taps (a tray comes up
    /// over its bottom row, a cut-off cell scrolls into view), so the circles are read again when
    /// needed, and the next cell is the one after the circle that reads the last pick's number.
    fn select_cells(
        &mut self,
        count: usize,
        mut grid: Rect,
        boxes: &[Rect],
    ) -> Result<Option<String>> {
        if boxes.len() < count && !fills(grid, boxes) {
            return Ok(Some(format!(
                "TikTok's picker showed {} of the {count} files: {PICK_FIX}",
                boxes.len()
            )));
        }
        let (mut picked, mut scrolls) = (0usize, 0usize);
        let mut circles: Vec<(Rect, String)> = Vec::new();
        let mut after: Option<usize> = None;
        while picked < count {
            if picked < 2 || after.is_none_or(|a| a >= circles.len()) {
                (grid, circles) = self.circles()?;
                after = if picked == 0 {
                    (!circles.is_empty()).then_some(0)
                } else {
                    circles
                        .iter()
                        .position(|(_, t)| t == &picked.to_string())
                        .map(|i| i + 1)
                };
            }
            let Some(next) = after.filter(|a| *a < circles.len()) else {
                if scrolls >= count {
                    return Ok(Some(format!(
                        "TikTok's picker showed {picked} of the {count} files: {PICK_FIX}"
                    )));
                }
                // a slow drag up by half the picker: its grid ignores swipes, and a drag doesn't
                // fling on past the last pick
                let x = grid.x + grid.width / 2;
                let start = grid.y + grid.height * 3 / 4;
                self.ui
                    .drag((x, start), (x, start - grid.height / 2), 800)?;
                scrolls += 1;
                after = None;
                continue;
            };
            let (x, y) = circles[next].0.center();
            self.tap_at(x, y, true)?;
            if !self.picked_becomes(picked + 1)? {
                let n = self.picked_count()?;
                return Ok(Some(format!(
                    "TikTok says {n} files are picked, not {}: {PICK_FIX}",
                    picked + 1
                )));
            }
            picked += 1;
            let bottom_row = circles.iter().map(|(r, _)| r.y).max().unwrap_or(0);
            after = if circles[next].0.y >= bottom_row - 2 {
                None
            } else {
                Some(next + 1)
            };
        }
        Ok(None)
    }

    /// Open the picker on the right tab and pick the newest `count` files. None once picked and
    /// Next tapped, else what went wrong.
    fn pick(&mut self, video: bool, count: usize) -> Result<Option<String>> {
        let t = self.app.timeouts.clone();
        let p = self.app.picker.clone();
        for (what, s) in [("Create", &p.create), ("gallery", &p.gallery)] {
            let Some(b) = self.find1(s, t.launch)? else {
                return Ok(Some(format!(
                    "TikTok's {what} button wasn't there: {PICK_FIX}"
                )));
            };
            self.tap(&b)?;
        }
        let tab = if video { &p.videos_tab } else { &p.photos_tab };
        if let Some(tab) = self.find1(tab, t.field)? {
            self.tap(&tab)?;
        }
        let (grid, boxes) = self.cell_boxes(count)?;
        let already = self.picked_count()?;
        if already > 0 {
            if let Some(clear) = self.find1(&p.clear_picks, t.field)? {
                self.tap(&clear)?;
            }
            if self.picked_count()? > 0 {
                return Ok(Some(format!(
                    "TikTok's picker already had {already} files picked: unpick them, then retry"
                )));
            }
        }
        if let Some(problem) = self.select_cells(count, grid, &boxes)? {
            return Ok(Some(problem));
        }
        let Some(next) = self.picker_next()? else {
            return Ok(Some(format!(
                "TikTok's Next button wasn't there: {PICK_FIX}"
            )));
        };
        self.tap(&next)?;
        Ok(None)
    }

    // --- the editor and the post screen -------------------------------------------------------

    fn hide_keyboard(&mut self) -> Result<()> {
        if self.keyboard_shown() {
            self.ui.key(keycode::BACK)?;
        }
        Ok(())
    }

    /// Replace what a box holds with `text`, then put the keyboard away so it covers nothing.
    fn type_text(&mut self, el: &ElementId, text: &str) -> Result<()> {
        self.tap(el)?;
        self.ui.set_text(el, text)?;
        self.hide_keyboard()
    }

    /// [`Self::type_text`] for a box of the post screen, then back to the post screen itself.
    /// TikTok turns typed #hashtags into hashtags by itself, but while the text ends on one (or
    /// on an @mention) it keeps a list of suggestions open over the post screen, which hid the
    /// rest of the steps: a space after it closes the list, and TikTok trims it when posting.
    fn type_on_post_screen(&mut self, el: &ElementId, text: &str) -> Result<()> {
        let last = text.split_whitespace().last().unwrap_or_default();
        if last.starts_with('#') || last.starts_with('@') {
            self.type_text(el, &format!("{text} "))?;
        } else {
            self.type_text(el, text)?;
        }
        self.settle_post_screen(text.contains(['#', '@']))
    }

    /// Back to the post screen itself once something was typed: when its Post button stays
    /// hidden, a suggestions list still covers it (some TikTok versions keep it open after the
    /// keyboard went), and one Back closes it. Post may only be slow to come back while the
    /// keyboard closes, and a Back then leaves the post screen for the editor: so Post is waited
    /// for as long as any button first, and if the Back did land on the editor, its Next goes
    /// back to the post screen, which keeps what was typed.
    ///
    /// With hashtags or mentions typed, the list may also stay open over the middle of the
    /// screen only, Post still showing: then the row of who can view the post is what it hides.
    fn settle_post_screen(&mut self, tagged: bool) -> Result<()> {
        let (post, field) = (self.app.post_screen.post.clone(), self.app.timeouts.field);
        let row = self.app.post_screen.visibility_row.clone();
        if self.find1(&post, field)?.is_some()
            && (!tagged || self.find1(&row, field.min(2.0))?.is_some())
        {
            return Ok(());
        }
        (self.say)("hashtag suggestions or a list cover the post screen: closing them");
        self.back()?;
        if self.find1(&post, field)?.is_none()
            && let Some(next) = self.find1(&self.app.editor.next.clone(), 1.0)?
        {
            self.tap(&next)?;
        }
        Ok(())
    }

    fn keyboard_shown(&self) -> bool {
        self.dev
            .shell("dumpsys input_method | grep -c 'mInputShown=true'")
            .unwrap_or_default()
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
            > 0
    }

    fn pill(&mut self) -> Result<String> {
        match self.find1(&self.app.editor.sound_pill.clone(), self.app.timeouts.field)? {
            Some(p) => Ok(self.ui.text(&p)?.trim().to_owned()),
            None => Ok(String::new()),
        }
    }

    /// Take off the sound TikTok put on the video by itself: its ✕, right of the pill on the
    /// same row (never the editor's own close, which leaves it). True once the pill says "Add
    /// sound" again.
    fn drop_sound(&mut self) -> Result<bool> {
        let t = self.app.timeouts.clone();
        let Some(pill) = self.find1(&self.app.editor.sound_pill.clone(), t.field)? else {
            return Ok(false);
        };
        let p = self.ui.rect(&pill)?;
        let middle = p.y + p.height / 2;
        let mut close = None;
        for c in self
            .ui
            .find_all(&sel(&self.app.editor.sound_remove), None)?
        {
            let r = self.ui.rect(&c)?;
            if r.x >= p.right() - 10 && r.y <= middle && middle <= r.bottom() {
                close = Some(c);
                break;
            }
        }
        let Some(close) = close else {
            return Ok(false);
        };
        self.tap(&close)?;
        let deadline = Instant::now() + App::secs(t.field);
        loop {
            let now = self.pill()?;
            if now.is_empty() || now.eq_ignore_ascii_case("add sound") {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(400));
        }
    }

    fn right_of(&mut self, anchor: &ElementId) -> Result<Option<ElementId>> {
        let a = self.ui.rect(anchor)?;
        let middle = a.y + a.height / 2;
        let mut best: Option<(ElementId, i32)> = None;
        for icon in self.ui.find_all(&sel(&self.app.editor.icon_button), None)? {
            let r = self.ui.rect(&icon)?;
            if r.x >= a.right()
                && r.y <= middle
                && middle <= r.bottom()
                && best.as_ref().is_none_or(|(_, x)| r.x > *x)
            {
                best = Some((icon, r.x));
            }
        }
        Ok(best.map(|(e, _)| e))
    }

    /// The first row of the sound search's results: a tall row of the biggest list that isn't
    /// the "Videos with related sounds" strip.
    fn first_result(&mut self) -> Result<Option<Rect>> {
        let deadline = Instant::now() + App::secs(self.app.timeouts.sound);
        loop {
            let mut biggest: Option<(ElementId, Rect)> = None;
            for l in self
                .ui
                .find_all(&sel(&self.app.editor.results_list), None)?
            {
                let r = self.ui.rect(&l)?;
                if biggest.as_ref().is_none_or(|(_, b)| r.area() > b.area()) {
                    biggest = Some((l, r));
                }
            }
            if let Some((list, _)) = biggest {
                for row in self
                    .ui
                    .find_all(&Selector::XPath("/*/*".into()), Some(&list))?
                {
                    let r = self.ui.rect(&row)?;
                    let nested = !self
                        .ui
                        .find_all(&sel(&self.app.editor.nested_list), Some(&row))?
                        .is_empty();
                    if r.height >= 100 && !nested {
                        return Ok(Some(r));
                    }
                }
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            thread::sleep(POLL);
        }
    }

    fn back_to_editor(&mut self) -> Result<()> {
        for _ in 0..3 {
            self.back()?;
            if self
                .find1(&self.app.editor.next.clone(), self.app.timeouts.field)?
                .is_some()
            {
                break;
            }
        }
        Ok(())
    }

    /// Search TikTok's sounds and use the first result, read back from the editor.
    fn sound_step(&mut self, report: &mut PostReport, sound: &str, fix: &str) -> Result<()> {
        let (t, e) = (self.app.timeouts.clone(), self.app.editor.clone());
        let Some(pill) = self.find1(&e.sound_pill, t.field)? else {
            report
                .problems
                .push(format!("the editor's sound button wasn't there: {fix}"));
            return Ok(());
        };
        self.tap(&pill)?;
        let icon = match self.find1(&e.sound_tab, t.sound)? {
            Some(tab) => self.right_of(&tab)?,
            None => None,
        };
        let Some(icon) = icon else {
            report
                .problems
                .push(format!("TikTok's sound search wasn't there: {fix}"));
            return self.back();
        };
        self.tap(&icon)?;
        let Some(search) = self.find1(&e.sound_search, t.sound)? else {
            report
                .problems
                .push(format!("TikTok's sound search wasn't there: {fix}"));
            return self.back_to_editor();
        };
        self.type_text(&search, sound)?;
        match self.find1(&e.sound_search_go, t.field)? {
            Some(go) => self.tap(&go)?,
            None => self.ui.key(keycode::ENTER)?,
        }
        let Some(row) = self.first_result()? else {
            report
                .problems
                .push(format!("no sound found for {sound:?}: {fix}"));
            return self.back_to_editor();
        };
        let (fx, fy) = e.use_spot;
        self.tap_at(
            row.x + (f64::from(row.width) * fx) as i32,
            row.y + (f64::from(row.height) * fy) as i32,
            false,
        )?;
        self.back_to_editor()?;
        let used = self.pill()?;
        if used.is_empty() {
            report
                .problems
                .push(format!("couldn't tell which sound TikTok used: {fix}"));
        } else {
            report.sound = Some(used);
        }
        Ok(())
    }

    fn visibility_step(&mut self, report: &mut PostReport, wanted: Visibility) -> Result<()> {
        let (t, ps) = (self.app.timeouts.clone(), self.app.post_screen.clone());
        let Some(row) = self.find1(&ps.visibility_row, t.field)? else {
            if wanted != Visibility::Everyone {
                report.problems.push(format!(
                    "TikTok's \"Who can view this post\" wasn't there: {VISIBILITY_FIX}"
                ));
            }
            return Ok(());
        };
        let shown = self.ui.text(&row)?;
        if self.app.shown_visibility(&shown) == Some(wanted) {
            report.visibility = Some(wanted);
            return Ok(());
        }
        self.tap(&row)?;
        let option = self.find(&[self.app.visibility_choice(wanted)], t.field)?;
        if let Some(o) = &option {
            self.tap(o)?;
        }
        if self.find1(&ps.visibility_sheet, 0.0)?.is_some() {
            self.back()?; // the sheet stays up after a choice
        }
        let name = self.app.visibility_name(wanted).to_owned();
        if option.is_none() {
            report
                .problems
                .push(format!("TikTok's list has no \"{name}\": {VISIBILITY_FIX}"));
            return Ok(());
        }
        // the row is redrawn as the sheet goes: look a few times until it reads the choice
        let deadline = Instant::now() + App::secs(t.field);
        let mut shown = String::new();
        for look in 1.. {
            shown = match self.find1(&ps.visibility_row, 0.0)? {
                Some(r) => self.ui.text(&r)?.trim().to_owned(),
                None => String::new(),
            };
            report.visibility = self.app.shown_visibility(&shown);
            if report.visibility == Some(wanted) || (look >= 3 && Instant::now() >= deadline) {
                break;
            }
            thread::sleep(POLL);
        }
        if report.visibility != Some(wanted) {
            let shown = if shown.is_empty() {
                "nothing".to_owned()
            } else {
                shown
            };
            report.problems.push(format!(
                "\"Who can view this post\" reads {shown}, not {name}: {VISIBILITY_FIX}"
            ));
        }
        Ok(())
    }

    /// Sound, Next, title, description and who can see it. A step that fails is a problem for a
    /// person to finish; once the phone stops answering, the rest is skipped.
    /// The words on the video with TikTok's Text tool, in the white box look. Anything that
    /// doesn't go is a problem: the post isn't posted without its words.
    fn text_step(&mut self, report: &mut PostReport, words: &str) -> Result<()> {
        let e = self.app.editor.clone();
        // the first line is the hook, the lines under it a smaller note (who made it)
        let mut lines = words.trim().lines();
        let head = lines.next().unwrap_or_default().trim().to_owned();
        let rest: Vec<&str> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
        let (_, h) = self.ui.screen_size()?;
        (self.say)("putting the text on the video");
        let mut top = (f64::from(h) * e.text_at) as i32;
        let blocks = [
            (head, e.text_line, e.text_shrink),
            (rest.join(" "), e.note_line, e.note_shrink),
        ];
        for (words, line, shrink) in blocks {
            if words.is_empty() {
                continue;
            }
            match self.place_words(&words, line, shrink, top)? {
                Ok(r) => top = r.bottom() + e.text_gap,
                Err(problem) => {
                    report.problems.push(problem);
                    return Ok(());
                }
            }
        }
        report
            .notes
            .push("text put on the video, near the top".into());
        Ok(())
    }

    /// One block of words on the video: typed in the Text tool, in the chosen look, made
    /// smaller by a pinch (`shrink` of its size taken off), then dragged so its top is at `top`
    /// (TikTok drops it in the middle, over what the video shows). Where it ended up, or the
    /// problem.
    fn place_words(
        &mut self,
        words: &str,
        line: usize,
        shrink: f64,
        top: i32,
    ) -> Result<std::result::Result<Rect, String>> {
        let (t, e) = (self.app.timeouts.clone(), self.app.editor.clone());
        let Some(tool) = self.find1(&e.text_tool, t.field)? else {
            return Ok(Err(
                "the editor's Text tool wasn't there: add the text yourself".into(),
            ));
        };
        self.tap(&tool)?;
        let Some(field) = self.find1(&e.text_box, t.field)? else {
            return Ok(Err(
                "the Text tool's box didn't open: add the text yourself".into(),
            ));
        };
        let words = wrapped(words, line);
        self.ui.set_text(&field, &words)?;
        if self.white_box_look()? {
            // the look wanted is that many taps past the white box, the one that can be seen
            if let Some(button) = self.find1(&e.text_style, t.field)? {
                for _ in 0..e.text_look {
                    self.tap(&button)?;
                    thread::sleep(Duration::from_millis(600));
                }
            }
        }
        let Some(done) = self.find1(&e.text_done, t.field)? else {
            return Ok(Err("no Done for the text: finish it yourself".into()));
        };
        self.tap(&done)?;
        let first = words.lines().next().unwrap_or_default().trim().to_owned();
        let words_on = Selector::XPath(format!(
            "//*[starts-with(@text, {})]",
            xpath_literal(&first)
        ));
        let (Some(mut r), Some(_)) = (
            self.rect_of(&words_on, t.field)?,
            self.find1(&e.next, t.field)?,
        ) else {
            return Ok(Err(
                "the text didn't show on the video after Done: check the editor".into(),
            ));
        };
        if shrink > 0.0 {
            self.pause();
            // fingers near the screen's edge land on the tools column and TikTok ignores the
            // pinch: keep them on the middle of the words, the scale only depends on the ratio
            let (w, _) = self.ui.screen_size()?;
            let width = r.width.min(w / 2);
            let area = Rect {
                x: r.center().0 - width / 2,
                width,
                ..r
            };
            self.ui.pinch(area, shrink)?;
            thread::sleep(Duration::from_millis(800));
            if let Some(after) = self.rect_of(&words_on, t.field)? {
                r = after;
            }
        }
        let (cx, cy) = r.center();
        let to = top + r.height / 2;
        if (cy - to).abs() > r.height / 4 {
            self.pause();
            self.ui.drag((cx, cy), (cx, to), 700)?;
            thread::sleep(Duration::from_millis(800));
            match self.rect_of(&words_on, t.field)? {
                Some(after) if (after.center().1 - to).abs() <= r.height / 2 => r = after,
                _ => {
                    return Ok(Err(
                        "the text stayed in the middle of the video: drag it up yourself".into(),
                    ));
                }
            }
        }
        Ok(Ok(r))
    }

    /// Where what `selector` finds is, read again when the editor redraws it between the find
    /// and the read (after a pinch or a drag it does, more than once).
    fn rect_of(&mut self, selector: &Selector, timeout: f64) -> Result<Option<Rect>> {
        let mut last = None;
        for _ in 0..REDRAWS {
            let Some(el) = self.find(std::slice::from_ref(selector), timeout)? else {
                return Ok(None);
            };
            match self.ui.rect(&el) {
                Ok(r) => return Ok(Some(r)),
                Err(e) => last = Some(e),
            }
            thread::sleep(POLL);
        }
        Err(last.unwrap_or_else(|| Error::App("the editor didn't settle".into())))
    }

    /// Turn the style button until the white box look is on (four looks, kept from last time).
    /// False when it can't be told.
    fn white_box_look(&mut self) -> Result<bool> {
        let e = self.app.editor.clone();
        let Some(button) = self.find1(&e.text_style, self.app.timeouts.field)? else {
            return Ok(false);
        };
        let r = self.ui.rect(&button)?;
        let (w, _) = self.ui.screen_size()?;
        // the button animates as it changes: white twice in a row, a moment apart, is the box
        let mut white_in_a_row = 0;
        for _ in 0..12 {
            let mut white = !e.text_style_spots.is_empty();
            for (fx, fy) in &e.text_style_spots {
                let x = r.x + (r.width as f64 * fx) as i32;
                let y = r.y + (r.height as f64 * fy) as i32;
                white &= self
                    .pixel(x, y, w)?
                    .is_some_and(|p| p.iter().all(|c| *c >= 230));
            }
            if white {
                white_in_a_row += 1;
                if white_in_a_row == 2 {
                    return Ok(true);
                }
                thread::sleep(Duration::from_millis(400));
                continue;
            }
            white_in_a_row = 0;
            self.tap(&button)?;
            thread::sleep(Duration::from_millis(900));
        }
        Ok(false)
    }

    /// One pixel of the screen (red, green, blue), read on the phone: `screencap`'s raw output
    /// is a 16-byte header then 4 bytes a pixel, row by row.
    fn pixel(&self, x: i32, y: i32, width: i32) -> Result<Option<[u8; 3]>> {
        let at = 16 + (i64::from(y) * i64::from(width) + i64::from(x)) * 4 + 1;
        let out = self.dev.shell(&format!(
            "screencap | tail -c +{at} | head -c 4 | od -An -tu1"
        ))?;
        let n: Vec<u8> = out
            .split_whitespace()
            .filter_map(|v| v.parse().ok())
            .collect();
        Ok(match n[..] {
            [r, g, b, _] => Some([r, g, b]),
            _ => None,
        })
    }

    fn fill_editor(&mut self, report: &mut PostReport, post: &Post) -> Result<()> {
        let (t, e, ps) = (
            self.app.timeouts.clone(),
            self.app.editor.clone(),
            self.app.post_screen.clone(),
        );
        match self.find(&[sel(&e.sound_pill), sel(&e.next)], t.editor) {
            Ok(Some(_)) => {}
            _ => report
                .problems
                .push("TikTok's editor didn't open: check the phone".into()),
        }
        type Step<'s, 'a, U, D> =
            Box<dyn FnOnce(&mut TikTok<'a, U, D>, &mut PostReport) -> Result<()> + 's>;
        let mut steps: Vec<(&str, Step<'_, 'a, U, D>)> = Vec::new();
        if let Some(sound) = post.sound.clone() {
            steps.push((
                "add the sound",
                Box::new(move |me, r| me.sound_step(r, &sound, "add one yourself")),
            ));
        } else {
            steps.push((
                "read the sound",
                Box::new(|me, r| {
                    let picked = me.pill()?;
                    if picked.is_empty() || picked.eq_ignore_ascii_case("add sound") {
                        return Ok(());
                    }
                    // no sound asked: the clip keeps its own, TikTok's pick goes
                    if me.drop_sound()? {
                        r.notes.push(format!(
                            "TikTok added the sound \"{picked}\" by itself: taken off"
                        ));
                    } else {
                        r.problems.push(format!(
                            "TikTok added the sound \"{picked}\" by itself and it couldn't be \
                             taken off: tap the ✕ beside it, then Post"
                        ));
                    }
                    Ok(())
                }),
            ));
        }
        if let Some(words) = post.text.clone().filter(|w| !w.trim().is_empty()) {
            steps.push((
                "put the text on the video",
                Box::new(move |me, r| me.text_step(r, &words)),
            ));
        }
        let next_sel = e.next.clone();
        let post_sel = ps.post.clone();
        let editor_wait = t.editor;
        steps.push((
            "go on to the post screen",
            Box::new(move |me, r| {
                let Some(next) = me.find1(&next_sel, me.app.timeouts.field)? else {
                    r.problems
                        .push("the editor's Next button wasn't there: tap Next yourself".into());
                    return Ok(());
                };
                me.tap(&next)?;
                if me.find1(&post_sel, editor_wait)?.is_none() {
                    r.problems
                        .push("TikTok's post screen didn't open: check the phone".into());
                }
                Ok(())
            }),
        ));
        if let Some(title) = post.title.clone().filter(|t| !t.trim().is_empty()) {
            let boxes: Vec<Selector> = ps.title.iter().map(|s| sel(s)).collect();
            steps.push((
                "type the title",
                Box::new(move |me, r| match me.find(&boxes, me.app.timeouts.field)? {
                    Some(b) => me.type_on_post_screen(&b, &title),
                    None => {
                        r.notes.push(
                            "no title box on this post screen: the title was left out".into(),
                        );
                        Ok(())
                    }
                }),
            ));
        }
        let caption = post.caption.trim().to_owned();
        if !caption.is_empty() {
            let boxes: Vec<Selector> = ps.caption.iter().map(|s| sel(s)).collect();
            steps.push((
                "type the description",
                Box::new(move |me, r| match me.find(&boxes, me.app.timeouts.field)? {
                    Some(b) => me.type_on_post_screen(&b, &caption),
                    None => {
                        r.problems.push(
                            "the description box wasn't there: paste the description yourself"
                                .into(),
                        );
                        Ok(())
                    }
                }),
            ));
        }
        let wanted = post.visibility;
        steps.push((
            "choose who can see it",
            Box::new(move |me, r| me.visibility_step(r, wanted)),
        ));

        for (what, step) in steps {
            if let Err(err) = step(self, report) {
                if matches!(err, Error::Cancelled) {
                    return Err(err);
                }
                if !self.ui.is_alive() {
                    report
                        .problems
                        .push(format!("the phone stopped answering: {}", first_line(&err)));
                    return Ok(());
                }
                report
                    .problems
                    .push(format!("couldn't {what} ({})", first_line(&err)));
            }
        }
        Ok(())
    }

    /// Tap Post, only when nothing is left for a person to finish. Posted once the post screen
    /// goes away.
    fn post_step(&mut self, report: &mut PostReport) -> Result<()> {
        if !report.problems.is_empty() {
            report
                .notes
                .push("Post not tapped: finish the above on the phone, then tap it".into());
            return Ok(());
        }
        let (post, t) = (self.app.post_screen.post.clone(), self.app.timeouts.clone());
        let Some(button) = self.find1(&post, t.field)? else {
            report
                .problems
                .push("TikTok's Post button wasn't there: tap it yourself".into());
            return Ok(());
        };
        // before the tap: an error on the way back doesn't say the tap didn't land
        report.tapped = true;
        self.tap(&button)?;
        if self.posted_after(&post, t.posted)? {
            report.posted = true;
        } else {
            report
                .problems
                .push("tapped Post, but TikTok stayed on the post screen: check the phone".into());
        }
        Ok(())
    }

    /// Make the post, its files already in the phone's gallery (newest first): open TikTok on the
    /// account, pick them, fill everything in, and tap Post (unless it's a draft).
    pub fn publish(&mut self, post: &Post) -> Result<PostReport> {
        self.open_on(&post.account)?;
        self.publish_here(post)
    }

    /// Open TikTok on `handle` (see [`TikTok::switch_to`]).
    pub fn open_on(&mut self, handle: &Handle) -> Result<()> {
        self.launch()?;
        self.switch_to(handle)
    }

    /// Drop the half-made post on the screen and open TikTok on `handle` again.
    pub fn start_over(&mut self, handle: &Handle) -> Result<()> {
        self.restart()?;
        self.switch_to(handle)
    }

    /// [`TikTok::publish`] once TikTok is already on the post's account.
    pub fn publish_here(&mut self, post: &Post) -> Result<PostReport> {
        let video = matches!(post.media, Media::Video { .. });
        (self.say)("picking the files");
        let mut report = PostReport::default();
        if let Some(problem) = self.pick(video, post.media.count())? {
            report.problems.push(problem);
            report
                .problems
                .push("nothing was typed: pick the files and fill the post in yourself".into());
            return Ok(report);
        }
        (self.say)("filling the post in");
        self.fill_editor(&mut report, post)?;
        if post.draft {
            report.notes.push("draft: Post left for you to tap".into());
        } else {
            self.cancel.check()?;
            (self.say)("posting");
            match self.post_step(&mut report) {
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => report.problems.push(format!(
                    "couldn't tap Post ({}): check the phone",
                    first_line(&e)
                )),
                Ok(()) => {}
            }
        }
        Ok(report)
    }

    // --- warming a new account up ---------------------------------------------------------

    /// Home, then "For You" at the top, showing a video. False when it didn't.
    fn open_for_you(&mut self) -> Result<bool> {
        let (t, f) = (self.app.timeouts.clone(), self.app.feed.clone());
        let Some(home) = self.find1(&f.home_tab, t.launch)? else {
            return Ok(false);
        };
        self.tap(&home)?;
        let Some(tab) = self.find1(&f.for_you, t.field)? else {
            return Ok(false);
        };
        let (x, y) = self.ui.rect(&tab)?.center();
        self.tap_at(x, y, false)?;
        Ok(self.find1(&f.video, t.video)?.is_some())
    }

    /// Scroll "For You" as a person would, for `plan.minutes`: watch each video a while (most a
    /// few seconds, some longer), like `plan.likes` of them spread over the time, glance at
    /// LIVEs and ads and swipe past. Never searches, comments, follows or opens anything: what
    /// a new account mustn't do in its first days, and what a person does better by hand.
    pub fn scroll_for_you(&mut self, plan: Scroll) -> Result<ScrollReport> {
        let (t, f) = (self.app.timeouts.clone(), self.app.feed.clone());
        let mut report = ScrollReport::default();
        (self.say)("opening For You");
        if !self.open_for_you()? {
            report
                .problems
                .push("For You didn't open on a video: check the phone".into());
            return Ok(report);
        }
        let (w, h) = self.ui.screen_size()?;
        let like_at = (
            (f64::from(w) * f.like_spot[0]) as i32,
            (f64::from(h) * f.like_spot[1]) as i32,
        );
        let mean = |r: [u64; 2]| (r[0] + r[1]) as f64 / 2.0;
        let average_ms =
            (mean(f.watch) * (1.0 - f.long_share) + mean(f.long_watch) * f.long_share).max(1.0);
        let total = Duration::from_secs_f64((plan.minutes * 60.0).max(0.0));
        let start = Instant::now();
        let mut rng = rand::rng();
        let mut lost = 0;
        while start.elapsed() < total {
            self.cancel.check()?;
            let skip = !self.ui.find_all(&sel(&f.skip), None)?.is_empty();
            if !skip && self.find1(&f.video, t.video)?.is_none() {
                // a stray tap opened something: back to the feed, twice at most
                lost += 1;
                if lost > 2 {
                    report
                        .problems
                        .push("the feed went away and didn't come back: check the phone".into());
                    break;
                }
                (self.say)("not on For You any more: going back to it");
                self.back()?;
                if !self.open_for_you()? {
                    report
                        .problems
                        .push("For You didn't open again: check the phone".into());
                    break;
                }
                continue;
            }
            lost = 0;
            let left = total.saturating_sub(start.elapsed());
            let ms = if skip {
                rng.random_range(f.glance[0].min(f.glance[1])..=f.glance[1])
            } else if rng.random_bool(f.long_share.clamp(0.0, 1.0)) {
                rng.random_range(f.long_watch[0].min(f.long_watch[1])..=f.long_watch[1])
            } else {
                rng.random_range(f.watch[0].min(f.watch[1])..=f.watch[1])
            };
            let watch = Duration::from_millis(ms).min(left);
            // likes spread over what's left: the chance is what's still to like over the
            // videos still to come
            let to_like = plan.likes.saturating_sub(report.liked);
            let to_come = (left.as_millis() as f64 / average_ms).max(1.0);
            let like =
                !skip && to_like > 0 && rng.random_bool((f64::from(to_like) / to_come).min(1.0));
            if like {
                self.wait(watch / 2)?;
                self.double_tap_at(like_at.0, like_at.1)?;
                report.liked += 1;
                self.wait(watch / 2)?;
            } else {
                self.wait(watch)?;
            }
            if skip {
                report.skipped += 1;
            } else {
                report.watched += 1;
            }
            if start.elapsed() >= total {
                break;
            }
            let x = w / 10 + rng.random_range(0..=w / 20);
            let y = h / 4 + rng.random_range(0..=h / 16);
            self.pause();
            self.ui.swipe(
                Rect {
                    x,
                    y,
                    width: w * 7 / 10,
                    height: h / 2,
                },
                Direction::Up,
            )?;
        }
        report.minutes = start.elapsed().as_secs_f64() / 60.0;
        report.notes.push(format!(
            "{:.0} min of For You: {} videos watched, {} liked, {} LIVEs or ads swiped past",
            report.minutes, report.watched, report.liked, report.skipped
        ));
        Ok(report)
    }

    /// The phone TikTok runs on.
    pub fn device(&self) -> &D {
        self.dev
    }

    /// The screen's elements as XML, for fixing a selector.
    pub fn screen_xml(&mut self) -> Result<String> {
        self.ui.source()
    }

    /// [`Self::screen_xml`] with what lies over TikTok (a banner, a menu): windows of their own,
    /// and often why a step didn't find what it looked for.
    pub fn everything_xml(&mut self) -> Result<String> {
        self.ui.all_windows(true)?;
        let xml = self.ui.source();
        self.ui.all_windows(false)?;
        xml
    }
}

/// The "@handle" of the Profile tab's label. TikTok draws icons inside the label (read as
/// U+FFFC, the object replacement character), so only what can be part of a handle is kept.
/// `text` with each of its lines broken between words to at most `max` characters.
fn wrapped(text: &str, max: usize) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        for word in line.split_whitespace() {
            if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max {
                out.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        out.push(cur);
    }
    out.join("\n")
}

/// A string as an XPath literal, whatever quotes it holds.
fn xpath_literal(s: &str) -> String {
    if !s.contains('\'') {
        format!("'{s}'")
    } else if !s.contains('"') {
        format!("\"{s}\"")
    } else {
        let parts: Vec<String> = s.split('\'').map(|p| format!("'{p}'")).collect();
        format!("concat({})", parts.join(", \"'\", "))
    }
}

fn label_handle(raw: &str) -> String {
    let s = raw.trim_start();
    let (at, rest) = s.strip_prefix('@').map_or(("", s), |r| ("@", r));
    let handle: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_')
        .collect();
    format!("{at}{handle}")
}

/// A setting as `settings get` prints it; unset ("null") is empty.
fn setting(out: &str) -> String {
    let v = out.trim();
    if v == "null" {
        String::new()
    } else {
        v.to_owned()
    }
}

/// Where a finger scrolls a screen up: its middle half.
fn scroll_area(w: i32, h: i32) -> Rect {
    Rect {
        x: w / 10,
        y: h / 4,
        width: w * 8 / 10,
        height: h / 2,
    }
}

#[cfg(test)]
mod label_tests {
    #[test]
    fn words_on_the_video_break_into_short_lines() {
        assert_eq!(
            super::wrapped(
                "Modeling in Roblox is hard 😞\n(so i use claude + forgegui mcp)",
                20
            ),
            "Modeling in Roblox\nis hard 😞\n(so i use claude +\nforgegui mcp)"
        );
        assert_eq!(super::wrapped("One prompt.", 20), "One prompt.");
    }

    #[test]
    fn the_label_keeps_only_the_handle() {
        assert_eq!(super::label_handle("@gta6moments\u{fffc}"), "@gta6moments");
        assert_eq!(
            super::label_handle(" @gta6.moments_ \u{fffc} "),
            "@gta6.moments_"
        );
        assert_eq!(super::label_handle("@nightclips"), "@nightclips");
    }
}
