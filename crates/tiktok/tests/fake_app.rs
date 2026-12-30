//! The TikTok flow against a pretend TikTok: a few screens that answer the built-in selectors
//! the way the real app does, so the flow's logic is checked without a phone.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use hive_core::{
    Device, Direction, ElementId, Error, Handle, Media, Post, Rect, Result, Selector, Serial, Ui,
    Visibility, keycode,
};
use hive_tiktok::{App, PostAction, ProfileChange, Scroll, TikTok, Which};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Switcher,
    Camera,
    Picker,
    Editor,
    Posting,
    EditProfile,
    // "Edit profile"'s own screens: the bio's box, and the photo's Crop
    BioEdit,
    Crop,
    Done,
    // signing in another account
    WelcomeBack,
    LogIn,
    PhoneTab,
    EmailTab,
    Code,
    Player,
    // a video's "Video analysis": drawn, nothing in its XML
    Analysis,
    // "Edit profile"'s Name or Username screen
    Field,
    // the Home tab: the feeds, "For You" among them
    Feed,
}

/// The Share sheet's last row, as TikTok 47 lists it on one's own video; six show at a time.
const SHEET_ROW: [&str; 16] = [
    "Analytics",
    "Download",
    "Increase views",
    "Cast",
    "Pin",
    "Create group",
    "Create sticker",
    "Playback speed",
    "Edit post",
    "Privacy settings",
    "Set as wallpaper",
    "Share as GIF",
    "Ad settings",
    "Delete",
    "Manage keywords",
    "Add to Story",
];
const SHOWN: usize = 6;

struct FakeTikTok {
    /// The analysis's tab shown: 0 overview, 1 viewers, 2 engagement.
    tab: u8,
    /// Shared with the device: a screen reader was on a moment.
    revealed: Rc<Cell<bool>>,
    reconnects: u32,
    screen: Screen,
    current: String,
    accounts: Vec<String>,
    gallery: usize,
    picked: Vec<usize>,
    caption: String,
    title: String,
    visibility: String,
    sheet: bool,
    posted: bool,
    /// A popup over the post screen, closed with "Not now".
    popup: bool,
    /// TikTok asking what to do with a post left half made: "Save draft" or "Discard".
    draft_prompt: bool,
    /// Post asks "Post to everyone?" first, with Confirm and Cancel; the dialog showing.
    post_confirm: bool,
    confirm_dialog: bool,
    drafts: u32,
    discarded: bool,
    /// The hashtag suggestions TikTok lists while the description ends on a #tag.
    suggestions: bool,
    /// Some TikTok versions keep the suggestions open after a space too, until Back.
    sticky_suggestions: bool,
    /// The suggestions cover the middle of the post screen only, not Post.
    low_suggestions: bool,
    /// Post doesn't show again once the description is typed (the screen still settling)…
    post_slow: bool,
    /// …until a Back, which on the post screen goes back to the editor, as on a real phone.
    post_hidden: bool,
    /// How many more reads of the profile label give a made-up "@user…" handle.
    placeholder: usize,
    /// How many reads go wrong after each switch.
    placeholder_after_switch: usize,
    /// Whether "Edit profile" shows the account's own handle.
    edit_profile: bool,
    /// TikTok 47's pencil, top left, in place of the "Edit profile" button.
    pencil: bool,
    switches: usize,
    /// How many more times the switcher opens without listing the accounts (a pop-up over it).
    sheet_empty: usize,
    /// The sound TikTok puts on the video by itself, until its ✕ is tapped.
    auto_sound: Option<String>,
    sheet_hidden: bool,
    /// "Welcome back" to an account signed in before, after "Add account".
    remembered: bool,
    email: String,
    /// The code TikTok mails, and the account it signs in to.
    mailed: (String, String),
    /// "Your avatar, your style" over a new account's profile.
    avatar_sheet: bool,
    /// The account's videos, newest first: caption and views; which one the player shows.
    videos: Vec<(String, u64)>,
    playing: usize,
    /// The profile: its bio, what the bio's box holds, "Save bio?" showing, the newest
    /// picture of the gallery set as the photo.
    bio: String,
    bio_typed: Option<String>,
    bio_dialog: bool,
    photo_sheet: bool,
    /// The picker opened for the profile's photo (its Next goes to Crop).
    avatar: bool,
    story_ticked: bool,
    photo: Option<usize>,
    to_story: bool,
    /// "Edit profile" opens on an old bio for that many reads, then shows the real one.
    stale_bio: Option<(String, usize)>,
    /// The name above the "@handle"; Name's or Username's screen open, what its box holds, and
    /// Save's "Set nickname?" showing.
    name: String,
    field: Option<&'static str>,
    field_typed: Option<String>,
    field_confirm: bool,
    /// The username changed less than 30 days ago; usernames someone else has.
    username_locked: bool,
    taken: Vec<String>,
    /// The video's Share sheet and how far its last row is scrolled; "Privacy settings" and
    /// the delete question showing.
    share_sheet: bool,
    row_offset: usize,
    drags: usize,
    privacy_open: bool,
    delete_dialog: bool,
    /// The video in the player just set to "Only you": it leaves the Videos tab once the player
    /// closes. The videos made private, deleted, and set to friends (by caption).
    made_private: Option<usize>,
    private_videos: Vec<(String, u64)>,
    deleted: Vec<String>,
    friends: Vec<String>,
    /// The video whose long press menu shows over the grid; older apps' menus lack "Make private".
    long_menu: Option<usize>,
    no_make_private: bool,
    /// Finding looks in every window: the long press menu is a window of its own.
    all_windows: bool,
    /// The editor's Text tool open, what its box holds, its look (shared with the device), and
    /// the words put on the video.
    text_open: bool,
    text_typed: String,
    look: Rc<Cell<u8>>,
    /// The blocks of words on the video, where they sit: TikTok drops each in the middle.
    overlays: Vec<(String, Rect)>,
    no_text_tool: bool,
    /// "For You": what each video is ("video", "live", "ad"), the one showing, whether the
    /// For You tab was opened, the videos liked; after a swipe onto `stray_at`, TikTok shows a
    /// profile instead (a tap gone astray).
    feed: Vec<&'static str>,
    feed_at: usize,
    on_for_you: bool,
    liked: Vec<usize>,
    stray_at: Option<usize>,
    /// How many reads of the profile label fail, the profile redrawn under them.
    stale_labels: usize,
    /// A pop-up over the tabs that a Back alone closes, however often TikTok restarts.
    covered: bool,
    /// The editor is stuck without its Next until TikTok is stopped (a count shared with the
    /// device).
    stuck_editor: bool,
    /// The profile is drawn without its handle until TikTok is stopped.
    blank_profile: bool,
    /// "Continue editing this post?" over the profile's handle, a window of its own.
    banner: bool,
    /// The picker's Next doesn't count the picks, and the camera's small one is behind it.
    plain_next: bool,
    stops: Rc<Cell<u32>>,
}

impl FakeTikTok {
    fn new(current: &str, accounts: &[&str]) -> Self {
        Self {
            tab: 0,
            revealed: Rc::new(Cell::new(false)),
            reconnects: 0,
            screen: Screen::Home,
            current: current.into(),
            accounts: accounts.iter().map(|s| s.to_string()).collect(),
            gallery: 7,
            picked: vec![],
            caption: String::new(),
            title: String::new(),
            visibility: "Everyone".into(),
            sheet: false,
            posted: false,
            popup: false,
            draft_prompt: false,
            post_confirm: false,
            confirm_dialog: false,
            drafts: 0,
            discarded: false,
            suggestions: false,
            sticky_suggestions: false,
            low_suggestions: false,
            post_slow: false,
            post_hidden: false,
            placeholder: 0,
            placeholder_after_switch: 0,
            edit_profile: false,
            pencil: false,
            switches: 0,
            sheet_empty: 0,
            auto_sound: None,
            sheet_hidden: false,
            remembered: false,
            email: String::new(),
            mailed: ("482913".into(), "newstreamer".into()),
            avatar_sheet: false,
            videos: vec![],
            playing: 0,
            bio: String::new(),
            bio_typed: None,
            bio_dialog: false,
            photo_sheet: false,
            avatar: false,
            story_ticked: false,
            photo: None,
            to_story: false,
            stale_bio: None,
            name: "Alex".into(),
            field: None,
            field_typed: None,
            field_confirm: false,
            username_locked: false,
            taken: vec![],
            share_sheet: false,
            row_offset: 0,
            drags: 0,
            privacy_open: false,
            delete_dialog: false,
            made_private: None,
            private_videos: vec![],
            deleted: vec![],
            friends: vec![],
            long_menu: None,
            no_make_private: false,
            all_windows: false,
            text_open: false,
            text_typed: String::new(),
            look: Rc::new(Cell::new(1)),
            overlays: vec![],
            no_text_tool: false,
            feed: vec!["video", "video", "live", "video", "ad", "video"],
            feed_at: 0,
            on_for_you: false,
            liked: vec![],
            stray_at: None,
            stale_labels: 0,
            covered: false,
            stuck_editor: false,
            blank_profile: false,
            banner: false,
            plain_next: false,
            stops: Rc::new(Cell::new(0)),
        }
    }

