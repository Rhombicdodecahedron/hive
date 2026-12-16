//! A new account's first weeks, so TikTok takes it for a person and shows its videos: how long
//! to scroll each day, how many likes, when its first video may go up and how often the next
//! ones may follow. The numbers are the ones campaigns give their creators (BloxClips' warm-up
//! guide): an account that skips them gets a few dozen views a video, for good.

use serde::Serialize;

/// From this day on the account may post (days count from 1, the day it was made).
pub const FIRST_POST_DAY: u32 = 4;
/// The warm-up's own limits stop after this day: the account is an ordinary one.
pub const LAST_DAY: u32 = 30;
/// Hours between two videos while the warm-up lasts.
pub const GAP_HOURS: f64 = 6.0;
/// The most videos in seven days in the second week.
pub const WEEK_TWO_MAX: u32 = 10;

/// What one day of the warm-up asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Day {
    /// 1 the day the account was made.
    pub day: u32,
    /// Minutes of scrolling "For You", at random between the two.
    pub minutes: (u32, u32),
    /// Likes in that time.
    pub likes: (u32, u32),
    /// Comments a person leaves by hand: hive never writes one, a made-up comment is what
    /// gets an account taken for a bot.
    pub comments: (u32, u32),
    /// Searching is allowed (in the first week it gets a new account "cooked").
    pub search: bool,
    /// The most videos that day; `None` once the warm-up is over.
    pub posts: Option<u32>,
    /// Minutes of scrolling right before a video goes up, and again right after.
    pub around_post: u32,
}

impl Day {
    pub fn of(day: u32) -> Self {
        let day = day.max(1);
        let (minutes, likes, comments, search, posts, around_post) = match day {
            1 => ((15, 20), (0, 2), (0, 0), false, Some(0), 0),
            2 => ((15, 20), (4, 5), (1, 2), false, Some(0), 0),
            3 => ((15, 20), (4, 6), (2, 3), false, Some(0), 0),
            4..=7 => ((20, 25), (4, 6), (2, 3), false, Some(1), 10),
            8..=14 => ((20, 25), (4, 6), (1, 3), true, Some(2), 10),
            15..=LAST_DAY => ((20, 25), (3, 6), (0, 2), true, Some(3), 0),
            _ => ((20, 25), (3, 6), (0, 2), true, None, 0),
        };
        Self {
            day,
            minutes,
            likes,
            comments,
            search,
            posts,
            around_post,
        }
    }

    pub fn warming(&self) -> bool {
        self.day <= LAST_DAY
    }

    /// What the day asks of a person, in a line.
    pub fn summary(&self) -> String {
        let mut s = format!(
            "day {}: {}-{} min of For You, {}-{} likes",
            self.day, self.minutes.0, self.minutes.1, self.likes.0, self.likes.1
        );
        if self.comments.1 > 0 {
            s += &format!(
                ", {}-{} real comments by you",
                self.comments.0, self.comments.1
            );
        } else if self.day == 1 {
            s += ", no comment";
        }
        if !self.search {
            s += ", no search";
        }
        match self.posts {
            Some(0) => s += &format!(", first video on day {FIRST_POST_DAY}"),
            Some(1) => s += ", 1 video at most",
            Some(n) => s += &format!(", {n} videos at most, {GAP_HOURS} h apart"),
            None => {}
        }
        s
    }
}

/// The videos the account already posted, as hive counts them.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Posted {
    /// Today (the phone's day).
    pub today: u32,
    /// In the last seven days, today included.
    pub week: u32,
    /// Hours since the last one, if there was one.
    pub hours_since_last: Option<f64>,
}

/// Whether the account may post now, on `day` of its warm-up; else what to wait for.
pub fn may_post(handle: &str, day: u32, posted: Posted) -> Result<(), String> {
    let d = Day::of(day);
    let Some(max) = d.posts else {
        return Ok(());
    };
    if max == 0 {
        return Err(format!(
            "@{handle} is on day {} of its warm-up: its first video waits for day \
             {FIRST_POST_DAY}, keep scrolling until then",
            d.day
        ));
    }
    if posted.today >= max {
        return Err(format!(
            "@{handle} already posted {} today, the most on day {} of its warm-up: the next \
             one tomorrow",
            posted.today, d.day
        ));
    }
    if (8..=14).contains(&d.day) && posted.week >= WEEK_TWO_MAX {
        return Err(format!(
            "@{handle} posted {} videos in seven days, the most in the second week of its \
             warm-up",
            posted.week
        ));
    }
    if let Some(h) = posted.hours_since_last
        && h < GAP_HOURS
    {
        return Err(format!(
            "@{handle}'s last video went up {h:.1} h ago: {GAP_HOURS} h between two while it \
             warms up"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_days_of_scrolling_before_the_first_video() {
        for day in 1..FIRST_POST_DAY {
            let e = may_post("acc", day, Posted::default()).unwrap_err();
            assert!(e.contains("waits for day 4"), "{e}");
        }
        assert!(may_post("acc", 4, Posted::default()).is_ok());
        assert_eq!(Day::of(1).comments, (0, 0));
        assert!(!Day::of(7).search);
        assert!(Day::of(8).search);
    }

    #[test]
    fn one_a_day_the_first_week_then_more_six_hours_apart() {
        let once = Posted {
            today: 1,
            week: 1,
            hours_since_last: Some(8.0),
        };
        assert!(may_post("acc", 5, once).is_err());
        assert!(may_post("acc", 9, once).is_ok());
        let soon = Posted {
            hours_since_last: Some(2.5),
            ..once
        };
        assert!(may_post("acc", 9, soon).unwrap_err().contains("2.5 h ago"));
        let busy_week = Posted {
            today: 0,
            week: 10,
            hours_since_last: Some(20.0),
        };
        assert!(may_post("acc", 12, busy_week).is_err());
        assert!(may_post("acc", 20, busy_week).is_ok());
    }

    #[test]
    fn past_the_warm_up_nothing_holds_a_video() {
        let lots = Posted {
            today: 9,
            week: 40,
            hours_since_last: Some(0.1),
        };
        assert!(may_post("acc", LAST_DAY + 1, lots).is_ok());
        assert!(!Day::of(LAST_DAY + 1).warming());
        assert_eq!(Day::of(0).day, 1);
    }

    #[test]
    fn a_day_said_in_a_line() {
        assert_eq!(
            Day::of(2).summary(),
            "day 2: 15-20 min of For You, 4-5 likes, 1-2 real comments by you, no search, \
             first video on day 4"
        );
        assert!(
            Day::of(9)
                .summary()
                .ends_with("2 videos at most, 6 h apart")
        );
    }
}
