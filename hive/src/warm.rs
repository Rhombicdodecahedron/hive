//! New accounts on top of the engine: the country their phone must look like it is in, and
//! their warm-up (For You scrolled every day, videos held back the first days, then spaced).

use std::collections::BTreeMap;

use hive_core::warmup::{self, Day, Posted};
use hive_core::{
    Cancel, Device, Error, Handle, Looks, REGION_SCRIPT, Serial, Verdict, country, judge,
    parse_looks,
};
use hive_tiktok::{Scroll, ScrollReport};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, Zoned};
use rand::Rng;
use serde::Serialize;

use crate::engine::Hive;
use crate::home::{Config, read_json, write_json};

/// How long the posting log keeps a video: the warm-up's limits look a week back at most.
const LOG_DAYS: i64 = 14;

/// What a phone gives away about where it is, judged for one country.
#[derive(Debug, Clone, Serialize)]
pub struct Region {
    pub country: String,
    pub looks: Looks,
    pub verdict: Verdict,
}

/// A stretch of warm-up scrolling, and what is left for a person to do that day.
#[derive(Debug, Clone, Serialize)]
pub struct WarmUp {
    pub account: Handle,
    pub day: Option<Day>,
    pub report: ScrollReport,
    pub by_hand: Vec<String>,
}

pub fn today() -> Date {
    Zoned::now().date()
}

/// The day of the warm-up `on` falls on, for an account made on `born` (1 the first day).
pub fn day_of(born: Date, on: Date) -> u32 {
    born.until(on)
        .map(|s| s.get_days().max(0) as u32 + 1)
        .unwrap_or(1)
}

/// What a person still does by hand on `day`: hive never comments, searches or follows.
pub fn by_hand(day: &Day) -> Vec<String> {
    let mut out = Vec::new();
    if !day.warming() {
        return out;
    }
    if day.comments.1 > 0 {
        out.push(format!(
            "leave {}-{} real comments yourself (about the video, not emojis)",
            day.comments.0, day.comments.1
        ));
    }
    if !day.search {
        out.push("don't search anything this week".into());
    } else {
        out.push("search Roblox dev videos now and then, and follow one or two".into());
    }
    out
}

/// The time of day `account` is scrolled for its warm-up on `date`: between 16:00 and 22:00,
/// its own each day (a person doesn't open TikTok at the same minute every day). The same for
/// a given account and day, so a restart doesn't move it.
pub fn slot(account: &Handle, date: Date) -> jiff::civil::Time {
    // FNV-1a: stable from one build to the next, unlike std's hasher
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{account}{date}").bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    let m = h % 360;
    jiff::civil::time(16 + (m / 60) as i8, (m % 60) as i8, 0, 0)
}

type Log = BTreeMap<Handle, Vec<Timestamp>>;

impl Hive {
    /// Where `serial` looks like it is, judged for the country `code` ("US").
    pub fn region(&self, serial: &Serial, code: &str) -> Result<Region, Error> {
        let c = country(code).ok_or_else(|| {
            Error::Invalid(format!(
                "{code} isn't a country hive knows: US, GB (UK), CA or AU"
            ))
        })?;
        let looks = parse_looks(&self.device(serial).shell(REGION_SCRIPT)?);
        Ok(Region {
            country: c.code.into(),
            verdict: judge(&looks, &c),
            looks,
        })
    }

    /// The phone checked for `account`'s country, when it has one.
    pub(crate) fn region_for(
        &self,
        serial: &Serial,
        account: &Handle,
        config: &Config,
    ) -> Result<Option<Region>, Error> {
        match config
            .accounts
            .get(account)
            .and_then(|a| a.country.as_ref())
        {
            Some(code) => self.region(serial, code).map(Some),
            None => Ok(None),
        }
    }

    /// The day of its warm-up `account` is on, for an account hive saw made.
    pub fn warm_day(&self, account: &Handle, config: &Config) -> Option<Day> {
        let born = config.accounts.get(account)?.born?;
        Some(Day::of(day_of(born, today())))
    }

    fn posted_log(&self) -> Log {
        read_json(&self.home.posted_file()).unwrap_or_default()
    }

    /// A video of `account` went up just now.
    pub(crate) fn log_post(&self, account: &Handle) {
        let mut log = self.posted_log();
        let now = Timestamp::now();
        let oldest = now - SignedDuration::from_hours(24 * LOG_DAYS);
        for times in log.values_mut() {
            times.retain(|t| *t > oldest);
        }
        log.entry(account.clone()).or_default().push(now);
        log.retain(|_, t| !t.is_empty());
        let _ = write_json(&self.home.posted_file(), &log);
    }