    /// Who can view the video in the player, as its "Privacy settings" ticks it.
    fn playing_visibility(&self) -> &'static str {
        if self.made_private == Some(self.playing) {
            "Only you"
        } else if self
            .videos
            .get(self.playing)
            .is_some_and(|(c, _)| self.friends.contains(c))
        {
            "Friends"
        } else {
            "Everyone"
        }
    }

    fn visibility_line(name: &str) -> Rect {
        let y = match name {
            "Everyone" => 1280,
            "Friends" => 1418,
            _ => 1610,
        };
        Rect {
            x: 150,
            y,
            width: 600,
            height: 62,
        }
    }

    fn shown_items(&self) -> &[&'static str] {
        &SHEET_ROW[self.row_offset..self.row_offset + SHOWN]
    }

    /// Out of the player: a video set to "Only you" leaves the Videos tab.
    fn leave_player(&mut self) {
        if let Some(i) = self.made_private.take() {
            let v = self.videos.remove(i);
            self.private_videos.push(v);
        }
        self.screen = Screen::Home;
    }

    fn cell(i: usize) -> Rect {
        Rect {
            x: (i % 3) as i32 * 360,
            y: 300 + (i / 3) as i32 * 360,
            width: 360,
            height: 360,
        }
    }

    fn circle(i: usize) -> Rect {
        let c = Self::cell(i);
        Rect {
            x: c.x + 300,
            y: c.y + 10,
            width: 50,
            height: 50,
        }
    }
}

fn ids(v: &[&str]) -> Vec<ElementId> {
    v.iter().map(|s| ElementId(s.to_string())).collect()
}

impl Ui for FakeTikTok {
    fn find_all(
        &mut self,
        selector: &Selector,
        within: Option<&ElementId>,
    ) -> Result<Vec<ElementId>> {
        use Screen::*;
        let s = match selector {
            Selector::XPath(x) if x.contains("starts-with(@text") => {
                if self.screen != Screen::Editor || self.text_open {
                    return Ok(vec![]);
                }
                return Ok(self
                    .overlays
                    .iter()
                    .position(|(o, _)| {
                        x.contains(&format!("'{}'", o.lines().next().unwrap_or_default()))
                    })
                    .map(|i| vec![ElementId(format!("overlay:{i}"))])
                    .unwrap_or_default());
            }
            Selector::XPath(x) if x.contains("Save draft") => {
                return Ok(if self.banner && self.all_windows {
                    ids(&["banner_keep"])
                } else {
                    vec![]
                });
            }
            Selector::XPath(x) if x.contains("Make private") => {
                return Ok(
                    if self.long_menu.is_some() && !self.no_make_private && self.all_windows {
                        ids(&["make_private"])
                    } else {
                        vec![]
                    },
                );
            }
            Selector::XPath(_) => {
                return Ok(match (within.map(|e| e.0.as_str()), self.screen) {
                    (Some("grid"), Picker) => (0..self.gallery)
                        .map(|i| ElementId(format!("cell:{i}")))
                        .collect(),
                    _ => vec![],
                });
            }
            Selector::UiAutomator(s) => s.as_str(),
        };
        if self.covered {
            return Ok(vec![]);
        }
        if self.banner && s.contains("textStartsWith(\"@\")") {
            return Ok(vec![]);
        }
        if self.blank_profile && self.stops.get() == 0 && s.contains("textStartsWith(\"@\")") {
            return Ok(vec![]);
        }
        if self.stuck_editor && self.stops.get() > 0 {
            // restarted: TikTok opens on its home screen, the half-made post gone
            self.stuck_editor = false;
            self.screen = Screen::Home;
            self.picked.clear();
        }
        if within.is_some_and(|w| w.0 == "grid") && s.contains("android.widget.Button") {
            return Ok((0..self.gallery)
                .map(|i| ElementId(format!("circle:{i}")))
                .collect());
        }
        if self.stuck_editor && self.screen == Screen::Editor && s.contains("Next") {
            return Ok(vec![]);
        }
        if self.text_open {
            return Ok(if s.contains("EditText") {
                ids(&["text_box"])
            } else if s.contains("description(\"Text\").clickable(false)") {
                ids(&["text_style"])
            } else if s.contains("text(\"Done\")") {
                ids(&["text_done"])
            } else {
                vec![]
            });
        }
        if self.delete_dialog {
            return Ok(if s.contains("Restore post within") {
                ids(&["del_q"])
            } else if s.contains("text(\"Delete\").focusable(false)") {
                ids(&["del_yes"])
            } else if s.contains("description(\"Close\")") {
                ids(&["del_no"])
            } else {
                vec![]
            });
        }
        if self.field_confirm {
            return Ok(if s.contains("text(\"Confirm\")") {
                ids(&["field_confirm"])
            } else {
                vec![]
            });
        }
        if self.privacy_open {
            return Ok(if s.contains("Who can view this post") {
                ids(&["priv_sheet"])
            } else if s.contains("RadioButton") && s.contains("checked(true)") {
                ids(&["radio"])
            } else if s.contains("description(\"Close\")") {
                ids(&["priv_close"])
            } else if let Some(n) = ["Everyone", "Friends", "Only you"]
                .into_iter()
                .find(|n| s.contains(&format!("text(\"{n}\")")))
            {
                vec![ElementId(format!("pv:{n}"))]
            } else {
                vec![]
            });
        }
        if self.long_menu.is_some() {
            return Ok(
                if s.contains("text(\"Make private\")") && !self.no_make_private && self.all_windows
                {
                    ids(&["make_private"])
                } else {
                    vec![]
                },
            );
        }
        if self.share_sheet {
            return Ok(self
                .shown_items()
                .iter()
                .find(|i| s.contains(&format!("description(\"{i}\")")))
                .map(|i| vec![ElementId(format!("item:{i}"))])
                .unwrap_or_default());
        }
        if self.draft_prompt {
            return Ok(if s.contains("save (as |to )?drafts?") {
                ids(&["save_draft"])
            } else if s.contains("Discard") {
                ids(&["discard"])
            } else {
                vec![]
            });
        }
        if self.confirm_dialog {
            // a dialog: what's under it isn't in the hierarchy
            return Ok(if s.contains("everyone|public") {
                ids(&["confirm_question"])
            } else if s.contains("(confirm|") {
                ids(&["confirm"])
            } else {
                vec![]
            });
        }
        if self.popup {
            return Ok(if s.contains("not now") {
                ids(&["not_now"])
            } else {
                vec![]
            });
        }
        if self.bio_dialog {
            return Ok(if s.contains("textStartsWith(\"Don\")") {
                ids(&["bio_discard"])
            } else if s.contains("text(\"Save\")") {
                ids(&["bio_save"])
            } else {
                vec![]
            });
        }
        if self.photo_sheet {
            return Ok(if s.contains("description(\"Upload photo\")") {
                ids(&["upload_photo"])
            } else {
                vec![]
            });
        }
        if self.avatar_sheet {
            return Ok(if s.contains("Your avatar, your style") {
                ids(&["avatar_sheet"])
            } else {
                vec![]
            });
        }
        let covered = self.screen == Posting && self.suggestions;
        // a list over the middle only: Post still shows, who can view the post doesn't
        if covered && self.low_suggestions && s.contains("text(\"Post\")") {
            return Ok(ids(&["post"]));
        }
        if self.screen == Posting && self.post_hidden && s.contains("text(\"Post\")") {
            return Ok(vec![]);
        }
        let found = match self.screen {
            _ if covered
                && !s.contains("Writing a long description")
                && !s.contains("index(0)") =>
            {
                vec![]
            }
            Home | Feed if s.contains("description(\"Home\")") => ids(&["tab_home"]),
            Feed if s.contains("description(\"Profile\")") => ids(&["tab_profile"]),
            Feed if s.contains("text(\"For You\")") => ids(&["for_you"]),
            Feed if s.contains("Search") => panic!("a new account never searches"),
            Feed if self.on_for_you
                && s.contains("descriptionStartsWith(\"Like video.\")")
                && self.feed[self.feed_at] != "live" =>
            {
                ids(&["like_button"])
            }
            Feed if self.on_for_you
                && s.contains("sponsored")
                && self.feed[self.feed_at] != "video" =>
            {
                ids(&["not_a_video"])
            }
            Home if s.contains("description(\"Profile\")") => ids(&["tab_profile"]),
            Home if self.edit_profile && s.contains("text(\"Edit profile\")") => ids(&["edit"]),
            // TikTok 47: a pencil top left, and the grid's pictures, focusable too
            Home if self.pencil && s.contains("ImageView") && s.contains("focusable(true)") => {
                ids(&["tile_picture", "pencil"])
            }
            EditProfile if s.contains("text(\"Username\")") => ids(&["username_row"]),
            EditProfile if s.contains("text(\"Name\")") => ids(&["name_row"]),
            EditProfile if s.contains("text(\"Bio\")") => ids(&["bio_row"]),
            EditProfile if s.contains("text(\"Change photo\")") => ids(&["change_photo"]),
            EditProfile if s.contains("android.widget.TextView") => ids(&[
                "name_row",
                "name_val",
                "username_row",
                "username_val",
                "bio_row",
                "bio_val",
            ]),
            Field if s.contains("EditText") => ids(&["field_box"]),
            Field if s.contains("text(\"Save\")") => ids(&["field_save"]),
            Field if s.contains("text(\"Cancel\")") => ids(&["field_cancel"]),
            Field
                if s.contains("change it again after")
                    && self.username_locked
                    && self.field == Some("username") =>
            {
                ids(&["locked"])
            }
            Player if s.contains("descriptionStartsWith(\"Share video\")") => ids(&["share"]),
            BioEdit if s.contains("EditText") => ids(&["bio_field"]),
            BioEdit if s.contains("text(\"Save\")") => ids(&["bio_save"]),
            BioEdit if s.contains("text(\"Cancel\")") => ids(&["bio_cancel"]),
            Crop if s.contains("text(\"Crop\")") => ids(&["crop"]),
            Crop if s.contains("checked(true)") && self.story_ticked => ids(&["story_box"]),
            Crop if s.contains("text(\"Save\")") => ids(&["crop_save"]),
            Crop if s.contains("text(\"Cancel\")") => ids(&["crop_cancel"]),
            Home if s.contains("tv_play_count") => (0..self.videos.len())
                .map(|i| ElementId(format!("tile:{i}")))
                .collect(),
            // a video a few hours old has no analysis yet
            Player if s.contains("text(\"More insights\")") && self.playing != 1 => {
                ids(&["more_insights"])
            }
            Player if s.contains("tv_insights_more_data") => ids(&["insights"]),
            Home if s.contains("textStartsWith(\"@\")") => ids(&["label"]),
            Home if s.contains("clickable(true)") && s.contains("Button") => ids(&["name_btn"]),
            Home if s.contains("description(\"Create\")") => ids(&["create"]),
            Switcher if s.contains("Switch account") => ids(&["sheet"]),
            Switcher if s.contains("description(\"Add account\")") => ids(&["add_account"]),
            WelcomeBack if s.contains("Add another account") => ids(&["another"]),
            LogIn if s.contains("Use phone / email / username") => ids(&["phone_email"]),
            PhoneTab | EmailTab if s.contains("description(\"Email / Username\")") => {
                ids(&["email_tab"])
            }
            EmailTab if s.contains("android.widget.EditText") => ids(&["email_field"]),
            EmailTab if s.contains("text(\"Continue\")") => ids(&["continue"]),
            Code if s.contains("text(\"Verify email\")") => ids(&["verify"]),
            Code if s.contains("android.widget.EditText") => ids(&["code_field"]),
            Switcher if s.contains("descriptionMatches") && self.sheet_hidden => vec![],
            Switcher if s.contains("descriptionMatches") => self
                .accounts
                .iter()
                .filter(|a| s.contains(&a.replace('.', "[.]")))
                .map(|a| ElementId(format!("choice:{a}")))
                .collect(),
            Camera if s.contains("upload_hot_area") => ids(&["gallery"]),
            Picker if s.contains("text(\"Videos\")") || s.contains("text(\"Photos\")") => {
                ids(&["tab"])
            }
            Picker if s.contains("GridView") => ids(&["grid"]),
            Picker if s.contains("Next (") && !self.plain_next && !self.picked.is_empty() => {
                ids(&["next_picker"])
            }
            Picker if s.contains("text(\"Next\")") && self.plain_next => {
                if self.picked.is_empty() {
                    ids(&["next_camera"])
                } else {
                    ids(&["next_camera", "next_picker"])
                }
            }
            Editor if s.contains("description(\"Text\").clickable(true)") && !self.no_text_tool => {
                ids(&["text_tool"])
            }
            Editor if s.contains("tv_top_text") => ids(&["pill"]),
            Editor if s.contains("description(\"Close\")") => {
                // the editor's own close, top left, and the sound's ✕ beside the pill
                let mut found = ids(&["editor_close"]);
                if self.auto_sound.is_some() {
                    found.extend(ids(&["sound_x"]));
                }
                found
            }
            Editor if s.contains("text(\"Next\")") => ids(&["editor_next"]),
            Posting if s.contains("text(\"Post\")") => ids(&["post"]),
            Posting if s.contains("Add a catchy title") => ids(&["title"]),
            Posting if s.contains("Writing a long description") => ids(&["caption"]),
            Posting if s.contains("can view this post\")") && s.contains("textMatches") => {
                ids(&["vis_row"])
            }
            Posting if self.sheet && s.contains("Who can view this post") => ids(&["vis_sheet"]),
            Posting if self.sheet && s.contains("text(\"Friends\")") => ids(&["vis:Friends"]),
            _ if s.contains("index(0)") => ids(&["root"]),
            _ => vec![],
        };
        Ok(found)
    }

