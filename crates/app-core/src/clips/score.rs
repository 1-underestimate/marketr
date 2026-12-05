//! A post's engagement score: the X Score extension's formula, from the
//! counts a post shows.
//!
//! Ported from `calculateScore` in `score.js` of the X Score browser
//! extension (the owner's own work, MIT; the notice is in
//! `THIRD_PARTY_NOTICES.md`). The weights and the steps are written as they
//! are there, in the same order, so the sums come out the same to the last
//! bit; `score/parity.json` holds what the original gives for a table of
//! inputs and `score/parity.mjs` makes and checks it with node. The page
//! script of the post buttons (web-pane, `post_clip/core.js`) carries the
//! same formula in JavaScript for the number shown on a post.
//!
//! What the extension's popup shows besides the total (the breakdown, the
//! text's hashtags and mentions) is not ported: nothing here shows it.

use std::fmt;

/// The weights of each action (`WEIGHTS` in score.js).
const REPLY_WITH_ENGAGEMENT: f64 = 75.0;
const REPLY: f64 = 13.5;
const PROFILE_CLICK_ENGAGEMENT: f64 = 12.0;
const CONVERSATION_ENGAGEMENT: f64 = 11.0;
const DWELL: f64 = 10.0;
const REPOST: f64 = 1.0;
const FAVORITE: f64 = 0.5;
const VIDEO_VIEW: f64 = 0.005;
/// The boost of a verified author (`PREMIUM_BOOST.outNetwork`: score.js
/// assumes out of network).
const VERIFIED_BOOST: f64 = 2.0;
/// The impressions assumed at least (`Math.max(views, 1000)`).
const BASELINE_VIEWS: f64 = 1000.0;
/// The text length that counts as one full post (`length / 280`).
const FULL_POST_CHARS: f64 = 280.0;

/// What the formula reads of a post.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScoreInput {
    /// The length of the post's text as JavaScript counts it (UTF-16
    /// units; see [`js_length`]).
    pub text_units: u64,
    pub likes: u64,
    pub replies: u64,
    pub reposts: u64,
    /// 0 when the page shows none.
    pub views: u64,
    pub has_media: bool,
    pub has_video: bool,
    /// The author has the verified mark.
    pub verified: bool,
}

/// A score as X Score shows it: rounded to hundredths (`1.23`), kept as
/// hundredths so it compares and sorts exactly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EngagementScore(u32);

impl EngagementScore {
    /// The largest score the formula can give: every share at its cap of
    /// 1, times the verified boost.
    pub const MAX: EngagementScore = EngagementScore(24_601);

    pub fn from_hundredths(hundredths: u32) -> Option<EngagementScore> {
        (hundredths <= Self::MAX.0).then_some(EngagementScore(hundredths))
    }

    pub fn hundredths(self) -> u32 {
        self.0
    }

    pub fn as_f64(self) -> f64 {
        f64::from(self.0) / 100.0
    }

    /// Reads `1.23`, `0.5`, `12` (as a note's `score:` holds it): digits,
    /// at most two after a point, within [`EngagementScore::MAX`].
    pub fn parse(text: &str) -> Option<EngagementScore> {
        let text = text.trim();
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || whole.len() > 3 || fraction.len() > 2 || !digits(whole) || !digits(fraction) {
            return None;
        }
        if text.contains('.') && fraction.is_empty() {
            return None;
        }
        let whole: u32 = whole.parse().ok()?;
        let fraction: u32 = if fraction.is_empty() {
            0
        } else {
            format!("{fraction:0<2}").parse().ok()?
        };
        Self::from_hundredths(whole * 100 + fraction)
    }
}

/// `1.23`: two decimals always, as X Score's badge (`toFixed(2)`).
impl fmt::Display for EngagementScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02}", self.0 / 100, self.0 % 100)
    }
}

/// The length of `text` as JavaScript's `text.length` counts it: UTF-16
/// units, so an emoji outside the basic plane counts two.
pub fn js_length(text: &str) -> u64 {
    text.encode_utf16().count() as u64
}

