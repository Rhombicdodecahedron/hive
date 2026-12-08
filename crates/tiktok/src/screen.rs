//! The screen's XML read in one go: for screens where hive reads many things at once (a video's
//! counts) a single dump beats a round trip per element.

use hive_core::Rect;

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub class: String,
    pub text: String,
    pub desc: String,
    pub id: String,
    pub rect: Rect,
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e if e.starts_with("#x") => u32::from_str_radix(&e[2..], 16)
                .ok()
                .and_then(char::from_u32),
            e if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn attr(tag: &str, name: &str) -> String {
    let key = format!(" {name}=\"");
    tag.find(&key)
        .map(|i| {
            let v = &tag[i + key.len()..];
            unescape(&v[..v.find('"').unwrap_or(v.len())])
        })
        .unwrap_or_default()
}

/// "[x1,y1][x2,y2]".
fn bounds(b: &str) -> Option<Rect> {
    let n: Vec<i32> = b
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    let [x1, y1, x2, y2] = n[..] else { return None };
    Some(Rect {
        x: x1,
        y: y1,
        width: x2 - x1,
        height: y2 - y1,
    })
}

/// Every element with bounds, in the document's order.
pub fn nodes(xml: &str) -> Vec<Node> {
    xml.split('<')
        .filter(|t| !t.starts_with('/') && !t.starts_with('?') && t.contains(" bounds=\""))
        .filter_map(|t| {
            let tag = &t[..t.find('>').unwrap_or(t.len())];
            let class = tag.split_whitespace().next()?.to_owned();
            Some(Node {
                class,
                text: attr(tag, "text"),
                desc: attr(tag, "content-desc"),
                id: attr(tag, "resource-id"),
                rect: bounds(&attr(tag, "bounds"))?,
            })
        })
        .collect()
}

/// "684", "1,494", "12.5K", "1.2M", "4 views": a count as TikTok writes it.
pub fn count(s: &str) -> Option<u64> {
    let s = s.split_whitespace().next()?.replace([',', '\u{a0}'], "");
    let (num, times) = match s.chars().last()? {
        'K' | 'k' => (&s[..s.len() - 1], 1_000.0),
        'M' | 'm' => (&s[..s.len() - 1], 1_000_000.0),
        'B' | 'b' => (&s[..s.len() - 1], 1_000_000_000.0),
        _ => (&s[..], 1.0),
    };
    let n: f64 = num.parse().ok()?;
    (n >= 0.0).then(|| (n * times).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_come_with_their_words_and_box() {
        let xml = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>
<hierarchy rotation="0" width="1080" height="2400">
  <android.widget.FrameLayout index="0" text="" resource-id="" bounds="[0,0][1080,2400]">
    <android.widget.Button index="1" text="23" content-desc="Like video. 23 likes" resource-id="com.zhiliaoapp.musically:id/gfl" bounds="[888,1068][1080,1248]"/>
    <X.08le text="Tom &amp; Jerry &quot;GTA&quot; &#127796;" content-desc="" resource-id="com.zhiliaoapp.musically:id/desc" bounds="[36,1815][840,1923]" />
  </android.widget.FrameLayout>
</hierarchy>"#;
        let n = nodes(xml);
        assert_eq!(n.len(), 3);
        assert_eq!(n[1].class, "android.widget.Button");
        assert_eq!(n[1].desc, "Like video. 23 likes");
        assert_eq!(
            n[1].rect,
            Rect {
                x: 888,
                y: 1068,
                width: 192,
                height: 180
            }
        );
        assert_eq!(n[2].text, "Tom & Jerry \"GTA\" 🌴");
        assert!(n[2].id.ends_with(":id/desc"));
    }

    #[test]
    fn counts_read_as_tiktok_writes_them() {
        assert_eq!(count("684"), Some(684));
        assert_eq!(count("1,494"), Some(1494));
        assert_eq!(count("12.5K"), Some(12_500));
        assert_eq!(count("1.2M"), Some(1_200_000));
        assert_eq!(count("Add 1st"), None);
        assert_eq!(count("4 views"), Some(4));
        assert_eq!(count(""), None);
    }
}
