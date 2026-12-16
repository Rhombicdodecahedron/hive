//! Whether a phone looks like it is where an account's audience is. TikTok shows a video first
//! to people near where it was posted from, judged by the phone's network, SIM, time zone and
//! language: an account meant for the United States, posted from Switzerland, gets a German
//! audience. So an account can say which country it is for, and its phone is checked before
//! TikTok opens on it.

use serde::Serialize;

/// Everything [`Looks`] holds, in ONE `adb shell`, filtered on the phone. Sections split by "@@".
/// A VPN is a connected network (a `NetworkAgentInfo` line) carrying VPN: the system UI always
/// has a request listening for one, with the same words, which isn't a VPN.
pub const REGION_SCRIPT: &str = "settings get system system_locales; getprop persist.sys.locale; \
echo @@; getprop persist.sys.timezone; echo @@; getprop gsm.sim.state; echo @@; \
settings get global mobile_data; echo @@; settings get secure location_mode; echo @@; \
settings get global bluetooth_on; echo @@; \
ip -o link | grep -oE ': (tun|wg|ppp)[0-9]+' ; \
dumpsys connectivity | grep -E '^ *NetworkAgentInfo' | grep -cE 'Transports: [A-Z|]*VPN'";

/// What a phone gives away about where it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Looks {
    /// Its first language ("en-US").
    pub locale: String,
    pub time_zone: String,
    /// A SIM card is in: TikTok reads the country off it.
    pub sim: bool,
    pub mobile_data: Option<bool>,
    pub location: Option<bool>,
    pub bluetooth: Option<bool>,
    /// A VPN (or a proxy app working as one) carries its traffic.
    pub vpn: bool,
}

fn on(text: &str) -> Option<bool> {
    match text.trim() {
        "" | "null" => None,
        "0" => Some(false),
        _ => Some(true),
    }
}

pub fn parse_looks(out: &str) -> Looks {
    let mut parts: Vec<&str> = out.split("@@").collect();
    parts.resize(7, "");
    let locale = parts[0]
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "null")
        .find_map(|l| l.split(',').next())
        .unwrap_or("")
        .to_owned();
    // "ABSENT", "ABSENT,ABSENT" with two slots, "LOADED" or "READY" with a card in one
    let sim = parts[2]
        .split(',')
        .map(str::trim)
        .any(|s| matches!(s, "READY" | "LOADED" | "PIN_REQUIRED" | "PUK_REQUIRED"));
    let tunnels = parts[6].lines().map(str::trim).any(|l| l.starts_with(':'));
    let vpn_networks = parts[6]
        .lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .next_back()
        .unwrap_or(0);
    Looks {
        locale,
        time_zone: parts[1].trim().to_owned(),
        sim,
        mobile_data: on(parts[3]),
        location: on(parts[4]),
        bluetooth: on(parts[5]),
        vpn: tunnels || vpn_networks > 0,
    }
}

/// A country an account can be for: its two letters, the language its phone should have, and
/// how its time zones start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Country {
    pub code: &'static str,
    pub name: &'static str,
    pub locale: &'static str,
    pub zones: &'static [&'static str],
}

pub const COUNTRIES: [Country; 4] = [
    Country {
        code: "US",
        name: "the United States",
        locale: "en-US",
        zones: &[
            "America/New_York",
            "America/Chicago",
            "America/Denver",
            "America/Phoenix",
            "America/Los_Angeles",
            "America/Anchorage",
            "America/Detroit",
            "America/Indiana",
            "America/Kentucky",
            "America/Boise",
            "Pacific/Honolulu",
        ],
    },
    Country {
        code: "GB",
        name: "the United Kingdom",
        locale: "en-GB",
        zones: &["Europe/London"],
    },
    Country {
        code: "CA",
        name: "Canada",
        locale: "en-CA",
        zones: &[
            "America/Toronto",
            "America/Vancouver",
            "America/Edmonton",
            "America/Winnipeg",
            "America/Halifax",
            "America/St_Johns",
            "America/Regina",
        ],
    },
    Country {
        code: "AU",
        name: "Australia",
        locale: "en-AU",
        zones: &["Australia/"],
    },
];

/// The country for "US", "us", "UK", "GB"…
pub fn country(code: &str) -> Option<Country> {
    let code = code.trim().to_ascii_uppercase();
    let code = if code == "UK" { "GB".into() } else { code };
    COUNTRIES.into_iter().find(|c| c.code == code)
}