/// The score of a post (`calculateScore(...).total`); `None` for a post
/// without text, pictures or a video, which X Score does not score
/// (`hasContent`).
pub fn engagement_score(input: &ScoreInput) -> Option<EngagementScore> {
    if input.text_units == 0 && !input.has_media && !input.has_video {
        return None;
    }
    // Counts above 2^53 lose their last digits, as in JavaScript.
    let (likes, replies, reposts, views) =
        (input.likes as f64, input.replies as f64, input.reposts as f64, input.views as f64);
    let length = input.text_units as f64;
    let engagement_rate = if views > 0.0 { (likes + replies + reposts) / views } else { 0.0 };
    let baseline = views.max(BASELINE_VIEWS);
    let favorite = (likes / baseline).min(1.0);
    let reply = (replies / baseline).min(1.0);
    let repost = (reposts / baseline).min(1.0);
    let reply_with_engagement = ((replies * 0.1) / baseline).min(1.0);
    let conversation_engagement = ((replies * 0.05) / baseline).min(1.0);
    let dwell = ((length / FULL_POST_CHARS) * (engagement_rate * 10.0)).min(1.0);
    let video_view = if input.has_video { (views * 0.3 / baseline).min(1.0) } else { 0.0 };
    let profile_click_engagement = ((likes * 0.02) / baseline).min(1.0);
    // Summed in the order score.js fills its breakdown.
    let mut score = 0.0;
    for contribution in [
        reply_with_engagement * REPLY_WITH_ENGAGEMENT,
        reply * REPLY,
        profile_click_engagement * PROFILE_CLICK_ENGAGEMENT,
        conversation_engagement * CONVERSATION_ENGAGEMENT,
        dwell * DWELL,
        repost * REPOST,
        favorite * FAVORITE,
        video_view * VIDEO_VIEW,
    ] {
        score += contribution;
    }
    let boost = if input.verified { VERIFIED_BOOST } else { 1.0 };
    let final_score = score * boost;
    // `Math.round(finalScore * 100) / 100`; the score is never negative,
    // where Math.round and f64::round agree.
    let hundredths = (final_score * 100.0).round();
    EngagementScore::from_hundredths(hundredths.clamp(0.0, f64::from(EngagementScore::MAX.0)) as u32)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// The table `score/parity.mjs` wrote from the original score.js.
    const PARITY: &str = include_str!("score/parity.json");

    fn input_of(row: &Value) -> ScoreInput {
        let input = &row["input"];
        let count = |key: &str| input[key].as_u64().unwrap_or_else(|| panic!("{key} in {row}"));
        ScoreInput {
            text_units: js_length(input["text"].as_str().unwrap()),
            likes: count("likes"),
            replies: count("replies"),
            reposts: count("reposts"),
            views: count("views"),
            has_media: input["hasMedia"].as_bool().unwrap(),
            has_video: input["hasVideo"].as_bool().unwrap(),
            verified: input["isVerified"].as_bool().unwrap(),
        }
    }

    #[test]
    fn the_port_gives_what_score_js_gives_on_the_whole_table() {
        let table: Value = serde_json::from_str(PARITY).unwrap();
        let rows = table["rows"].as_array().unwrap();
        assert!(rows.len() >= 30, "the table holds {} rows", rows.len());
        for row in rows {
            let name = row["name"].as_str().unwrap();
            let ours = engagement_score(&input_of(row)).map(|score| score.to_string());
            let theirs = row["total"].as_f64().map(|total| format!("{total:.2}"));
            assert_eq!(ours, theirs, "{name}");
            // The length JavaScript counted is the one counted here.
            assert_eq!(js_length(row["input"]["text"].as_str().unwrap()), row["length"].as_u64().unwrap(), "{name}");
        }
    }

    #[test]
    fn a_score_reads_back_as_written() {
        for (text, hundredths) in [("0.00", 0), ("1.23", 123), ("0.5", 50), ("12", 1200), ("246.01", 24_601)] {
            let score = EngagementScore::parse(text).unwrap();
            assert_eq!(score.hundredths(), hundredths, "{text}");
            assert_eq!(EngagementScore::parse(&score.to_string()), Some(score));
        }
        for bad in ["", ".", "1.", ".5", "1.234", "-1", "1e2", "246.02", "abc", "1,5", "1000"] {
            assert_eq!(EngagementScore::parse(bad), None, "{bad}");
        }
        assert_eq!(EngagementScore::from_hundredths(7).unwrap().to_string(), "0.07");
    }

    #[test]
    fn nothing_to_read_has_no_score() {
        assert_eq!(engagement_score(&ScoreInput::default()), None);
        let media = ScoreInput { has_media: true, ..Default::default() };
        assert_eq!(engagement_score(&media).map(|s| s.to_string()).as_deref(), Some("0.00"));
    }
}