    fn text(&mut self, el: &ElementId) -> Result<String> {
        if el.0 == "label" && self.stale_labels > 0 {
            self.stale_labels -= 1;
            return Err(Error::Ui("stale element reference".into()));
        }
        Ok(match el.0.as_str() {
            // TikTok 47 draws an icon at the end of the label, read as U+FFFC
            "label" if self.placeholder > 0 => {
                self.placeholder -= 1;
                "@user7395027716\u{fffc}".into()
            }
            "label" => format!("@{}\u{fffc}", self.current),
            "username_row" => "Username".into(),
            "username_val" => self.current.clone(),
            "name_row" => "Name".into(),
            "name_val" => self.name.clone(),
            "locked" => "Your username can be changed once every 30 days. You can change it again after December 29, 2026.".into(),
            "del_q" => "Restore post within 30 days from Manage posts in Settings.".into(),
            "bio_row" => "Bio".into(),
            "bio_val" if self.stale_bio.as_ref().is_some_and(|(_, n)| *n > 0) => {
                let (old, n) = self.stale_bio.as_mut().unwrap();
                *n -= 1;
                old.clone()
            }
            "bio_val" if self.bio.is_empty() => {
                "Write a short description about who you are or what you do".into()
            }
            "bio_val" => self.bio.clone(),
            "name_btn" => "Alex ▾".into(),
            "next_picker" => format!("Next ({})", self.picked.len()),
            "pill" => self
                .auto_sound
                .clone()
                .unwrap_or_else(|| "Add sound".into()),
            // the grid writes big counts short
            c if c.starts_with("tile:") => {
                let v = self.videos[c[5..].parse::<usize>().unwrap()].1;
                if v >= 10_000 {
                    format!("{}K", v / 1000)
                } else {
                    v.to_string()
                }
            }
            "vis_row" => format!("{} can view this post", self.visibility),
            c if c.starts_with("circle:") => {
                let i: usize = c[7..].parse().unwrap();
                self.picked
                    .iter()
                    .position(|p| *p == i)
                    .map(|n| (n + 1).to_string())
                    .unwrap_or_default()
            }
            _ => String::new(),
        })
    }

