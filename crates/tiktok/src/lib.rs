//! TikTok's Android app, driven like a person would: open it on the right account, pick the
//! video or the pictures, type the description, choose who can see it, tap Post. What TikTok
//! calls things on screen lives in `selectors.toml`, so a TikTok update means editing a file,
//! not the code.

mod analysis;
mod app;
mod flow;
mod screen;

pub use analysis::PostInsights;
pub use app::App;
pub use flow::{
    OwnPost, PostAction, PostChange, ProfileChange, ProfileReport, ProfileSeen, Scroll,
    ScrollReport, TikTok, Which,
};
