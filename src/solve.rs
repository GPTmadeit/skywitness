//! Scans a time window and scores every step against all observations.

use crate::astro;
use crate::observe::{Moment, Obs, Score, score};
use crate::weather::History;
use chrono::{DateTime, Duration, Utc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    RuledOut,
    Marginal,
    Fits,
}

pub struct Slot {
    pub t: DateTime<Utc>,
    pub scores: Vec<Score>,
    pub total: f64,
    pub verdict: Verdict,
    pub moment: Moment,
}

pub fn verdict_of(scores: &[Score]) -> (f64, Verdict) {
    let total: f64 = scores.iter().map(|s| s.value).product();
    let min = scores.iter().map(|s| s.value).fold(1.0, f64::min);
    let v = if total >= 0.5 && min >= 0.3 {
        Verdict::Fits
    } else if total >= 0.15 && min > 0.0 {
        Verdict::Marginal
    } else {
        Verdict::RuledOut
    };
    (total, v)
}

pub fn moment_at(t: DateTime<Utc>, lat: f64, lon: f64, hist: Option<&History>) -> Moment {
    let sun = astro::sun(t, lat, lon);
    let later = astro::sun(t + Duration::minutes(5), lat, lon);
    Moment { sun, sun_rising: later.elevation > sun.elevation, moon: astro::moon(t, lat, lon), wx: hist.and_then(|h| h.at(t)) }
}

pub fn evaluate(t: DateTime<Utc>, lat: f64, lon: f64, obs: &[Obs], hist: Option<&History>) -> Slot {
    let moment = moment_at(t, lat, lon, hist);
    let scores: Vec<Score> = obs.iter().map(|o| score(o, &moment)).collect();
    let (total, verdict) = verdict_of(&scores);
    Slot { t, scores, total, verdict, moment }
}

pub fn scan(from: DateTime<Utc>, to: DateTime<Utc>, step: Duration, lat: f64, lon: f64, obs: &[Obs], hist: Option<&History>) -> Vec<Slot> {
    let mut out = Vec::new();
    let mut t = from;
    while t <= to {
        out.push(evaluate(t, lat, lon, obs, hist));
        t += step;
    }
    out
}

/// A run of consecutive fitting steps.
pub struct Window {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    /// Index of the best-scoring step in the run.
    pub peak: usize,
}

pub fn windows(slots: &[Slot], step: Duration) -> Vec<Window> {
    let mut out: Vec<Window> = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    for (i, s) in slots.iter().enumerate() {
        if s.verdict == Verdict::Fits {
            open = Some(match open {
                Some((start, peak)) => (start, if s.total > slots[peak].total { i } else { peak }),
                None => (i, i),
            });
        } else if let Some((start, peak)) = open.take() {
            out.push(Window { start: slots[start].t, end: slots[i - 1].t + step, peak });
        }
    }
    if let Some((start, peak)) = open {
        out.push(Window { start: slots[start].t, end: slots[slots.len() - 1].t + step, peak });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observe::{Light, Sky};
    use crate::weather::{Hour, from_rows, utc};

    #[test]
    fn product_and_floor_decide_the_verdict() {
        let mk = |v: f64| Score { value: v, why: String::new(), checked: true };
        assert_eq!(verdict_of(&[mk(1.0), mk(0.9)]).1, Verdict::Fits);
        assert_eq!(verdict_of(&[mk(1.0), mk(0.2)]).1, Verdict::Marginal);
        assert_eq!(verdict_of(&[mk(1.0), mk(0.0)]).1, Verdict::RuledOut);
        assert_eq!(verdict_of(&[]).1, Verdict::Fits);
    }

    #[test]
    fn finds_the_one_clear_afternoon() {
        // London, three days; only the 2nd has a clear sky.
        let mut rows = Vec::new();
        for d in 1..=3u32 {
            for h in 0..24u32 {
                let cloud = if d == 2 { 5.0 } else { 100.0 };
                rows.push((utc(2025, 6, d, h), Hour { cloud: Some(cloud), ..Default::default() }));
            }
        }
        let hist = from_rows(rows);
        let obs = [Obs::Light(Light::Day), Obs::Sky(Sky::Clear)];
        let step = Duration::minutes(30);
        let slots = scan(utc(2025, 6, 1, 0), utc(2025, 6, 3, 23), step, 51.5, -0.12, &obs, Some(&hist));
        let w = windows(&slots, step);
        assert_eq!(w.len(), 1, "one daytime window on the clear day");
        assert_eq!(w[0].start.date_naive(), utc(2025, 6, 2, 0).date_naive());
        // Midsummer London daylight with the sun above 6°: roughly 04:30–19:30 UTC.
        assert!(w[0].start < utc(2025, 6, 2, 6) && w[0].end > utc(2025, 6, 2, 18));
    }
}