    fn rect(&mut self, el: &ElementId) -> Result<Rect> {
        Ok(match el.0.as_str() {
            "for_you" => Rect {
                x: 705,
                y: 80,
                width: 196,
                height: 174,
            },
            "label" => Rect {
                x: 100,
                y: 500,
                width: 300,
                height: 40,
            },
            "name_btn" => Rect {
                x: 100,
                y: 440,
                width: 300,
                height: 50,
            },
            "next_camera" => Rect {
                x: 800,
                y: 2100,
                width: 200,
                height: 90,
            },
            "next_picker" => Rect {
                x: 36,
                y: 2088,
                width: 1008,
                height: 132,
            },
            "grid" => Rect {
                x: 0,
                y: 300,
                width: 1080,
                height: 1800,
            },
            "username_row" => Rect {
                x: 40,
                y: 800,
                width: 300,
                height: 60,
            },
            "username_val" => Rect {
                x: 500,
                y: 810,
                width: 400,
                height: 40,
            },
            "name_val" => Rect {
                x: 500,
                y: 700,
                width: 400,
                height: 40,
            },
            "name_row" => Rect {
                x: 40,
                y: 690,
                width: 300,
                height: 60,
            },
            // the value's box starts where the word's ends, as on TikTok 47
            "bio_row" => Rect {
                x: 84,
                y: 1364,
                width: 330,
                height: 96,
            },
            "bio_val" => Rect {
                x: 414,
                y: 1364,
                width: 534,
                height: 276,
            },
            "pencil" => Rect {
                x: 24,
                y: 104,
                width: 102,
                height: 108,
            },
            "tile_picture" => Self::cell(3),
            c if c.starts_with("overlay:") => self.overlays[c[8..].parse::<usize>().unwrap()].1,
            "text_style" => Rect {
                x: 540,
                y: 180,
                width: 108,
                height: 108,
            },
            c if c.starts_with("pv:") => Self::visibility_line(&c[3..]),
            "radio" => {
                let line = Self::visibility_line(self.playing_visibility());
                Rect {
                    x: 936,
                    y: line.y,
                    width: 72,
                    height: 62,
                }
            }
            "pill" => Rect {
                x: 337,
                y: 192,
                width: 384,
                height: 132,
            },
            "sound_x" => Rect {
                x: 727,
                y: 192,
                width: 111,
                height: 132,
            },
            c if c.starts_with("cell:") => Self::cell(c[5..].parse().unwrap()),
            // the grid, newest first, under the profile's header
            c if c.starts_with("tile:") => Self::cell(c[5..].parse::<usize>().unwrap() + 3),
            c if c.starts_with("circle:") => Self::circle(c[7..].parse().unwrap()),
            _ => Rect {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
        })
    }

    fn click(&mut self, el: &ElementId) -> Result<()> {
        use Screen::*;
        match el.0.as_str() {
            "tab_home" => {
                self.screen = Feed;
                self.on_for_you = false;
            }
            "tab_profile" if self.screen == Feed => self.screen = Home,
            "like_button" => panic!("liking with the button could take a like back"),
            "sound_x" => self.auto_sound = None,
            "text_tool" => {
                self.text_open = true;
                self.text_typed.clear();
            }
            "text_style" => self.look.set((self.look.get() + 1) % 4),
            "text_done" => {
                let lines = self.text_typed.lines().count().max(1) as i32;
                self.overlays.push((
                    self.text_typed.clone(),
                    Rect {
                        x: 100,
                        y: 1000,
                        width: 880,
                        height: 100 * lines,
                    },
                ));
                self.text_open = false;
            }
            "editor_close" => panic!("the editor's own close leaves the post"),
            "name_btn" => {
                self.screen = Switcher;
                self.sheet_hidden = self.sheet_empty > 0;
                self.sheet_empty = self.sheet_empty.saturating_sub(1);
            }
            "more_insights" => {
                self.screen = Analysis;
                self.tab = 0;
            }
            c if c.starts_with("tile:") => {
                self.playing = c[5..].parse().unwrap();
                self.screen = Player;
            }
            "add_account" => self.screen = if self.remembered { WelcomeBack } else { LogIn },
            "another" => self.screen = LogIn,
            "phone_email" => self.screen = PhoneTab,
            "email_tab" => self.screen = EmailTab,
            "continue" if self.email.contains('@') => self.screen = Code,
            c if c.starts_with("choice:") => {
                self.current = c[7..].into();
                self.screen = Home;
                self.switches += 1;
                self.placeholder = self.placeholder_after_switch;
            }
            "not_now" => self.popup = false,
            "save_draft" => {
                self.draft_prompt = false;
                self.drafts += 1;
            }
            "discard" => {
                self.draft_prompt = false;
                self.discarded = true;
            }
            "edit" | "pencil" => self.screen = EditProfile,
            "name_row" | "username_row" => {
                self.field = Some(if el.0 == "name_row" {
                    "name"
                } else {
                    "username"
                });
                self.field_typed = None;
                self.screen = Field;
            }
            "field_cancel" => {
                self.field_typed = None;
                self.screen = EditProfile;
            }
            // a username someone has: TikTok says so and Save does nothing
            "field_save"
                if self.field == Some("username")
                    && self
                        .field_typed
                        .as_ref()
                        .is_some_and(|t| self.taken.contains(t)) => {}
            "field_save" if self.field_typed.is_some() => self.field_confirm = true,
            "field_confirm" => {
                let typed = self.field_typed.take().unwrap_or_default();
                if self.field == Some("name") {
                    self.name = typed;
                } else {
                    for a in self.accounts.iter_mut().filter(|a| **a == self.current) {
                        *a = typed.clone();
                    }
                    self.current = typed;
                }
                self.field_confirm = false;
                self.screen = EditProfile;
            }
            "share" => {
                self.share_sheet = true;
                self.row_offset = 0;
            }
            "item:Privacy settings" => {
                self.share_sheet = false;
                self.privacy_open = true;
            }
            "item:Delete" => {
                self.share_sheet = false;
                self.delete_dialog = true;
            }
            c if c.starts_with("item:") => panic!("tapped {c} in the Share sheet"),
            "pv:Only you" => self.made_private = Some(self.playing),
            "banner_keep" => self.banner = false,
            "make_private" => {
                let i = self.long_menu.take().unwrap();
                let v = self.videos.remove(i);
                self.private_videos.push(v);
            }
            "pv:Friends" => {
                let c = self.videos[self.playing].0.clone();
                self.friends.push(c);
            }
            "pv:Everyone" => {
                let c = self.videos[self.playing].0.clone();
                self.friends.retain(|f| *f != c);
            }
            "priv_close" => self.privacy_open = false,
            "del_no" => self.delete_dialog = false,
            "del_yes" => {
                self.delete_dialog = false;
                let (c, _) = self.videos.remove(self.playing);
                self.deleted.push(c);
                if self.videos.is_empty() {
                    self.screen = Home;
                } else {
                    self.playing = self.playing.min(self.videos.len() - 1);
                }
            }
            "bio_row" => {
                self.screen = BioEdit;
                self.bio_typed = None;
            }
            "bio_save" => {
                if let Some(t) = self.bio_typed.take() {
                    self.bio = t;
                }
                self.bio_dialog = false;
                self.screen = EditProfile;
            }
            "bio_cancel" if self.bio_typed.is_some() => self.bio_dialog = true,
            "bio_cancel" => self.screen = EditProfile,
            "bio_discard" => {
                self.bio_dialog = false;
                self.bio_typed = None;
                self.screen = EditProfile;
            }
            "change_photo" => self.photo_sheet = true,
            "upload_photo" => {
                self.photo_sheet = false;
                self.avatar = true;
                self.picked.clear();
                self.screen = Picker;
            }
            "next_picker" if self.avatar => self.screen = Crop,
            "story_box" => self.story_ticked = false,
            "crop_save" => {
                self.photo = self.picked.first().copied();
                self.to_story = self.story_ticked;
                self.avatar = false;
                self.screen = EditProfile;
            }
            // back to the picker, as on a phone
            "crop_cancel" => self.screen = Picker,
            "create" => self.screen = Camera,
            "gallery" => self.screen = Picker,
            "next_picker" => self.screen = Editor,
            "editor_next" => self.screen = Posting,
            "vis_row" => self.sheet = true,
            "vis:Friends" => self.visibility = "Friends".into(),
            "post" if self.post_confirm => self.confirm_dialog = true,
            "post" | "confirm" => {
                self.confirm_dialog = false;
                self.posted = true;
                self.screen = Done;
            }
            _ => {}
        }
        Ok(())
    }

    fn set_text(&mut self, el: &ElementId, text: &str) -> Result<()> {
        match el.0.as_str() {
            "caption" => {
                self.caption = text.into();
                self.post_hidden = std::mem::take(&mut self.post_slow);
                self.suggestions = text
                    .split_whitespace()
                    .last()
                    .is_some_and(|w| w.starts_with('#'))
                    && (self.sticky_suggestions || !text.ends_with(char::is_whitespace));
            }
            "title" => self.title = text.into(),
            "bio_field" => self.bio_typed = Some(text.into()),
            "text_box" => self.text_typed = text.into(),
            "field_box" => self.field_typed = Some(text.into()),
            "email_field" => self.email = text.into(),
            "code_field" if text == self.mailed.0 => {
                let new = self.mailed.1.clone();
                self.accounts.push(new.clone());
                self.current = new;
                self.screen = Screen::Home;
                self.avatar_sheet = true;
            }
            _ => {}
        }
        Ok(())
    }

    fn tap(&mut self, x: i32, y: i32) -> Result<()> {
        if self.screen == Screen::Feed && (705..=901).contains(&x) && (80..=254).contains(&y) {
            self.on_for_you = true;
        }
        if self.screen == Screen::Analysis && (268..=1003).contains(&y) {
            self.tab = if x >= 827 {
                2
            } else if x >= 597 {
                1
            } else {
                self.tab
            };
        }
        if self.screen == Screen::Picker {
            let hit = (0..self.gallery).find(|i| {
                let r = Self::circle(*i);
                r.x <= x && x <= r.right() && r.y <= y && y <= r.bottom()
            });
            if let Some(i) = hit {
                self.picked.push(i);
            }
        }
        Ok(())
    }

    fn double_tap(&mut self, x: i32, y: i32) -> Result<()> {
        assert!(
            self.screen == Screen::Feed && self.on_for_you,
            "a double tap off the feed"
        );
        assert_eq!(
            self.feed[self.feed_at], "video",
            "only ordinary videos are liked"
        );
        assert!(x < 888, "a like lands left of the buttons, not on them");
        self.liked.push(self.feed_at);
        let _ = y;
        Ok(())
    }

    fn pinch(&mut self, area: Rect, percent: f64) -> Result<()> {
        // like TikTok: fingers that start on the tools column at the right do nothing
        if area.x + area.width > 1080 - 160 {
            return Ok(());
        }
        let (ax, ay) = area.center();
        let under =
            |r: &Rect| (r.x..r.x + r.width).contains(&ax) && (r.y..r.y + r.height).contains(&ay);
        if let Some((_, r)) = self.overlays.iter_mut().find(|(_, r)| under(r)) {
            let (cx, cy) = r.center();
            r.width = (f64::from(r.width) * (1.0 - percent)) as i32;
            r.height = (f64::from(r.height) * (1.0 - percent)) as i32;
            r.x = cx - r.width / 2;
            r.y = cy - r.height / 2;
        }
        Ok(())
    }

    fn all_windows(&mut self, on: bool) -> Result<()> {
        self.all_windows = on;
        Ok(())
    }

    fn long_press(&mut self, x: i32, y: i32, _: u32) -> Result<()> {
        if self.screen == Screen::Home {
            self.long_menu = (0..self.videos.len()).find(|i| {
                let r = Self::cell(i + 3);
                r.x <= x && x <= r.right() && r.y <= y && y <= r.bottom()
            });
        }
        Ok(())
    }

    fn drag(&mut self, from: (i32, i32), to: (i32, i32), _: u32) -> Result<()> {
        if self.screen == Screen::Editor
            && let Some((_, r)) = self.overlays.iter_mut().rev().find(|(_, r)| {
                r.x <= from.0 && from.0 <= r.right() && r.y <= from.1 && from.1 <= r.bottom()
            })
        {
            r.y += to.1 - from.1;
            r.x += to.0 - from.0;
        }
        if self.share_sheet {
            self.drags += 1;
            self.row_offset = if from.0 > to.0 {
                (self.row_offset + 3).min(SHEET_ROW.len() - SHOWN)
            } else {
                self.row_offset.saturating_sub(3)
            };
        }
        Ok(())
    }
    fn swipe(&mut self, _: Rect, d: Direction) -> Result<()> {
        if self.screen == Screen::Feed && self.on_for_you && d == Direction::Up {
            self.feed_at = (self.feed_at + 1) % self.feed.len();
            if self.stray_at == Some(self.feed_at) {
                self.stray_at = None;
                self.screen = Screen::Home;
            }
        }
        if self.screen == Screen::Player && d == Direction::Up {
            self.playing = (self.playing + 1).min(self.videos.len().saturating_sub(1));
        }
        Ok(())
    }
    fn key(&mut self, code: u32) -> Result<()> {
        if code == keycode::BACK {
            if self.covered {
                self.covered = false;
            } else if self.long_menu.is_some() {
                self.long_menu = None;
            } else if self.delete_dialog {
                self.delete_dialog = false;
            } else if self.privacy_open {
                self.privacy_open = false;
            } else if self.share_sheet {
                self.share_sheet = false;
            } else if self.screen == Screen::Field {
                self.field_typed = None;
                self.screen = Screen::EditProfile;
            } else if self.screen == Screen::Player {
                self.leave_player();
            } else if self.avatar_sheet {
                self.avatar_sheet = false;
            } else if self.sheet {
                self.sheet = false;
            } else if self.suggestions {
                self.suggestions = false;
            } else if self.screen == Screen::Posting {
                self.screen = Screen::Editor;
                self.post_hidden = false;
            } else if self.screen == Screen::Analysis {
                self.screen = Screen::Player;
            } else if matches!(
                self.screen,
                Screen::EditProfile | Screen::Switcher | Screen::Player
            ) {
                self.screen = Screen::Home;
            } else if self.screen == Screen::Picker && self.avatar {
                self.avatar = false;
                self.screen = Screen::EditProfile;
            }
        }
        Ok(())
    }
    fn screen_size(&mut self) -> Result<(i32, i32)> {
        Ok((1080, 2400))
    }
    fn source(&mut self) -> Result<String> {
        if self.share_sheet {
            // the sheet's two rows: who to send it to, and what to do with it
            let items: String = self
                .shown_items()
                .iter()
                .enumerate()
                .map(|(k, i)| {
                    let x = 24 + k as i32 * 204;
                    format!(
                        r#"<android.widget.Button text="" content-desc="{i}" bounds="[{x},2030][{},2182]"/>"#,
                        x + 198
                    )
                })
                .collect();
            return Ok(format!(
                r#"<hierarchy>
<android.widget.Button text="" content-desc="Copy link" bounds="[24,1730][222,1882]"/>
{items}
</hierarchy>"#
            ));
        }
        if self.screen == Screen::Analysis && self.revealed.get() {
            // the boxes as a real phone declares them, once a screen reader has been on
            let tab = self.tab;
            let (_, views) = &self.videos[self.playing];
            return Ok(match tab {
                0 => format!(
                    r#"<hierarchy>
<X.LynxFlattenUI text="Posted on Dec 9, 2026, 8:08&#8239;PM" bounds="[0,236][1080,914]"/>
<X.UIView text="54.08s" bounds="[420,296][660,617]"/>
<X.FlattenUIText text="Viewers" bounds="[597,946][827,1003]"/>
<X.FlattenUIText text="Engagement" bounds="[827,946][1080,1003]"/>
<X.LynxFlattenUI text="{views}" bounds="[72,1553][528,1781]"/>
<X.FlattenUIText text="Video views" bounds="[110,1582][333,1645]"/>
<X.LynxFlattenUI text="6.7s" bounds="[72,1805][528,2033]"/>
<X.FlattenUIText text="Average watch time" bounds="[110,1834][477,1897]"/>
</hierarchy>"#
                ),
                1 => r#"<hierarchy>
<X.FlattenUIText text="Viewers" bounds="[597,268][827,325]"/>
<X.FlattenUIText text="Engagement" bounds="[827,268][1080,325]"/>
<X.UIView text="97%3%Non-followersFollowers" bounds="[72,1098][1008,1278]"/>
</hierarchy>"#
                    .into(),
                _ => r#"<hierarchy>
<X.LynxFlattenUI text="Most viewers liked this video at 0:29. Check out the moment." bounds="[72,875][1008,1037]"/>
</hierarchy>"#
                    .into(),
            });
        }
        if self.screen != Screen::Player {
            return Ok("<hierarchy/>".into());
        }
        // the bar and buttons as TikTok draws them on a 1080x2400 screen
        let (caption, views) = &self.videos[self.playing];
        let likes = views / 20;
        Ok(format!(
            r#"<hierarchy>
<android.widget.Button text="" content-desc="Like video. {likes} likes" resource-id="com.zhiliaoapp.musically:id/gfl" bounds="[888,1068][1080,1248]"/>
<android.widget.Button text="" content-desc="Read or add comments. Add 1st comments" resource-id="com.zhiliaoapp.musically:id/ex0" bounds="[840,1248][1080,1428]"/>
<android.widget.Button text="" content-desc="Add or remove this video from Favorites." resource-id="" bounds="[888,1428][1080,1608]"/>
<android.widget.TextView text="3" content-desc="" resource-id="com.zhiliaoapp.musically:id/id4" bounds="[888,1562][1080,1588]"/>
<X.08le text="{caption}" content-desc="" resource-id="com.zhiliaoapp.musically:id/desc" bounds="[36,1815][840,1923]"/>
{bar}
</hierarchy>"#,
            bar = if self.playing == 2 {
                // TikTok since 2026-12: no count beside the icon any more
                r#"<android.widget.ImageView text="" content-desc="Play" resource-id="com.zhiliaoapp.musically:id/view_entrance_play_vv_icon" bounds="[48,2152][108,2212]"/>
<android.widget.TextView text="See who viewed your posts" content-desc="" resource-id="com.zhiliaoapp.musically:id/view_entrance_text" bounds="[126,2128][620,2236]"/>
<android.widget.TextView text="More insights" content-desc="" resource-id="com.zhiliaoapp.musically:id/tv_insights_more_data" bounds="[710,2152][1044,2212]"/>"#.to_owned()
            } else if self.playing == 1 {
                // a video a few hours old: "4 views" and "Privacy settings"
                format!(
                    r#"<android.widget.ImageView text="" content-desc="Play" resource-id="com.zhiliaoapp.musically:id/view_entrance_play_vv_icon" bounds="[48,2152][108,2212]"/>
<android.widget.TextView text="{views} views" content-desc="" resource-id="com.zhiliaoapp.musically:id/view_entrance_text" bounds="[126,2155][282,2209]"/>
<android.widget.Button text="Privacy settings" content-desc="" resource-id="com.zhiliaoapp.musically:id/t5n" bounds="[672,2116][1062,2250]"/>"#
                )
            } else {
                format!(
                    r#"<android.widget.ImageView text="" content-desc="Play" resource-id="" bounds="[36,2158][84,2206]"/>
<android.widget.TextView text="{views}" content-desc="" resource-id="com.zhiliaoapp.musically:id/liq" bounds="[99,2154][186,2211]"/>
<android.widget.ImageView text="" content-desc="Share" resource-id="" bounds="[198,2158][246,2206]"/>
<android.widget.TextView text="0" content-desc="" resource-id="com.zhiliaoapp.musically:id/lit" bounds="[261,2154][290,2211]"/>
<android.widget.TextView text="More insights" content-desc="" resource-id="com.zhiliaoapp.musically:id/tv_insights_more_data" bounds="[710,2152][1044,2212]"/>"#
                )
            }
        ))
    }
    fn is_alive(&mut self) -> bool {
        true
    }
    fn reconnect(&mut self) -> Result<()> {
        self.reconnects += 1;
        Ok(())
    }
}

struct FakeDevice {
    serial: Serial,
    calls: RefCell<Vec<String>>,
    /// What `pm list packages` says.
    packages: String,
    /// A screen reader was on a moment: the analysis declares its words from then on.
    revealed: Rc<Cell<bool>>,
    /// The Text tool's look, shared with the pretend app: its style button is white at the
    /// spots hive reads only in the white box look (3).
    look: Rc<Cell<u8>>,
    /// How many times TikTok was stopped, shared with the pretend app.
    stops: Rc<Cell<u32>>,
}

impl Device for FakeDevice {
    fn serial(&self) -> &Serial {
        &self.serial
    }
    fn shell(&self, script: &str) -> Result<String> {
        self.calls.borrow_mut().push(script.into());
        if script.starts_with("am force-stop") {
            self.stops.set(self.stops.get() + 1);
        }
        if script.contains("accessibility_enabled 1") {
            self.revealed.set(true);
        }
        if script.starts_with("screencap | tail") {
            return Ok(if self.look.get() == 3 {
                " 255 255 255 255".into()
            } else {
                "  20  20  20 255".into()
            });
        }
        Ok(if script.contains("input_method") {
            "0".into()
        } else if script.starts_with("pm list packages") {
            self.packages.clone()
        } else if script.starts_with("settings get") {
            "null".into()
        } else {
            String::new()
        })
    }
    fn shell_timeout(&self, script: &str, _: Duration) -> Result<String> {
        self.shell(script)
    }
    fn push(&self, _: &Path, _: &str) -> Result<()> {
        Ok(())
    }
    fn screencap(&self) -> Result<Vec<u8>> {
        self.calls.borrow_mut().push("screencap".into());
        Ok(b"png".to_vec())
    }
}

fn quick_app() -> App {
    let mut app = App::default();
    app.pauses.min = 0;
    app.pauses.max = 0;
    app.pauses.pick_min = 0;
    app.pauses.pick_max = 0;
    let t = &mut app.timeouts;
    (
        t.launch, t.switch, t.gallery, t.editor, t.field, t.sound, t.posted, t.code, t.video,
    ) = (0.5, 0.5, 0.5, 0.5, 0.3, 0.3, 0.5, 0.5, 0.4);
    t.insights = 0.0;
    t.profile = 0.0;
    app.feed.watch = [5, 15];
    app.feed.long_watch = [20, 30];
    app.feed.glance = [5, 10];
    app
}

fn post(account: &str, media: Media) -> Post {
    Post {
        account: Handle::new(account).unwrap(),
        media,
        caption: "GTA 5 vs GTA 6 ✈️\n#gta6 #lasalle".into(),
        title: Some("Les avions".into()),
        sound: None,
        text: None,
        visibility: Visibility::Friends,
        draft: false,
    }
}

fn device() -> FakeDevice {
    FakeDevice {
        serial: Serial::new("PHONE1").unwrap(),
        calls: RefCell::new(vec![]),
        packages: String::new(),
        revealed: Rc::new(Cell::new(false)),
        look: Rc::new(Cell::new(0)),
        stops: Rc::new(Cell::new(0)),
    }
}

#[test]
fn switches_account_picks_in_order_and_posts() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    let dev = device();
    let mut said = Vec::new();
    let mut say = |s: &str| said.push(s.to_owned());
    let media = Media::Slideshow {
        images: vec![
            "1.jpg".into(),
            "2.jpg".into(),
            "3.jpg".into(),
            "4.jpg".into(),
        ],
    };
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&post("pixelheist", media))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert!(report.problems.is_empty(), "{report:?}");
    assert_eq!(ui.current, "pixelheist");
    assert_eq!(ui.picked, [0, 1, 2, 3]);
    // the space after the last #tag closes TikTok's suggestions; TikTok trims it when posting
    assert_eq!(ui.caption.trim_end(), "GTA 5 vs GTA 6 ✈️\n#gta6 #lasalle");
    assert!(!ui.suggestions);
    assert_eq!(ui.title, "Les avions");
    assert_eq!(ui.visibility, "Friends");
    assert_eq!(report.visibility, Some(Visibility::Friends));
    assert!(dev.calls.borrow()[0].starts_with("monkey -p com.zhiliaoapp.musically"));
}