/// What on the phone gives away that it isn't in `country`, each with what to do. `blocking`
/// keeps TikTok closed on the account (one of them is enough for TikTok to place it at home);
/// `advice` is what the guides ask for too, but doesn't place the phone by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub blocking: Vec<String>,
    pub advice: Vec<String>,
}

impl Verdict {
    pub fn ok(&self) -> bool {
        self.blocking.is_empty()
    }
}

pub fn judge(looks: &Looks, country: &Country) -> Verdict {
    let mut v = Verdict::default();
    if !looks.vpn {
        v.blocking.push(format!(
            "no VPN or proxy is on: turn it on ({}) before TikTok opens",
            country.name
        ));
    }
    if looks.sim {
        v.blocking
            .push("a SIM card is in: take it out, TikTok reads its country".into());
    }
    if looks.location == Some(true) {
        v.blocking.push(
            "location is on: turn it off in Settings, it tells TikTok where the phone is".into(),
        );
    }
    let zone_ok = country
        .zones
        .iter()
        .any(|z| looks.time_zone == *z || (z.ends_with('/') && looks.time_zone.starts_with(z)))
        || (country.code == "US"
            && [
                "America/Indiana/",
                "America/Kentucky/",
                "America/North_Dakota/",
            ]
            .iter()
            .any(|p| looks.time_zone.starts_with(p)));
    if !zone_ok {
        v.blocking.push(format!(
            "the time zone is {}: set one of {} by hand (automatic time zone off)",
            if looks.time_zone.is_empty() {
                "unknown"
            } else {
                &looks.time_zone
            },
            country.name
        ));
    }
    if !looks.locale.eq_ignore_ascii_case(country.locale) {
        v.advice.push(format!(
            "the phone's language is {}: make {} the first one",
            if looks.locale.is_empty() {
                "unknown"
            } else {
                &looks.locale
            },
            country.locale
        ));
    }
    if looks.mobile_data == Some(true) {
        v.advice.push("mobile data is on: turn it off".into());
    }
    if looks.bluetooth == Some(true) {
        v.advice.push("Bluetooth is on: turn it off".into());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    // what a Swiss phone without a SIM answered, and the same phone set up for the US
    const SWISS: &str = "fr-CH,en-AS\nfr-CH\n@@\nEurope/Zurich\n@@\nABSENT,ABSENT\n@@\n1\n@@\n0\n\
                         @@\n0\n@@\n0\n";
    const AMERICAN: &str = "en-US\n\n@@\nAmerica/Los_Angeles\n@@\nABSENT\n@@\n0\n@@\n0\n@@\n0\n\
                            @@\n: tun0\n1\n";

    #[test]
    fn a_swiss_phone_isnt_taken_for_an_american_one() {
        let looks = parse_looks(SWISS);
        assert_eq!(looks.locale, "fr-CH");
        assert!(!looks.sim);
        assert!(!looks.vpn);
        let v = judge(&looks, &country("us").unwrap());
        assert!(!v.ok());
        assert!(v.blocking[0].starts_with("no VPN"));
        assert!(v.blocking.iter().any(|b| b.contains("Europe/Zurich")));
        assert!(v.advice.iter().any(|a| a.contains("mobile data")));
    }

    #[test]
    fn a_phone_set_up_for_the_us_passes() {
        let looks = parse_looks(AMERICAN);
        assert!(looks.vpn);
        let v = judge(&looks, &country("US").unwrap());
        assert!(v.ok(), "{v:?}");
        assert!(v.advice.is_empty(), "{v:?}");
    }

    #[test]
    fn the_kernels_own_tunnels_arent_a_vpn() {
        // every Android has tunl0 and tunnel6; only tunN, wgN or pppN carry a VPN
        let looks = parse_looks("@@\n@@\n@@\n@@\n@@\n@@\n0\n");
        assert!(!looks.vpn);
        assert_eq!(country("uk").unwrap().code, "GB");
        assert!(country("CH").is_none());
    }

    #[test]
    fn a_sim_or_location_places_the_phone() {
        let looks = Looks {
            sim: true,
            location: Some(true),
            vpn: true,
            time_zone: "America/Indiana/Indianapolis".into(),
            locale: "en-US".into(),
            ..Looks::default()
        };
        let v = judge(&looks, &country("US").unwrap());
        assert_eq!(v.blocking.len(), 2, "{v:?}");
        assert!(parse_looks("@@\n@@\nLOADED,ABSENT\n@@\n@@\n@@\n@@\n").sim);
    }
}