    fn posted(&self, account: &Handle) -> Posted {
        let log = self.posted_log();
        let times = log.get(account).cloned().unwrap_or_default();
        let now = Zoned::now();
        let week_ago = now.timestamp() - SignedDuration::from_hours(24 * 7);
        let tz = now.time_zone().clone();
        Posted {
            today: times
                .iter()
                .filter(|t| t.to_zoned(tz.clone()).date() == now.date())
                .count() as u32,
            week: times.iter().filter(|t| **t > week_ago).count() as u32,
            hours_since_last: times
                .iter()
                .max()
                .map(|t| now.timestamp().duration_since(*t).as_secs_f64() / 3600.0),
        }
    }

    /// Whether `account` may post now, as its warm-up has it.
    pub(crate) fn hold(&self, account: &Handle, config: &Config) -> Result<(), Error> {
        let Some(day) = self.warm_day(account, config) else {
            return Ok(());
        };
        warmup::may_post(account.as_str(), day.day, self.posted(account)).map_err(Error::Held)
    }

    /// Whether `account` may post now, said for a person.
    pub fn may_post_now(&self, account: &Handle, config: &Config) -> Result<(), String> {
        self.hold(account, config).map_err(|e| e.to_string())
    }

    /// The scrolling before and after a post, while the warm-up asks for it.
    pub(crate) fn around_post(&self, account: &Handle, config: &Config) -> Option<Scroll> {
        let day = self.warm_day(account, config)?;
        (day.around_post > 0).then(|| Scroll {
            minutes: f64::from(day.around_post),
            likes: rand::rng().random_range(0..=2),
        })
    }

    /// The day `account` was last scrolled for its warm-up.
    pub fn warmed_on(&self, account: &Handle) -> Option<Date> {
        let log: BTreeMap<Handle, Date> = read_json(&self.home.warmed_file()).unwrap_or_default();
        log.get(account).copied()
    }

    fn warmed(&self, account: &Handle) {
        let mut log: BTreeMap<Handle, Date> =
            read_json(&self.home.warmed_file()).unwrap_or_default();
        log.insert(account.clone(), today());
        let _ = write_json(&self.home.warmed_file(), &log);
    }

    /// Scroll For You on `account` for its warm-up: today's minutes and likes unless given.
    pub fn warm_up(
        &self,
        account: &Handle,
        only: Option<&Serial>,
        minutes: Option<f64>,
        likes: Option<u32>,
        cancel: &Cancel,
        say: &mut dyn FnMut(&str),
    ) -> Result<WarmUp, Error> {
        let config = self.config().map_err(|e| Error::Invalid(e.to_string()))?;
        let day = self.warm_day(account, &config);
        // an account hive didn't see made still gets an ordinary scroll
        let plan_day = day.unwrap_or_else(|| Day::of(warmup::LAST_DAY + 1));
        let mut rng = rand::rng();
        let plan = Scroll {
            minutes: minutes.unwrap_or_else(|| {
                f64::from(rng.random_range(plan_day.minutes.0..=plan_day.minutes.1))
            }),
            likes: likes.unwrap_or_else(|| rng.random_range(plan_day.likes.0..=plan_day.likes.1)),
        };
        if let Some(d) = &day {
            say(&d.summary());
        }
        say(&format!(
            "scrolling For You for {:.0} min, {} likes at most",
            plan.minutes, plan.likes
        ));
        let report = self.on_account_phone(account, only, false, cancel, say, |tt| {
            tt.scroll_for_you(plan)
        })?;
        if report.problems.is_empty() {
            self.warmed(account);
        }
        Ok(WarmUp {
            account: account.clone(),
            by_hand: day.as_ref().map(by_hand).unwrap_or_default(),
            day,
            report,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_count_from_one() {
        let born = jiff::civil::date(2026, 12, 16);
        assert_eq!(day_of(born, born), 1);
        assert_eq!(day_of(born, jiff::civil::date(2026, 12, 19)), 4);
        assert_eq!(day_of(born, jiff::civil::date(2027, 1, 15)), 31);
        assert_eq!(day_of(born, jiff::civil::date(2026, 12, 1)), 1);
    }

    #[test]
    fn a_time_of_its_own_each_day_in_the_afternoon_or_evening() {
        let h = Handle::new("noobtodev").unwrap();
        let d = jiff::civil::date(2026, 12, 16);
        let t = slot(&h, d);
        assert_eq!(t, slot(&h, d), "the same after a restart");
        assert!(t >= jiff::civil::time(16, 0, 0, 0) && t < jiff::civil::time(22, 0, 0, 0));
        let week: Vec<_> = (0..7)
            .map(|i| slot(&h, d + jiff::Span::new().days(i)))
            .collect();
        assert!(
            week.iter().any(|x| *x != t),
            "not the same minute every day"
        );
    }

    #[test]
    fn what_stays_for_a_person() {
        assert!(
            by_hand(&Day::of(1))
                .iter()
                .any(|l| l.contains("don't search"))
        );
        assert!(by_hand(&Day::of(3))[0].starts_with("leave 2-3 real comments"));
        assert!(by_hand(&Day::of(40)).is_empty());
    }
}