#[test]
fn an_account_the_phone_lacks_is_never_posted_on() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips"]);
    let dev = device();
    let mut say = |_: &str| {};
    let err = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&post(
            "pixelheist",
            Media::Video {
                file: "a.mp4".into(),
            },
        ))
        .unwrap_err();
    match err {
        Error::NotOnPhone {
            handle, current, ..
        } => {
            assert_eq!(handle.as_str(), "pixelheist");
            assert_eq!(current, "@animedailyclips");
        }
        other => panic!("{other:?}"),
    }
    assert!(!ui.posted);
    assert_eq!(ui.screen, Screen::Home, "the switcher was closed again");
}

#[test]
fn an_account_hidden_once_in_the_switcher_is_looked_for_again() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    ui.sheet_empty = 1;
    let dev = device();
    let mut say = |_: &str| {};
    TikTok::new(&mut ui, &dev, &app, &mut say)
        .switch_to(&Handle::new("pixelheist").unwrap())
        .unwrap();
    assert_eq!((ui.current.as_str(), ui.switches), ("pixelheist", 1));
}

#[test]
fn a_profile_redrawn_under_the_read_is_read_again() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.stale_labels = 2;
    let dev = device();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted && report.tapped, "{report:?}");
}

#[test]
fn a_pop_up_over_the_tabs_that_a_restart_keeps_is_closed_with_back() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.covered = true;
    let dev = device();
    let mut say = |_: &str| {};
    TikTok::new(&mut ui, &dev, &app, &mut say)
        .open_on(&Handle::new("pixelheist").unwrap())
        .unwrap();
}

