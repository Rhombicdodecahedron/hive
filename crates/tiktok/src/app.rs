use std::path::Path;
use std::time::Duration;

use hive_core::{Error, Handle, Result, Selector, Visibility};
use serde::Deserialize;

const DEFAULT: &str = include_str!("../selectors.toml");

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    pub tab: String,
    pub account_label: String,
    pub named_button: String,
    pub switch_sheet: String,
    pub account_choice: String,
    pub placeholder_prefix: String,
    pub edit_profile: String,
    pub username_row: String,
    pub row_value: String,
    pub edit_pencil: String,
    pub name_row: String,
    pub bio_row: String,
    pub bio_empty: String,
    pub bio_field: String,
    pub bio_save: String,
    pub bio_cancel: String,
    pub bio_discard: String,
    pub bio_max: usize,
    pub change_photo: String,
    pub upload_photo: String,
    pub crop_screen: String,
    pub crop_story_ticked: String,
    pub crop_save: String,
    pub crop_cancel: String,
    /// Name's and Username's own screens: their box, Save, Cancel, and Save's question.
    pub field_box: String,
    pub field_save: String,
    pub field_cancel: String,
    pub field_confirm: String,
    pub username_locked: String,
    pub name_max: usize,
    pub username_max: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignIn {
    pub add_account: String,
    pub another_account: String,
    pub phone_email: String,
    pub email_tab: String,
    pub email_field: String,
    pub next: String,
    pub code_screen: String,
    pub code_field: String,
    pub welcome_sheets: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OwnPosts {
    pub tile_views: String,
    pub own_marker: String,
    pub views_icon: String,
    pub shares_icon: String,
    pub likes_prefix: String,
    pub comments_prefix: String,
    pub favorites_desc: String,
    pub caption_id: String,
    pub cut: String,
    /// The button under one's own video that opens its "Video analysis".
    #[serde(default = "insights_more")]
    pub insights_more: String,
    /// Screens of the analysis kept per video, scrolling down between them, when its words
    /// can't be read.
    #[serde(default = "insights_screens")]
    pub insights_screens: u32,
    /// Screen readers to turn on for a moment so the analysis declares its words: the first
    /// one installed is used.
    #[serde(default = "screen_readers")]
    pub screen_readers: Vec<String>,
    /// The analysis's tabs read after its overview.
    #[serde(default = "insights_tabs")]
    pub insights_tabs: Vec<String>,
    /// The video's Share sheet, and in it what changes who sees it or deletes it.
    pub share: String,
    pub privacy_settings: String,
    pub delete: String,
    pub privacy_sheet: String,
    pub radio_checked: String,
    pub sheet_close: String,
    pub delete_asks: String,
    pub delete_confirm: String,
    pub delete_cancel: String,
    /// A long press on a grid's video, and its menu's "Make private" (an XPath: the menu is
    /// a window of its own).
    pub long_press_ms: u32,
    pub make_private: String,
}

fn screen_readers() -> Vec<String> {
    vec![
        "com.samsung.android.accessibility.talkback/com.samsung.android.marvin.talkback.TalkBackService".into(),
        "com.google.android.marvin.talkback/com.google.android.marvin.talkback.TalkBackService".into(),
    ]
}

fn insights_tabs() -> Vec<String> {
    vec!["Viewers".into(), "Engagement".into()]
}

fn insights_more() -> String {
    r#"new UiSelector().text("More insights")"#.into()
}

fn insights_screens() -> u32 {
    3
}

#[derive(Debug, Clone, Deserialize)]
pub struct Obstacles {
    pub dismiss: Vec<String>,
    /// Buttons that keep a half-made post in TikTok's drafts.
    #[serde(default)]
    pub keep: Vec<String>,
    /// The same, on the banner over the top of the app: a window of its own (an XPath).
    #[serde(default)]
    pub keep_banner: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Picker {
    pub create: String,
    pub gallery: String,
    pub videos_tab: String,
    pub photos_tab: String,
    pub grids: Vec<String>,
    pub pick_circle: String,
    pub clear_picks: String,
    pub next: String,
    /// Where TikTok's Next doesn't count the picks.
    #[serde(default)]
    pub next_plain: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Editor {
    pub sound_pill: String,
    #[serde(default = "sound_remove")]
    pub sound_remove: String,
    pub next: String,
    pub sound_tab: String,
    pub icon_button: String,
    pub sound_search: String,
    pub sound_search_go: String,
    pub results_list: String,
    pub nested_list: String,
    pub use_spot: (f64, f64),
    pub text_tool: String,
    pub text_box: String,
    pub text_style: String,
    pub text_style_spots: Vec<(f64, f64)>,
    pub text_done: String,
    pub text_look: u32,
    pub text_line: usize,
    pub text_shrink: f64,
    pub note_line: usize,
    pub note_shrink: f64,
    pub text_at: f64,
    pub text_gap: i32,
}

fn sound_remove() -> String {
    r#"new UiSelector().description("Close")"#.into()
}

#[derive(Debug, Clone, Deserialize)]
pub struct PostScreen {
    pub post: String,
    pub title: Vec<String>,
    pub caption: Vec<String>,
    pub visibility_row: String,
    pub visibility_sheet: String,
    pub visibility_names: [String; 3],
    /// TikTok asking, after Post, to confirm posting to everyone; and its Confirm button.
    #[serde(default)]
    pub confirm_asks: String,
    #[serde(default)]
    pub confirm: String,
}

/// The "For You" feed a new account scrolls while it warms up.
#[derive(Debug, Clone, Deserialize)]
pub struct Feed {
    pub home_tab: String,
    pub for_you: String,
    pub video: String,
    pub skip: String,
    pub like_spot: [f64; 2],
    /// Milliseconds a video is watched, at random: most within `watch`, a share
    /// (`long_share`) within `long_watch`.
    pub watch: [u64; 2],
    pub long_watch: [u64; 2],
    pub long_share: f64,
    pub glance: [u64; 2],
}

#[derive(Debug, Clone, Deserialize)]
pub struct Timeouts {
    pub launch: f64,
    pub switch: f64,
    pub gallery: f64,
    pub editor: f64,
    pub field: f64,
    pub sound: f64,
    pub posted: f64,
    pub code: f64,
    pub video: f64,
    /// The analysis draws itself (nothing in its XML to wait for).
    #[serde(default = "insights_wait")]
    pub insights: f64,
    /// A screen reader stays on that long for the analysis to declare its words.
    #[serde(default = "reveal_wait")]
    pub reveal: f64,
    pub profile: f64,
}

fn reveal_wait() -> f64 {
    5.0
}

fn insights_wait() -> f64 {
    6.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pauses {
    pub min: u64,
    pub max: u64,
    pub pick_min: u64,
    pub pick_max: u64,
}

/// TikTok's app as hive sees it: selectors, timeouts, pauses (see `selectors.toml`).
#[derive(Debug, Clone, Deserialize)]
pub struct App {
    pub package: String,
    pub profile: Profile,
    pub sign_in: SignIn,
    pub own_posts: OwnPosts,
    pub picker: Picker,
    pub editor: Editor,
    pub post_screen: PostScreen,
    pub feed: Feed,
    pub obstacles: Obstacles,
    pub timeouts: Timeouts,
    pub pauses: Pauses,
}

fn merge(base: &mut toml::Value, over: toml::Value) {
    match (base, over) {
        (toml::Value::Table(b), toml::Value::Table(o)) => {
            for (k, v) in o {
                match b.get_mut(&k) {
                    Some(slot) => merge(slot, v),
                    None => {
                        b.insert(k, v);
                    }
                }
            }
        }
        (slot, v) => *slot = v,
    }
}

impl Default for App {
    fn default() -> Self {
        toml::from_str(DEFAULT).expect("the built-in selectors.toml is valid")
    }
}

impl App {
    /// The built-in selectors, with `overrides` (a TOML file holding only the keys to change)
    /// laid over them when it exists.
    pub fn load(overrides: Option<&Path>) -> Result<Self> {
        let mut base: toml::Value = toml::from_str(DEFAULT).expect("valid built-in selectors");
        if let Some(path) = overrides.filter(|p| p.is_file()) {
            let text = std::fs::read_to_string(path)?;
            let over: toml::Value = toml::from_str(&text)
                .map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))?;
            merge(&mut base, over);
        }
        base.try_into()
            .map_err(|e| Error::Invalid(format!("TikTok selectors: {e}")))
    }

    pub fn secs(t: f64) -> Duration {
        Duration::from_secs_f64(t.max(0.0))
    }

    pub fn account_choice(&self, handle: &Handle) -> Selector {
        // handles are letters, digits, "_" and "."; a "." has to match itself
        let literal = handle.as_str().replace('.', "[.]");
        Selector::ui(self.profile.account_choice.replace("{handle}", &literal))
    }

    /// Whether an "@handle" read off the profile is TikTok's made-up stand-in ("@user" and
    /// digits) rather than the account's own.
    pub fn is_placeholder(&self, label: &str) -> bool {
        let rest = label.trim_start_matches('@');
        rest.strip_prefix(self.profile.placeholder_prefix.as_str())
            .is_some_and(|digits| digits.len() >= 5 && digits.chars().all(|c| c.is_ascii_digit()))
    }

    pub fn visibility_name(&self, v: Visibility) -> &str {
        let names = &self.post_screen.visibility_names;
        match v {
            Visibility::Everyone => &names[0],
            Visibility::Friends => &names[1],
            Visibility::OnlyYou => &names[2],
        }
    }

    pub fn visibility_choice(&self, v: Visibility) -> Selector {
        let name = self
            .visibility_name(v)
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        Selector::ui(format!("new UiSelector().text(\"{name}\")"))
    }

    /// Which visibility the row names ("Only you can view this post").
    pub fn shown_visibility(&self, row: &str) -> Option<Visibility> {
        let row = row.trim();
        [
            Visibility::Everyone,
            Visibility::Friends,
            Visibility::OnlyYou,
        ]
        .into_iter()
        .find(|v| {
            let name = self.visibility_name(*v);
            row == name || row.starts_with(&format!("{name} "))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_selectors_load_and_overrides_apply() {
        let app = App::default();
        assert_eq!(app.package, "com.zhiliaoapp.musically");
        let dir = std::env::temp_dir().join(format!("hive-tt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tiktok.toml");
        std::fs::write(&file, "package = \"com.ss.android.ugc.trill\"\n[profile]\ntab = 'new UiSelector().text(\"Profil\")'\n").unwrap();
        let app = App::load(Some(&file)).unwrap();
        assert_eq!(app.package, "com.ss.android.ugc.trill");
        assert!(app.profile.tab.contains("Profil"));
        assert_eq!(
            app.profile.switch_sheet,
            App::default().profile.switch_sheet
        );
        let h = Handle::new("gta6.clips").unwrap();
        assert_eq!(
            app.account_choice(&h),
            Selector::ui("new UiSelector().descriptionMatches(\"(?i)@?gta6[.]clips\")")
        );
        assert_eq!(
            app.shown_visibility("Only you can view this post"),
            Some(Visibility::OnlyYou)
        );
    }

    #[test]
    fn a_made_up_handle_is_told_from_a_real_one() {
        let app = App::default();
        assert!(app.is_placeholder("@user7395027716"));
        assert!(app.is_placeholder("user58201"));
        assert!(!app.is_placeholder("@user"), "too short to be made up");
        assert!(!app.is_placeholder("@username_clips"));
        assert!(!app.is_placeholder("@nosecond.date"));
        assert!(!app.is_placeholder("@user12a45678"));
    }
}
