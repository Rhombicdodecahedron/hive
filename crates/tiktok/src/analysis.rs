//! A video's "Video analysis", read from its elements. TikTok draws that screen and declares its
//! words to Android only once a screen reader has been on (see `TikTok::reveal`); then every box
//! is an element: "Video views" inside the box that holds "448", "For You95.4%" holding "For
//! You" and "95.4%". Nothing here does IO: the flow hands the screens over, one at a time.

use std::collections::{BTreeMap, HashSet};

use hive_core::Rect;
use serde::Serialize;

use crate::screen::{self, Node};

/// What a video's analysis says. Times in seconds, shares in percent; what wasn't on the
/// screens stays empty.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PostInsights {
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
    /// The video's length, written on its thumbnail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    /// When it was posted, as TikTok writes it ("Dec 9, 2026, 8:08 PM").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posted: Option<String>,
    /// "On average, viewers watched 12% of your video."
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retention_pct: Option<f64>,
    /// "Most viewers stopped watching at 0:02."
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_at_secs: Option<f64>,
    /// "Most viewers liked this video at 0:29."
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likes_peak_secs: Option<f64>,
    /// Where its views came from: "For You", "Personal profile", "Search"…
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub traffic: BTreeMap<String, f64>,
    /// The searches that led to it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub searches: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_viewers: Option<f64>,
    /// Viewers who had never seen the account's videos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_viewers_pct: Option<f64>,
    /// Viewers who already followed the account.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub followers_pct: Option<f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub gender: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub ages: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub locations: BTreeMap<String, f64>,
}

/// The lists under a heading: each line is "<name><share>%".
const LISTS: [&str; 5] = [
    "Traffic sources",
    "Search queries",
    "Gender",
    "Age",
    "Locations",
];
/// Reads a video's analysis screen after screen (the tabs, each scrolled down).
#[derive(Default)]
pub struct Reader {
    got: PostInsights,
    seen: HashSet<String>,
}

impl Reader {
    /// One screen's elements, in document order. True when it showed something not seen yet.
    pub fn read(&mut self, nodes: &[Node]) -> bool {
        let words: Vec<&Node> = nodes.iter().filter(|n| !n.text.is_empty()).collect();
        let mut new = false;
        for n in &words {
            new |= self.seen.insert(n.text.clone());
        }
        self.metrics(&words);
        for n in &words {
            let t = clean(&n.text);
            self.sentence(&t);
            if let Some(rest) = t.strip_prefix("Posted on ") {
                self.got.posted = Some(rest.trim().to_owned());
                // the length is written on the thumbnail, inside the same box; scrolled down,
                // that box shrinks to a header over other numbers: the first screen's stands
                if let Some(d) = words
                    .iter()
                    .filter(|m| inside(m.rect, n.rect))
                    .find_map(|m| secs(&clean(&m.text)))
                    && self.got.duration_secs.is_none()
                {
                    self.got.duration_secs = Some(d);
                }
            }
            if let Some(rest) = t.strip_prefix("Total viewers") {
                if let Some(v) = screen::count(rest.trim()) {
                    self.got.total_viewers = Some(v as f64);
                }
            }
            if let Some((a, b)) = two_shares(&t, "New viewersReturning viewers") {
                self.got.new_viewers_pct = Some(a);
                let _ = b;
            }
            if let Some((_, b)) = two_shares(&t, "Non-followersFollowers") {
                self.got.followers_pct = Some(b);
            }
            if let (Some(list), Some((name, share))) = (card_of(n, &words), named_share(n, &words))
            {
                let to = match list {
                    "Traffic sources" => &mut self.got.traffic,
                    "Gender" => &mut self.got.gender,
                    "Age" => &mut self.got.ages,
                    "Locations" => &mut self.got.locations,
                    _ => {
                        if !self.got.searches.contains(&name) {
                            self.got.searches.push(name);
                        }
                        continue;
                    }
                };
                to.insert(name, share);
            }
        }
        new
    }

    /// Another tab. Each list is told by the card that holds its lines, whatever was read
    /// before: nothing to forget.
    pub fn next_tab(&mut self) {}