#[test]
fn a_profile_drawn_without_its_handle_is_read_after_a_restart() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.blank_profile = true;
    let dev = device();
    ui.stops = dev.stops.clone();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert_eq!(dev.stops.get(), 1);
}

#[test]
fn a_next_that_doesnt_count_is_told_by_the_circles() {
    let app = quick_app();
    for (media, picked) in [
        (video("pixelheist").media, vec![0]),
        (
            Media::Slideshow {
                images: vec!["1.jpg".into(), "2.jpg".into(), "3.jpg".into()],
            },
            vec![0, 1, 2],
        ),
    ] {
        let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
        ui.plain_next = true;
        let dev = device();
        let mut say = |_: &str| {};
        let report = TikTok::new(&mut ui, &dev, &app, &mut say)
            .publish(&post("pixelheist", media))
            .unwrap();
        assert!(report.posted, "{report:?}");
        assert_eq!(ui.picked, picked);
    }
}

#[test]
fn a_banner_over_the_handle_is_put_away_and_the_account_read() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.banner = true;
    let dev = device();
    ui.stops = dev.stops.clone();
    let mut say = |_: &str| {};
    TikTok::new(&mut ui, &dev, &app, &mut say)
        .open_on(&Handle::new("pixelheist").unwrap())
        .unwrap();
    assert!(!ui.banner && !ui.all_windows);
    assert_eq!(dev.stops.get(), 0, "no restart needed");
}

#[test]
fn a_stuck_editor_leaves_post_untapped_and_starting_over_posts_once() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.stuck_editor = true;
    let dev = device();
    ui.stops = dev.stops.clone();
    let mut say = |_: &str| {};
    let p = video("pixelheist");
    let mut tiktok = TikTok::new(&mut ui, &dev, &app, &mut say);
    let first = tiktok.publish(&p).unwrap();
    assert!(!first.posted && !first.tapped, "{first:?}");
    assert!(!first.problems.is_empty());
    tiktok.start_over(&p.account).unwrap();
    let second = tiktok.publish_here(&p).unwrap();
    assert!(second.posted && second.tapped, "{second:?}");
    assert_eq!(ui.picked, [0]);
}

#[test]
fn a_draft_stops_before_post() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    let dev = device();
    let mut say = |_: &str| {};
    let mut p = post(
        "pixelheist",
        Media::Video {
            file: "a.mp4".into(),
        },
    );
    p.draft = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(!report.posted && !ui.posted);
    assert_eq!(ui.picked, [0]);
    assert_eq!(ui.screen, Screen::Posting);
}

#[test]
fn a_sound_tiktok_adds_by_itself_is_taken_off() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.auto_sound = Some("Musica de Terror (Acoustic)".into());
    let dev = device();
    let mut say = |_: &str| {};
    let p = post(
        "pixelheist",
        Media::Video {
            file: "a.mp4".into(),
        },
    );
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && ui.posted, "{report:?}");
    assert_eq!(ui.auto_sound, None);
    assert!(
        report.notes.iter().any(|n| n.contains("taken off")),
        "{report:?}"
    );
}

#[test]
fn a_cancelled_post_stops_before_post() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    let dev = device();
    let cancel = hive_core::Cancel::new();
    let stop = cancel.clone();
    // cancel as soon as the flow says it is filling the post in
    let mut say = move |s: &str| {
        if s.starts_with("filling") {
            stop.cancel();
        }
    };
    let err = TikTok::new(&mut ui, &dev, &app, &mut say)
        .with_cancel(cancel)
        .publish(&post(
            "pixelheist",
            Media::Video {
                file: "a.mp4".into(),
            },
        ))
        .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "{err:?}");
    assert!(!ui.posted);
    assert_eq!(ui.picked, [0]);
}

fn video(account: &str) -> Post {
    post(
        account,
        Media::Video {
            file: "a.mp4".into(),
        },
    )
}

#[test]
fn a_popup_in_the_way_is_closed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.popup = true;
    let dev = device();
    let mut said = Vec::new();
    let mut say = |s: &str| said.push(s.to_owned());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert!(!ui.popup);
    assert!(
        said.iter().any(|s| s.starts_with("closing a popup")),
        "{said:?}"
    );
}

#[test]
fn a_post_left_half_made_is_kept_in_the_drafts_never_thrown_away() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.draft_prompt = true;
    let dev = device();
    let mut said = Vec::new();
    let mut say = |s: &str| said.push(s.to_owned());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert_eq!((ui.drafts, ui.discarded), (1, false));
    assert!(said.iter().any(|s| s.contains("drafts")), "{said:?}");
}

#[test]
fn hashtag_suggestions_left_open_are_closed_before_going_on() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    let dev = device();
    let mut say = |_: &str| {};
    let mut p = video("pixelheist");
    p.caption = "fin du film #gta6".into();
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && report.problems.is_empty(), "{report:?}");
    assert_eq!(ui.visibility, "Friends");

    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.sticky_suggestions = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && report.problems.is_empty(), "{report:?}");
    assert_eq!(
        (ui.visibility.as_str(), ui.screen),
        ("Friends", Screen::Done)
    );

    // the list left open over the middle only, Post still showing above it
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.sticky_suggestions = true;
    ui.low_suggestions = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && report.problems.is_empty(), "{report:?}");
    assert_eq!(
        (ui.visibility.as_str(), ui.screen, ui.caption.as_str()),
        ("Friends", Screen::Done, "fin du film #gta6 ")
    );
}

#[test]
fn a_back_that_lands_on_the_editor_goes_back_to_the_post_screen() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    let dev = device();
    let mut say = |_: &str| {};
    let mut p = video("pixelheist");
    p.caption = "fin du film".into();
    ui.post_slow = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && report.problems.is_empty(), "{report:?}");
    assert_eq!(
        (ui.caption.as_str(), ui.screen),
        ("fin du film", Screen::Done)
    );
}

#[test]
fn a_made_up_handle_after_a_switch_is_reloaded() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    ui.placeholder_after_switch = 2;
    let dev = device();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert_eq!((ui.current.as_str(), ui.switches), ("pixelheist", 1));
}

#[test]
fn a_made_up_handle_is_read_from_edit_profile() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    ui.placeholder_after_switch = usize::MAX;
    ui.edit_profile = true;
    let dev = device();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted, "{report:?}");
    assert_eq!(ui.current, "pixelheist");
}

#[test]
fn a_made_up_handle_that_stays_waits_and_never_posts() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    ui.placeholder_after_switch = usize::MAX;
    let dev = device();
    let mut say = |_: &str| {};
    let err = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap_err();
    assert!(err.is_waiting(), "{err:?}");
    assert!(err.to_string().contains("@user7395027716"), "{err}");
    assert!(!ui.posted);
}

#[test]
fn the_account_is_never_taken_from_a_made_up_handle() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.placeholder = usize::MAX;
    let dev = device();
    let mut say = |_: &str| {};
    let err = TikTok::new(&mut ui, &dev, &app, &mut say)
        .current_account()
        .unwrap_err();
    assert!(err.is_waiting(), "{err:?}");
}

#[test]
fn signs_in_another_account_with_the_mailed_code() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.remembered = true;
    let dev = device();
    let mut say = |_: &str| {};
    TikTok::new(&mut ui, &dev, &app, &mut say)
        .start_sign_in(" streamer@example.com ")
        .unwrap();
    assert_eq!(
        (ui.screen, ui.email.as_str()),
        (Screen::Code, "streamer@example.com")
    );

    let wrong = TikTok::new(&mut ui, &dev, &app, &mut say).finish_sign_in("111111");
    assert!(matches!(wrong, Err(Error::Invalid(_))), "{wrong:?}");
    assert_eq!(ui.screen, Screen::Code, "left for another try");

    let h = TikTok::new(&mut ui, &dev, &app, &mut say)
        .finish_sign_in("482913")
        .unwrap();
    assert_eq!(h.as_str(), "newstreamer");
    assert!(!ui.avatar_sheet, "the welcome sheet was closed");
    assert!(ui.accounts.contains(&"pixelheist".to_string()));
}

