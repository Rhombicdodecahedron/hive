//! A video's "Video analysis" on TikTok, read off pictures of the phone's screen: that screen is
//! drawn, its XML holds no text, so an LLM reads the numbers.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::moment::extract_json;

/// What the analysis says about one video. Times in seconds, shares in percent; what wasn't on
/// the pictures stays empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VideoInsights {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_play_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_watch_secs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_followers: Option<f64>,
    /// The video's length, as the analysis shows it under its thumbnail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    /// When it was posted, as the screen writes it ("Dec 11, 2026, 9:11 AM").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posted: Option<String>,
    /// Where its views came from: "For You", "Personal profile", "Search"… in percent.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub traffic: BTreeMap<String, f64>,
    /// Viewers who already followed the account, in percent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub followers_pct: Option<f64>,
    /// Search queries that led to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub searches: Vec<String>,
}

pub const SYSTEM: &str = "\
You read numbers off screenshots of TikTok's \"Video analysis\" screen for one video, top to \
bottom (the same screen scrolled down). Copy what is shown, never guess: a number that isn't \
on the pictures is null.

Answer with JSON only:
{\"views\": number, \"total_play_secs\": number, \"avg_watch_secs\": number, \
\"full_pct\": number, \"new_followers\": number, \"duration_secs\": number, \
\"posted\": \"as written\", \"traffic\": {\"For You\": number, …}, \
\"followers_pct\": number, \"searches\": [\"…\"]}

- views: \"Video views\". total_play_secs: \"Total play time\" in seconds (0h:15m:18s is 918). \
avg_watch_secs: \"Average watch time\" in seconds. full_pct: \"Watched full video\" in percent. \
new_followers: \"New followers\". duration_secs: the length written on the video's thumbnail.
- 1.2K is 1200, 3.4M is 3400000; a decimal comma is a point.
- traffic: each traffic source with its percent, named as on the screen.
- followers_pct: the share of viewers who are followers, when the screen shows it.
- searches: the search queries listed, if any.
- If the pictures are still loading (grey blocks, no numbers), answer {\"loading\": true}.";

/// The numbers out of the LLM's answer; None when it saw nothing (still loading, or no JSON).
pub fn parse(answer: &str) -> Option<VideoInsights> {
    let v = extract_json(answer)?;
    if v.get("loading").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let num = |k: &str| {
        v.get(k)
            .and_then(|x| match x {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s
                    .trim()
                    .trim_end_matches(['%', 's'])
                    .replace(',', ".")
                    .parse()
                    .ok(),
                _ => None,
            })
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    let pct = |k: &str| num(k).filter(|n| *n <= 100.0);
    let traffic = v
        .get("traffic")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, x)| {
                    let n = x.as_f64()?;
                    (n.is_finite() && (0.0..=100.0).contains(&n)).then(|| (k.trim().to_owned(), n))
                })
                .filter(|(k, _)| !k.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let searches = v
        .get("searches")
        .and_then(Value::as_array)
        .map(|l| {
            l.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .take(10)
                .collect()
        })
        .unwrap_or_default();
    let read = VideoInsights {
        views: num("views"),
        total_play_secs: num("total_play_secs"),
        avg_watch_secs: num("avg_watch_secs"),
        full_pct: pct("full_pct"),
        new_followers: num("new_followers"),
        duration_secs: num("duration_secs"),
        posted: v
            .get("posted")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty()),
        traffic,
        followers_pct: pct("followers_pct"),
        searches,
    };
    (read != VideoInsights::default()).then_some(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_the_screen_are_read() {
        let a = parse(
            r#"Here: {"views": 139, "total_play_secs": 918, "avg_watch_secs": "5,6", "full_pct": 1.82,
            "new_followers": 0, "duration_secs": 29.68, "posted": "Dec 11, 2026, 9:11 AM",
            "traffic": {"For You": 87.3, "Personal profile": 9.7, "Bad": 140}, "followers_pct": 5,
            "searches": []}"#,
        )
        .unwrap();
        assert_eq!(a.views, Some(139.0));
        assert_eq!(a.avg_watch_secs, Some(5.6));
        assert_eq!(a.total_play_secs, Some(918.0));
        assert_eq!(a.traffic.len(), 2, "a share over 100 % is no share");
        assert_eq!(a.traffic["For You"], 87.3);
        assert_eq!(a.followers_pct, Some(5.0));
        assert!(parse(r#"{"loading": true}"#).is_none());
        assert!(parse("nothing").is_none());
        assert!(parse(r#"{"views": null}"#).is_none(), "nothing read");
    }
}