    /// What was read; None when nothing was (the screen kept its words to itself).
    pub fn done(self) -> Option<PostInsights> {
        (self.got != PostInsights::default()).then_some(self.got)
    }

    /// "Video views" and the others: the label sits inside the box that holds its value.
    fn metrics(&mut self, words: &[&Node]) {
        for label in words
            .iter()
            .filter(|n| LABELS.contains(&clean(&n.text).as_str()))
        {
            let name = clean(&label.text);
            let value = words
                .iter()
                .filter(|v| v.rect != label.rect && inside(label.rect, v.rect))
                .filter_map(|v| value(&clean(&v.text)).map(|x| (v.rect.width * v.rect.height, x)))
                .min_by_key(|(area, _)| *area)
                .map(|(_, x)| x);
            let Some(x) = value else { continue };
            let slot = match name.as_str() {
                "Video views" => &mut self.got.views,
                "Total play time" => &mut self.got.total_play_secs,
                "Average watch time" => &mut self.got.avg_watch_secs,
                "Watched full video" => &mut self.got.full_pct,
                _ => &mut self.got.new_followers,
            };
            *slot = Some(x);
        }
    }

    fn sentence(&mut self, t: &str) {
        if let Some(p) = between(t, "viewers watched ", "% of your video") {
            self.got.retention_pct = p.parse().ok();
        }
        if let Some(at) = between(t, "stopped watching at ", ".") {
            self.got.drop_at_secs = clock(at);
        }
        if let Some(at) = between(t, "liked this video at ", ".") {
            self.got.likes_peak_secs = clock(at);
        }
    }
}

const LABELS: [&str; 5] = [
    "Video views",
    "Total play time",
    "Average watch time",
    "Watched full video",
    "New followers",
];

/// The words without TikTok's narrow spaces.
fn clean(s: &str) -> String {
    s.replace(['\u{202f}', '\u{a0}'], " ").trim().to_owned()
}

/// Whether `a` lies within `b`.
fn inside(a: Rect, b: Rect) -> bool {
    a.x >= b.x && a.y >= b.y && a.right() <= b.right() && a.bottom() <= b.bottom()
}

fn between<'a>(t: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let i = t.find(from)? + from.len();
    let rest = &t[i..];
    Some(&rest[..rest.find(to)?])
}

/// "0:02" or "1:05" → seconds.
fn clock(s: &str) -> Option<f64> {
    let (m, sec) = s.trim().split_once(':')?;
    Some(m.parse::<f64>().ok()? * 60.0 + sec.parse::<f64>().ok()?)
}

/// "6.7s" → 6.7.
fn secs(s: &str) -> Option<f64> {
    s.strip_suffix('s')?.parse().ok()
}

/// A metric's value: "448", "1.2K", "0h:53m:55s", "6.7s", "2.9%".
fn value(s: &str) -> Option<f64> {
    if let Some(p) = s.strip_suffix('%') {
        return p.parse().ok();
    }
    if s.contains('h') && s.contains('m') {
        let mut total = 0.0;
        for part in s.split(':') {
            let (n, unit) = part.split_at(part.len().checked_sub(1)?);
            let n: f64 = n.parse().ok()?;
            total += n * match unit {
                "h" => 3600.0,
                "m" => 60.0,
                "s" => 1.0,
                _ => return None,
            };
        }
        return Some(total);
    }
    secs(s).or_else(|| screen::count(s).map(|n| n as f64))
}

/// "86%14%New viewersReturning viewers" → (86, 14).
fn two_shares(t: &str, names: &str) -> Option<(f64, f64)> {
    let shares = t.strip_suffix(names)?;
    let mut it = shares.split('%').filter(|p| !p.is_empty());
    let a = it.next()?.parse().ok()?;
    let b = it.next()?.parse().ok()?;
    Some((a, b))
}