#[test]
fn a_code_only_goes_to_a_phone_asking_for_one() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    let dev = device();
    let mut say = |_: &str| {};
    let r = TikTok::new(&mut ui, &dev, &app, &mut say).finish_sign_in("482913");
    assert!(r.is_err());
    assert_eq!(ui.current, "pixelheist");
    let bad = TikTok::new(&mut ui, &dev, &app, &mut say).start_sign_in("pas une adresse");
    assert!(matches!(bad, Err(Error::Invalid(_))));
}

#[test]
fn reads_the_accounts_own_videos_newest_first() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("animedailyclips", &["animedailyclips", "pixelheist"]);
    ui.videos = vec![
        (
            "La mini-map de GTA 6 est en 3D 🗺️ Tu peux aussi repasser en …\u{2060}more".into(),
            684,
        ),
        ("Les avions #gta6".into(), 1494),
        ("Un trailer &amp; plus".into(), 12_000),
    ];
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("pixelheist").unwrap();
    let posts = TikTok::new(&mut ui, &dev, &app, &mut say)
        .read_own_posts(&h, 10, 0)
        .unwrap();
    assert_eq!(ui.current, "pixelheist", "read on the right account");
    assert_eq!(posts.len(), 3, "{posts:?}");
    assert_eq!(
        (
            posts[0].caption.as_str(),
            posts[0].cut,
            posts[0].views,
            posts[0].likes
        ),
        (
            "La mini-map de GTA 6 est en 3D 🗺️ Tu peux aussi repasser en",
            true,
            Some(684),
            34
        )
    );
    assert_eq!((posts[0].saves, posts[0].comments), (3, 0));
    assert_eq!(
        (posts[1].caption.as_str(), posts[1].cut),
        ("Les avions #gta6", false)
    );
    assert_eq!(posts[2].caption, "Un trailer & plus");
    assert_eq!(
        posts[2].views,
        Some(12_000),
        "no count under the video: the grid's"
    );
    assert_eq!(posts[1].views, Some(1494));
    assert_eq!(ui.screen, Screen::Home, "back on the profile");

    let two = TikTok::new(&mut ui, &dev, &app, &mut say)
        .read_own_posts(&h, 2, 0)
        .unwrap();
    assert_eq!(two.len(), 2);
    assert!(two.iter().all(|p| p.captures.is_empty()), "none asked for");
}

#[test]
fn the_analysis_is_read_box_by_box_once_a_screen_reader_was_on() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.videos = vec![("Course poursuite #backrooms".into(), 448)];
    let mut dev = device();
    dev.packages =
        "package:com.android.chrome\npackage:com.samsung.android.accessibility.talkback\n".into();
    dev.revealed = ui.revealed.clone();
    let mut said = Vec::new();
    let mut say = |s: &str| said.push(s.to_owned());
    let h = Handle::new("pixelheist").unwrap();
    let posts = TikTok::new(&mut ui, &dev, &app, &mut say)
        .read_own_posts(&h, 10, 1)
        .unwrap();
    let i = posts[0].insights.clone().expect("read from its boxes");
    assert_eq!((i.views, i.avg_watch_secs), (Some(448.0), Some(6.7)));
    assert_eq!(i.duration_secs, Some(54.08));
    assert_eq!(i.followers_pct, Some(3.0), "the Viewers tab");
    assert_eq!(i.likes_peak_secs, Some(29.0), "the Engagement tab");
    assert!(posts[0].captures.is_empty(), "no pictures needed");
    let calls = dev.calls.borrow();
    let on = calls
        .iter()
        .position(|c| c.contains("accessibility_enabled 1"))
        .expect("a screen reader on");
    let off = calls
        .iter()
        .position(|c| c.contains("settings delete secure enabled_accessibility_services"))
        .expect("and put back as it was (unset)");
    assert!(on < off);
    assert!(
        calls[off].contains("accessibility_enabled 0")
            && calls[off].contains("am force-stop com.samsung.android.accessibility.talkback")
    );
    assert!(
        calls[on].contains("com.samsung.android.accessibility.talkback/"),
        "{}",
        calls[on]
    );
    assert_eq!(ui.screen, Screen::Home, "back on the profile");
}

#[test]
fn the_latest_videos_analysis_is_kept_as_pictures() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.videos = vec![
        ("Course poursuite #backrooms".into(), 139),
        ("Trop jeune pour une analyse".into(), 4),
        ("Le saut de trop".into(), 2_400),
    ];
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("pixelheist").unwrap();
    let posts = TikTok::new(&mut ui, &dev, &app, &mut say)
        .read_own_posts(&h, 10, 2)
        .unwrap();
    assert_eq!(
        posts.len(),
        3,
        "back on each video after its analysis: {posts:?}"
    );
    assert_eq!(posts[0].captures.len(), 3, "the analysis, scrolled twice");
    assert!(
        posts[1].captures.is_empty(),
        "a video a few hours old has none"
    );
    assert!(
        posts[2].captures.is_empty(),
        "only the 2 latest were asked for"
    );
    assert_eq!(
        dev.calls
            .borrow()
            .iter()
            .filter(|c| *c == "screencap")
            .count(),
        3
    );
}

#[test]
fn tiktok_asking_to_post_to_everyone_is_confirmed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.post_confirm = true;
    let dev = device();
    let mut said = Vec::new();
    let mut say = |s: &str| said.push(s.to_owned());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&video("pixelheist"))
        .unwrap();
    assert!(report.posted && ui.posted, "{report:?}");
    assert!(
        said.iter()
            .any(|s| s.contains("confirm posting to everyone")),
        "{said:?}"
    );
}

#[test]
fn a_draft_never_meets_the_question() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.post_confirm = true;
    let dev = device();
    let mut say = |_: &str| {};
    let mut p = video("pixelheist");
    p.draft = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(
        !report.posted && !ui.posted && !ui.confirm_dialog,
        "{report:?}"
    );
}

fn profile_change(bio: Option<&str>, photo: bool, draft: bool) -> ProfileChange {
    ProfileChange {
        name: None,
        username: None,
        bio: bio.map(str::to_owned),
        photo,
        draft,
    }
}

#[test]
fn the_bio_is_changed_on_the_right_account_from_the_pencil() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist", "nuitblanche"]);
    ui.pencil = true;
    let dev = device();
    let mut say = |_: &str| {};
    let nuit = Handle::new("nuitblanche").unwrap();
    let report = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.open_edit_profile(&nuit).unwrap();
        tt.change_profile(&profile_change(Some("Des nuits de clips"), false, false))
            .unwrap()
    };
    assert_eq!(ui.current, "nuitblanche");
    assert_eq!(ui.bio, "Des nuits de clips");
    assert_eq!(report.before.bio.as_deref(), Some(""));
    assert_eq!(report.after.bio.as_deref(), Some("Des nuits de clips"));
    assert_eq!(report.after.name.as_deref(), Some("Alex"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
}

#[test]
fn a_profile_draft_types_and_picks_but_saves_nothing() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.bio = "Avant".into();
    ui.pencil = true;
    let dev = device();
    let mut say = |_: &str| {};
    let report = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.open_edit_profile(&Handle::new("pixelheist").unwrap())
            .unwrap();
        tt.change_profile(&profile_change(Some("Après"), true, true))
            .unwrap()
    };
    assert_eq!(ui.bio, "Avant");
    assert_eq!(ui.photo, None);
    assert_eq!(ui.screen, Screen::EditProfile);
    assert_eq!(report.after.bio.as_deref(), Some("Avant"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
}

#[test]
fn the_photo_is_the_newest_picture_and_never_goes_to_the_story() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.story_ticked = true;
    ui.edit_profile = true;
    let dev = device();
    let mut say = |_: &str| {};
    let report = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.open_edit_profile(&Handle::new("pixelheist").unwrap())
            .unwrap();
        tt.change_profile(&profile_change(None, true, false))
            .unwrap()
    };
    assert_eq!(ui.photo, Some(0));
    assert!(!ui.to_story);
    assert_eq!(ui.bio, "");
    assert!(report.notes.contains(&"photo saved".to_owned()));
}

#[test]
fn a_bio_too_long_for_tiktok_is_refused_before_anything_is_typed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.pencil = true;
    let dev = device();
    let mut say = |_: &str| {};
    let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
    tt.open_edit_profile(&Handle::new("pixelheist").unwrap())
        .unwrap();
    let long = "a".repeat(161);
    assert!(matches!(
        tt.change_profile(&profile_change(Some(&long), false, false)),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn an_old_bio_shown_for_a_moment_is_not_taken_for_the_real_one() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    ui.pencil = true;
    ui.stale_bio = Some(("une vieille bio".into(), 1));
    let dev = device();
    let mut say = |_: &str| {};
    let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
    tt.open_edit_profile(&Handle::new("pixelheist").unwrap())
        .unwrap();
    assert_eq!(tt.read_edit_profile().unwrap().bio.as_deref(), Some(""));
}

fn three_videos(ui: &mut FakeTikTok) {
    ui.videos = vec![
        ("She picked a celebrity #seconddate".into(), 663),
        (
            "He wrote the breakup text before the dat…\u{2060}more".into(),
            104,
        ),
        ("Everyone blamed the mashed potatoes".into(), 681),
    ];
}

#[test]
fn a_video_found_by_its_caption_is_made_private_from_its_share_sheet() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist", "nosecond.date"]);
    three_videos(&mut ui);
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("nosecond.date").unwrap();
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(
            &h,
            &Which::Caption("he wrote the breakup text before the date".into()),
            PostAction::Show(Visibility::OnlyYou),
            false,
        )
        .unwrap();
    assert_eq!(ui.current, "nosecond.date", "on the right account");
    assert!(report.done && report.problems.is_empty(), "{report:?}");
    assert!(
        ui.drags > 0,
        "the sheet's row was scrolled to find Privacy settings"
    );
    assert_eq!(ui.screen, Screen::Home, "back on the profile");
    assert_eq!(ui.private_videos.len(), 1);
    assert!(ui.private_videos[0].0.starts_with("He wrote"));
    assert_eq!(ui.videos.len(), 2, "the others untouched");
    assert!(ui.deleted.is_empty());
}

#[test]
fn a_video_already_private_or_a_draft_changes_nothing() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    three_videos(&mut ui);
    ui.friends.push("She picked a celebrity #seconddate".into());
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("pixelheist").unwrap();
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(
            &h,
            &Which::Nth(1),
            PostAction::Show(Visibility::Friends),
            false,
        )
        .unwrap();
    assert!(report.done, "{report:?}");
    assert_eq!(report.notes, vec!["\"Friends\" already".to_owned()]);
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(
            &h,
            &Which::Nth(2),
            PostAction::Show(Visibility::OnlyYou),
            true,
        )
        .unwrap();
    assert!(!report.done, "{report:?}");
    assert!(ui.private_videos.is_empty(), "a draft leaves it as it was");
    assert!(!ui.privacy_open && ui.screen == Screen::Home);
}

#[test]
fn a_video_is_deleted_only_through_tiktoks_question() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    three_videos(&mut ui);
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("pixelheist").unwrap();
    let draft = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(&h, &Which::Nth(3), PostAction::Delete, true)
        .unwrap();
    assert!(!draft.done && ui.deleted.is_empty(), "{draft:?}");
    assert!(!ui.delete_dialog, "the question answered Cancel");
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(&h, &Which::Nth(3), PostAction::Delete, false)
        .unwrap();
    assert!(report.done && report.problems.is_empty(), "{report:?}");
    assert_eq!(
        ui.deleted,
        vec!["Everyone blamed the mashed potatoes".to_owned()]
    );
    assert_eq!(ui.videos.len(), 2);
}

#[test]
fn a_video_that_isnt_there_is_never_changed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("pixelheist", &["pixelheist"]);
    three_videos(&mut ui);
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("pixelheist").unwrap();
    for which in [Which::Nth(7), Which::Caption("Not one of them".into())] {
        let e = TikTok::new(&mut ui, &dev, &app, &mut say)
            .change_post(&h, &which, PostAction::Delete, false)
            .unwrap_err();
        assert!(matches!(e, Error::Invalid(_)), "{e}");
    }
    assert!(ui.deleted.is_empty() && ui.videos.len() == 3);
    assert!(!ui.share_sheet, "no sheet opened");
}

fn rename(name: Option<&str>, username: Option<&str>) -> ProfileChange {
    ProfileChange {
        name: name.map(str::to_owned),
        username: username.map(str::to_owned),
        ..profile_change(None, false, false)
    }
}

#[test]
fn the_name_and_username_change_once_confirmed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("nosecond.date", &["nosecond.date", "pixelheist"]);
    ui.pencil = true;
    let dev = device();
    let mut say = |_: &str| {};
    let report = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.open_edit_profile(&Handle::new("nosecond.date").unwrap())
            .unwrap();
        tt.change_profile(&rename(Some("noob to dev"), Some("@noobtodev")))
            .unwrap()
    };
    assert_eq!(ui.name, "noob to dev");
    assert_eq!(ui.current, "noobtodev");
    assert_eq!(report.before.username.as_deref(), Some("nosecond.date"));
    assert_eq!(report.after.username.as_deref(), Some("noobtodev"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert!(report.notes.iter().any(|n| n.contains("@noobtodev now")));
}

#[test]
fn a_username_tiktok_wont_take_yet_or_at_all_changes_nothing() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("nosecond.date", &["nosecond.date"]);
    ui.pencil = true;
    ui.username_locked = true;
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("nosecond.date").unwrap();
    let locked = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.open_edit_profile(&h).unwrap();
        tt.change_profile(&rename(None, Some("noobtodev"))).unwrap()
    };
    assert_eq!(ui.current, "nosecond.date");
    assert!(
        locked
            .problems
            .iter()
            .any(|p| p.contains("December 29, 2026")),
        "{:?}",
        locked.problems
    );
    assert_eq!(ui.screen, Screen::EditProfile);

    ui.username_locked = false;
    ui.taken = vec!["noobtodev".into()];
    let taken = {
        let mut tt = TikTok::new(&mut ui, &dev, &app, &mut say);
        tt.change_profile(&rename(None, Some("noobtodev"))).unwrap()
    };
    assert_eq!(ui.current, "nosecond.date");
    assert!(
        taken.problems.iter().any(|p| p.contains("already taken")),
        "{:?}",
        taken.problems
    );
    assert_eq!(ui.screen, Screen::EditProfile);
}

#[test]
fn the_newest_video_goes_private_from_the_grids_long_press_menu() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("nosecond.date", &["nosecond.date"]);
    three_videos(&mut ui);
    let dev = device();
    let mut say = |_: &str| {};
    let h = Handle::new("nosecond.date").unwrap();
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(
            &h,
            &Which::Nth(2),
            PostAction::Show(Visibility::OnlyYou),
            false,
        )
        .unwrap();
    assert!(report.done && report.problems.is_empty(), "{report:?}");
    assert_eq!(ui.drags, 0, "no Share sheet");
    assert!(!ui.all_windows, "back to TikTok's window only");
    assert!(ui.private_videos[0].0.starts_with("He wrote"));
    assert_eq!(ui.screen, Screen::Home);

    // a menu without "Make private": the Share sheet does it
    ui.no_make_private = true;
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .change_post(
            &h,
            &Which::Nth(1),
            PostAction::Show(Visibility::OnlyYou),
            false,
        )
        .unwrap();
    assert!(report.done, "{report:?}");
    assert!(ui.drags > 0, "through the Share sheet");
    assert_eq!(ui.private_videos.len(), 2);
    assert_eq!(ui.videos.len(), 1);
}

#[test]
fn the_hook_and_its_note_go_on_small_near_the_top_before_post() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("nosecond.date", &["nosecond.date"]);
    let mut dev = device();
    dev.look = ui.look.clone();
    let mut say = |_: &str| {};
    let mut p = video("nosecond.date");
    p.text = Some("Modeling in Roblox is hard 😞\n(so i use claude + forgegui mcp)".into());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(report.posted && report.problems.is_empty(), "{report:?}");
    let [(hook, h), (note, n)] = &ui.overlays[..] else {
        panic!("two blocks: {:?}", ui.overlays)
    };
    assert_eq!(
        hook, "Modeling in Roblox is\nhard 😞",
        "the hook in short lines"
    );
    assert_eq!(
        note, "(so i use claude + forgegui mcp)",
        "the note on its own"
    );
    assert!(
        h.width < 880 && n.width < h.width,
        "made smaller, the note more"
    );
    assert!((h.y - 408).abs() < 20, "the hook's top near the top: {h:?}");
    assert!(
        n.y > h.bottom() && n.y < h.bottom() + 60,
        "the note just under: {n:?}"
    );
    assert_eq!(
        ui.look.get(),
        0,
        "one look past the white box: the see-through one"
    );
}

#[test]
fn a_post_without_its_words_is_never_posted() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("nosecond.date", &["nosecond.date"]);
    ui.no_text_tool = true;
    let mut dev = device();
    dev.look = ui.look.clone();
    let mut say = |_: &str| {};
    let mut p = video("nosecond.date");
    p.text = Some("one prompt".into());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .publish(&p)
        .unwrap();
    assert!(!report.posted && !ui.posted, "{report:?}");
    assert!(report.problems.iter().any(|p| p.contains("Text tool")));
}

#[test]
fn a_new_account_scrolls_for_you_and_likes_only_ordinary_videos() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("noobtodev", &["noobtodev"]);
    let dev = device();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .scroll_for_you(Scroll {
            minutes: 0.02,
            likes: 3,
        })
        .unwrap();
    assert!(report.problems.is_empty(), "{report:?}");
    assert!(report.watched > 3, "{report:?}");
    assert!(
        report.skipped > 0,
        "the LIVE and the ad swiped past: {report:?}"
    );
    assert_eq!(report.liked as usize, ui.liked.len());
    assert!(
        (1..=3).contains(&report.liked),
        "a few likes, never more than asked: {report:?}"
    );
    assert!(!ui.posted);
}

#[test]
fn no_like_asked_means_none_given() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("noobtodev", &["noobtodev"]);
    let dev = device();
    let mut say = |_: &str| {};
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .scroll_for_you(Scroll {
            minutes: 0.01,
            likes: 0,
        })
        .unwrap();
    assert!(report.problems.is_empty(), "{report:?}");
    assert_eq!(report.liked, 0);
    assert!(ui.liked.is_empty());
}

#[test]
fn a_screen_opened_by_mistake_is_left_for_the_feed() {
    let app = quick_app();
    let mut ui = FakeTikTok::new("noobtodev", &["noobtodev"]);
    ui.stray_at = Some(1);
    let dev = device();
    let mut lines = Vec::new();
    let mut say = |l: &str| lines.push(l.to_owned());
    let report = TikTok::new(&mut ui, &dev, &app, &mut say)
        .scroll_for_you(Scroll {
            minutes: 0.02,
            likes: 1,
        })
        .unwrap();
    assert!(report.problems.is_empty(), "{report:?}");
    assert!(
        lines.iter().any(|l| l.contains("going back to it")),
        "{lines:?}"
    );
    assert!(ui.screen == Screen::Feed && ui.on_for_you);
}