/// The list a line belongs to: the smallest card around it titled like one ("Age", "Traffic
/// sources"…). Scrolled down, a card's box is cut to the screen but still holds its lines.
fn card_of(n: &Node, words: &[&Node]) -> Option<&'static str> {
    words
        .iter()
        .filter(|c| c.rect != n.rect && inside(n.rect, c.rect))
        .filter_map(|c| {
            let t = clean(&c.text);
            LISTS
                .iter()
                .find(|h| **h == t)
                .map(|h| (c.rect.width * c.rect.height, *h))
        })
        .min_by_key(|(area, _)| *area)
        .map(|(_, h)| h)
}

/// A line of a list: its box says "18 - 2445%", and holds "45%" on its own: the name is what
/// comes before that.
fn named_share(n: &Node, words: &[&Node]) -> Option<(String, f64)> {
    let t = clean(&n.text);
    if !t.ends_with('%') {
        return None;
    }
    let share = words
        .iter()
        .filter(|v| v.rect != n.rect && inside(v.rect, n.rect))
        .map(|v| clean(&v.text))
        .find(|v| v.ends_with('%') && t.ends_with(v.as_str()) && value(v).is_some())?;
    let name = t[..t.len() - share.len()].trim().to_owned();
    if name.is_empty() || name.ends_with('%') {
        return None;
    }
    Some((name, value(&share)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A node as the screen declares it, from its words and its box.
    fn n(text: &str, x0: i32, y0: i32, x1: i32, y1: i32) -> Node {
        Node {
            class: "com.lynx.tasm.behavior.ui.LynxFlattenUI".into(),
            text: text.into(),
            desc: text.into(),
            id: String::new(),
            rect: Rect {
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
            },
        }
    }

    // as read on a real phone (TikTok 2026-12), the overview scrolled once
    fn overview() -> Vec<Node> {
        vec![
            n("Posted on Dec 9, 2026, 8:08\u{202f}PM", 0, 236, 1080, 914),
            n("54.08s", 420, 296, 660, 617),
            n("Key metricsUpdated in real time.", 24, 1319, 1056, 2400),
            n("448", 72, 1553, 528, 1781),
            n("Video views", 110, 1582, 333, 1645),
            n("0h:53m:55s", 552, 1553, 1008, 1781),
            n("Total play time", 590, 1582, 860, 1645),
            n("6.7s", 72, 1805, 528, 2033),
            n("2.9%", 552, 1805, 1008, 2033),
            n("Average watch time", 110, 1834, 477, 1897),
            n("Watched full video", 590, 1834, 936, 1897),
            n("1", 72, 2057, 528, 2285),
            n("New followers", 110, 2086, 374, 2149),
        ]
    }

    fn lower() -> Vec<Node> {
        vec![
            // scrolled: the top box is a header now, over the average watch time's box
            n("Posted on Dec 9, 2026, 8:08\u{202f}PM", 0, 0, 1080, 236),
            n("6.7s", 72, 0, 528, 147),
            n(
                "Retention rateOn average, viewers watched 12% of your video.Most viewers stopped watching at 0:02. Check out the moment.",
                24,
                0,
                1056,
                900,
            ),
            n(
                "On average, viewers watched 12% of your video.",
                72,
                100,
                1008,
                200,
            ),
            n(
                "Most viewers stopped watching at 0:02. Check out the moment in your video where most viewers lost interest.",
                72,
                220,
                1008,
                380,
            ),
            n("Traffic sources", 24, 950, 1056, 1450),
            n("Traffic sources", 72, 1000, 400, 1060),
            n("For You", 72, 1100, 400, 1150),
            n("For You95.4%", 72, 1100, 1008, 1200),
            n("95.4%", 887, 1100, 1008, 1150),
            n("Other", 72, 1250, 400, 1300),
            n("Other1.7%", 72, 1250, 1008, 1350),
            n("1.7%", 900, 1250, 1008, 1300),
            n("Search queries", 24, 1480, 1056, 1850),
            n("Search queries", 72, 1500, 400, 1560),
            n("pixelheist", 72, 1600, 400, 1650),
            n("pixelheist100.0%", 72, 1600, 1008, 1700),
            n("100.0%", 880, 1600, 1008, 1650),
            n("Want more traffic?", 72, 1900, 600, 1950),
        ]
    }

    fn viewers() -> Vec<Node> {
        vec![
            n("Total viewers266", 24, 383, 1056, 648),
            n("Total viewers", 68, 424, 391, 502),
            n("266", 68, 502, 1012, 595),
            n("Viewer types", 72, 732, 393, 798),
            n("86%14%New viewersReturning viewers", 72, 846, 1008, 1026),
            n("97%3%Non-followersFollowers", 72, 1098, 1008, 1278),
            n("Gender", 24, 1362, 1056, 2283),
            n("Male72%", 72, 1851, 1008, 1977),
            n("Male", 132, 1887, 229, 1941),
            n("72%", 919, 1887, 1008, 1941),
            n("Other0%", 72, 2109, 1008, 2235),
            n("Other", 132, 2145, 248, 2199),
            n("0%", 912, 2145, 978, 2199),
            n("Age", 24, 2300, 1056, 2400),
            n("18 - 2445%", 72, 2330, 1008, 2390),
            n("18 - 24", 72, 2330, 772, 2380),
            n("45%", 916, 2330, 1008, 2380),
        ]
    }

    fn locations() -> Vec<Node> {
        vec![
            n("Locations", 24, 384, 1056, 2208),
            n("Switzerland87.3%", 72, 558, 1008, 660),
            n("Switzerland", 72, 558, 743, 612),
            n("87.3%", 887, 558, 1008, 612),
            n("Other0.4%", 72, 2058, 1008, 2160),
            n("Other", 72, 2058, 730, 2112),
            n("0.4%", 874, 2058, 978, 2112),
        ]
    }

    #[test]
    fn every_box_of_the_analysis_is_read() {
        let mut r = Reader::default();
        assert!(r.read(&overview()));
        assert!(r.read(&lower()));
        assert!(
            !r.read(&lower()),
            "the same screen again: nothing new, the end"
        );
        r.next_tab();
        r.read(&viewers());
        r.read(&locations());
        r.next_tab();
        r.read(&[n(
            "Most viewers liked this video at 0:29. Check out the moment where most viewers liked your video.",
            72, 875, 1008, 1037,
        )]);
        let i = r.done().unwrap();
        assert_eq!(i.views, Some(448.0));
        assert_eq!(i.total_play_secs, Some(3235.0));
        assert_eq!(i.avg_watch_secs, Some(6.7));
        assert_eq!(i.full_pct, Some(2.9));
        assert_eq!(i.new_followers, Some(1.0));
        assert_eq!(i.duration_secs, Some(54.08));
        assert_eq!(i.posted.as_deref(), Some("Dec 9, 2026, 8:08 PM"));
        assert_eq!(i.retention_pct, Some(12.0));
        assert_eq!(i.drop_at_secs, Some(2.0));
        assert_eq!(i.likes_peak_secs, Some(29.0));
        assert_eq!(i.traffic["For You"], 95.4);
        assert_eq!(i.traffic["Other"], 1.7);
        assert_eq!(i.traffic.len(), 2);
        assert_eq!(i.searches, ["pixelheist"]);
        assert_eq!(i.total_viewers, Some(266.0));
        assert_eq!(
            (i.new_viewers_pct, i.followers_pct),
            (Some(86.0), Some(3.0))
        );
        assert_eq!(i.gender["Male"], 72.0);
        assert_eq!(i.gender["Other"], 0.0, "Other of gender, not of traffic");
        assert_eq!(i.ages["18 - 24"], 45.0);
        assert_eq!(i.locations["Switzerland"], 87.3);
        assert_eq!(i.locations["Other"], 0.4);
    }

    #[test]
    fn a_screen_that_keeps_its_words_reads_nothing() {
        let mut r = Reader::default();
        r.read(&[]);
        assert!(r.done().is_none());
        assert_eq!(value("1.2K"), Some(1200.0));
        assert_eq!(value("0h:21m:29s"), Some(1289.0));
        assert_eq!(clock("1:05"), Some(65.0));
    }
}
