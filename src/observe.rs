//! Observations (what you can see in the footage) and how well a moment fits each one.
//! Every check returns a score in 0..=1 with a short reason. Scores are soft on purpose:
//! measurements from footage are rough, and the weather record is a grid model.

use crate::astro::{Horizontal, Moon, angle_diff};
use crate::weather::Wx;
use anyhow::{Result, bail};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Day,
    Golden,
    Sunrise,
    Sunset,
    Twilight,
    Night,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sky {
    Clear,
    Partly,
    Overcast,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground {
    Dry,
    Wet,
    Snow,
    NoSnow,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Falling {
    Rain,
    Snow,
    Nothing,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wind {
    Calm,
    Breezy,
    Strong,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    New,
    Crescent,
    Quarter,
    Gibbous,
    Full,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Obs {
    Light(Light),
    Sky(Sky),
    Shadows(bool),
    /// Compass bearing the shadows point toward, tolerance.
    ShadowBearing(f64, f64),
    /// Shadow length ÷ object height, tolerance in degrees of sun elevation.
    ShadowRatio(f64, f64),
    SunBearing(f64, f64),
    SunElevation(f64, f64),
    Ground(Ground),
    Falling(Falling),
    Fog(bool),
    WindFrom(f64, f64),
    Wind(Wind),
    TempAbove(f64),
    TempBelow(f64),
    MoonUp(bool),
    MoonPhase(Phase, Option<bool>),
    MoonBearing(f64, f64),
    MoonElevation(f64, f64),
}

impl Obs {
    pub fn needs_weather(&self) -> bool {
        matches!(self, Obs::Sky(_) | Obs::Shadows(_) | Obs::Ground(_) | Obs::Falling(_) | Obs::Fog(_) | Obs::WindFrom(..) | Obs::Wind(_) | Obs::TempAbove(_) | Obs::TempBelow(_))
    }
}

impl fmt::Display for Obs {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Obs::Light(l) => write!(f, "light: {}", format!("{l:?}").to_lowercase()),
            Obs::Sky(s) => write!(f, "sky: {}", format!("{s:?}").to_lowercase()),
            Obs::Shadows(b) => write!(f, "{}", if *b { "sharp shadows" } else { "no shadows (diffuse light)" }),
            Obs::ShadowBearing(b, t) => write!(f, "shadows point {b:.0}° ±{t:.0}"),
            Obs::ShadowRatio(r, t) => write!(f, "shadow/height {r:.2} (sun {:.1}° ±{t:.1})", ratio_to_elevation(*r)),
            Obs::SunBearing(b, t) => write!(f, "sun toward {b:.0}° ±{t:.0}"),
            Obs::SunElevation(e, t) => write!(f, "sun {e:.1}° up ±{t:.1}"),
            Obs::Ground(g) => write!(f, "ground: {}", match g {
                Ground::Dry => "dry",
                Ground::Wet => "wet",
                Ground::Snow => "snow lying",
                Ground::NoSnow => "no snow",
            }),
            Obs::Falling(x) => write!(f, "falling: {}", format!("{x:?}").to_lowercase()),
            Obs::Fog(b) => write!(f, "{}", if *b { "fog" } else { "no fog" }),
            Obs::WindFrom(d, t) => write!(f, "wind from {d:.0}° ±{t:.0}"),
            Obs::Wind(w) => write!(f, "wind: {}", format!("{w:?}").to_lowercase()),
            Obs::TempAbove(t) => write!(f, "warmer than {t:.0} °C"),
            Obs::TempBelow(t) => write!(f, "colder than {t:.0} °C"),
            Obs::MoonUp(b) => write!(f, "moon {}", if *b { "in the sky" } else { "not up" }),
            Obs::MoonPhase(p, w) => write!(f, "moon {}{}", match w {
                Some(true) => "waxing ",
                Some(false) => "waning ",
                None => "",
            }, format!("{p:?}").to_lowercase()),
            Obs::MoonBearing(b, t) => write!(f, "moon toward {b:.0}° ±{t:.0}"),
            Obs::MoonElevation(e, t) => write!(f, "moon {e:.1}° up ±{t:.1}"),
        }
    }
}

pub fn ratio_to_elevation(r: f64) -> f64 {
    (1.0 / r).atan().to_degrees()
}

/// 1 when `diff <= tol`, falling linearly to 0 at `3 * tol`.
fn near(diff: f64, tol: f64) -> f64 {
    let tol = tol.max(1e-9);
    if diff <= tol { 1.0 } else { (1.0 - (diff - tol) / (2.0 * tol)).max(0.0) }
}
/// 1 at or above `at`, 0 at or below `at - soft`.
fn above(x: f64, at: f64, soft: f64) -> f64 {
    ((x - (at - soft)) / soft).clamp(0.0, 1.0)
}
/// 1 at or below `at`, 0 at or above `at + soft`.
fn below(x: f64, at: f64, soft: f64) -> f64 {
    (((at + soft) - x) / soft).clamp(0.0, 1.0)
}
/// 1 inside `[lo, hi]`, 0 beyond `soft` outside.
fn within(x: f64, lo: f64, hi: f64, soft: f64) -> f64 {
    above(x, lo, soft).min(below(x, hi, soft))
}

/// Everything known about one moment.
pub struct Moment {
    pub sun: Horizontal,
    pub sun_rising: bool,
    pub moon: Moon,
    pub wx: Option<Wx>,
}

pub struct Score {
    pub value: f64,
    pub why: String,
    /// False when the data needed for this check was missing (the score is then neutral).
    pub checked: bool,
}

fn s(value: f64, why: String) -> Score {
    Score { value, why, checked: true }
}
fn unknown(what: &str) -> Score {
    Score { value: 1.0, why: format!("no {what} in the weather record"), checked: false }
}

const RAIN_CODES: &[f64] = &[51., 53., 55., 56., 57., 61., 63., 65., 66., 67., 80., 81., 82., 95., 96., 99.];
const SNOW_CODES: &[f64] = &[71., 73., 75., 77., 85., 86.];

pub fn score(o: &Obs, m: &Moment) -> Score {
    let sun = m.sun;
    let el = sun.elevation;
    let w = m.wx.as_ref();
    macro_rules! wx {
        ($field:ident, $what:expr) => {
            match w.and_then(|w| w.$field) {
                Some(v) => v,
                None => return unknown($what),
            }
        };
    }
    match o {
        Obs::Light(l) => {
            let v = match l {
                Light::Day => above(el, 6.0, 4.0),
                Light::Golden => within(el, -4.0, 8.0, 3.0),
                Light::Sunrise => within(el, -4.0, 8.0, 3.0) * if m.sun_rising { 1.0 } else { 0.0 },
                Light::Sunset => within(el, -4.0, 8.0, 3.0) * if m.sun_rising { 0.0 } else { 1.0 },
                Light::Twilight => within(el, -12.0, -0.5, 2.5),
                Light::Night => below(el, -12.0, 4.0),
            };
            s(v, format!("sun {el:+.1}° {}", if m.sun_rising { "rising" } else { "setting" }))
        }
        Obs::Sky(k) => {
            let c = wx!(cloud, "cloud cover");
            let v = match k {
                Sky::Clear => below(c, 25.0, 35.0),
                Sky::Partly => within(c, 15.0, 85.0, 15.0),
                Sky::Overcast => above(c, 80.0, 30.0),
            };
            s(v, format!("cloud cover {c:.0}%"))
        }
        Obs::Shadows(true) => {
            if el < 0.0 {
                return s(0.0, format!("sun below horizon ({el:+.1}°)"));
            }
            let up = above(el, 2.0, 2.0);
            match w.and_then(|w| w.sunshine) {
                Some(sec) => s(up * above(sec, 600.0, 600.0), format!("{:.0} min sunshine that hour, sun {el:+.1}°", sec / 60.0)),
                None => match w.and_then(|w| w.cloud) {
                    Some(c) => s(up * below(c, 60.0, 35.0), format!("cloud cover {c:.0}%, sun {el:+.1}°")),
                    None => Score { value: up, why: format!("sun {el:+.1}° (no sunshine data)"), checked: false },
                },
            }
        }
        Obs::Shadows(false) => {
            if el < 1.0 {
                return s(1.0, format!("sun at {el:+.1}°, no direct light anyway"));
            }
            let sec = wx!(sunshine, "sunshine duration");
            s(below(sec, 300.0, 1500.0), format!("{:.0} min sunshine that hour", sec / 60.0))
        }
        Obs::ShadowBearing(b, tol) => {
            let want = (b + 180.0).rem_euclid(360.0);
            if el < 0.5 {
                return s(0.0, format!("sun below horizon ({el:+.1}°)"));
            }
            let d = angle_diff(sun.azimuth, want);
            s(near(d, *tol), format!("sun azimuth {:.1}° → shadows point {:.1}° (off by {d:.1}°)", sun.azimuth, (sun.azimuth + 180.0).rem_euclid(360.0)))
        }
        Obs::ShadowRatio(r, tol) => {
            let want = ratio_to_elevation(*r);
            if el < 0.5 {
                return s(0.0, format!("sun below horizon ({el:+.1}°)"));
            }
            s(near((el - want).abs(), *tol), format!("sun {el:.1}° up → shadow/height {:.2}", 1.0 / el.to_radians().tan()))
        }
        Obs::SunBearing(b, tol) => {
            if el < -1.0 {
                return s(0.0, format!("sun below horizon ({el:+.1}°)"));
            }
            let d = angle_diff(sun.azimuth, *b);
            s(near(d, *tol), format!("sun azimuth {:.1}° (off by {d:.1}°)", sun.azimuth))
        }
        Obs::SunElevation(e, tol) => s(near((el - e).abs(), *tol), format!("sun {el:+.1}°")),
        Obs::Ground(g) => match g {
            Ground::Wet => {
                let p = wx!(precip_6h, "precipitation");
                s(above(p, 0.3, 0.3), format!("{p:.1} mm in the last 6 h"))
            }
            Ground::Dry => {
                let p = wx!(precip_24h, "precipitation");
                let p6 = w.and_then(|w| w.precip_6h).unwrap_or(0.0);
                // Recent rain counts much more than rain early yesterday.
                let v = below(p6, 0.1, 0.5).min(below(p, 1.0, 4.0));
                s(v, format!("{p6:.1} mm last 6 h, {p:.1} mm last 24 h"))
            }
            Ground::Snow => {
                let d = wx!(snow_depth, "snow depth");
                s(above(d, 0.02, 0.02), format!("snow depth {:.0} cm", d * 100.0))
            }
            Ground::NoSnow => {
                let d = wx!(snow_depth, "snow depth");
                s(below(d, 0.005, 0.03), format!("snow depth {:.0} cm", d * 100.0))
            }
        },
        Obs::Falling(x) => {
            let p = wx!(precip_now, "precipitation");
            let code = w.and_then(|w| w.code).unwrap_or(0.0);
            let snow = w.and_then(|w| w.snowfall_now).unwrap_or(0.0);
            let why = format!("{p:.1} mm that hour, weather code {code:.0}");
            let v = match x {
                Falling::Rain => {
                    if RAIN_CODES.contains(&code) { 1.0 } else { above(p, 0.2, 0.2) * if snow > 0.0 && p < 0.5 { 0.5 } else { 1.0 } }
                }
                Falling::Snow => {
                    if SNOW_CODES.contains(&code) || snow > 0.05 { 1.0 } else { 0.05 }
                }
                Falling::Nothing => {
                    if RAIN_CODES.contains(&code) || SNOW_CODES.contains(&code) { 0.3 * below(p, 0.1, 0.5) } else { below(p, 0.1, 0.8) }
                }
            };
            s(v, why)
        }
        Obs::Fog(want) => {
            let code = wx!(code, "weather code");
            let fog = code == 45.0 || code == 48.0;
            // Grid models catch fog poorly, so neither answer is ever decisive.
            let v = match (want, fog) {
                (true, true) | (false, false) => 1.0,
                (true, false) => 0.35,
                (false, true) => 0.4,
            };
            s(v, format!("weather code {code:.0}{}", if fog { " (fog)" } else { "" }))
        }
        Obs::WindFrom(d, tol) => {
            let speed = wx!(wind_speed, "wind");
            let dir = wx!(wind_dir, "wind direction");
            if speed < 1.5 {
                return s(0.6, format!("near calm ({speed:.1} m/s), direction meaningless"));
            }
            let diff = angle_diff(dir, *d);
            s(near(diff, *tol), format!("wind from {dir:.0}° at {speed:.1} m/s (off by {diff:.0}°)"))
        }
        Obs::Wind(k) => {
            let sp = wx!(wind_speed, "wind");
            let v = match k {
                Wind::Calm => below(sp, 2.5, 3.0),
                Wind::Breezy => within(sp, 2.5, 9.0, 2.0),
                Wind::Strong => above(sp, 8.0, 4.0),
            };
            s(v, format!("wind {sp:.1} m/s at 10 m"))
        }
        Obs::TempAbove(t) => {
            let c = wx!(temp, "temperature");
            s(above(c, *t, 4.0), format!("{c:.1} °C"))
        }
        Obs::TempBelow(t) => {
            let c = wx!(temp, "temperature");
            s(below(c, *t, 4.0), format!("{c:.1} °C"))
        }
        Obs::MoonUp(want) => {
            let me = m.moon.pos.elevation;
            let v = if *want { above(me, 1.0, 1.5) } else { below(me, -0.5, 1.5) };
            s(v, format!("moon {me:+.1}°"))
        }
        Obs::MoonPhase(p, waxing) => {
            let k = m.moon.illumination;
            let mut v = match p {
                Phase::New => below(k, 0.03, 0.05),
                Phase::Crescent => within(k, 0.03, 0.40, 0.05),
                Phase::Quarter => within(k, 0.35, 0.65, 0.05),
                Phase::Gibbous => within(k, 0.60, 0.97, 0.05),
                Phase::Full => above(k, 0.95, 0.05),
            };
            if let Some(wx) = waxing
                && *wx != m.moon.waxing
                && !matches!(p, Phase::New | Phase::Full)
            {
                v = 0.0;
            }
            s(v, format!("moon {:.0}% lit, {}", k * 100.0, if m.moon.waxing { "waxing" } else { "waning" }))
        }
        Obs::MoonBearing(b, tol) => {
            let mp = m.moon.pos;
            if mp.elevation < -1.0 {
                return s(0.0, format!("moon below horizon ({:+.1}°)", mp.elevation));
            }
            let d = angle_diff(mp.azimuth, *b);
            s(near(d, *tol), format!("moon azimuth {:.1}° (off by {d:.1}°)", mp.azimuth))
        }
        Obs::MoonElevation(e, tol) => s(near((m.moon.pos.elevation - e).abs(), *tol), format!("moon {:+.1}°", m.moon.pos.elevation)),
    }
}

// ---------- parsing ----------

/// Accepts degrees ("135"), compass points ("SE", "NNW"), optionally "±TOL" or "+-TOL" or "/TOL".
pub fn parse_bearing(s: &str, default_tol: f64) -> Result<(f64, f64)> {
    let s = s.trim();
    let (val, tol) = split_tol(s);
    let tol = match tol {
        Some(t) => t.trim().trim_end_matches('°').parse::<f64>().map_err(|_| anyhow::anyhow!("bad tolerance in {s:?}"))?,
        None => default_tol,
    };
    let v = val.trim().trim_end_matches('°');
    const POINTS: [&str; 16] = ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"];
    let deg = if let Some(i) = POINTS.iter().position(|p| p.eq_ignore_ascii_case(v)) {
        i as f64 * 22.5
    } else {
        let d: f64 = v.parse().map_err(|_| anyhow::anyhow!("{s:?} is not a bearing (use degrees like 135 or a compass point like SE)"))?;
        if !(0.0..=360.0).contains(&d) {
            bail!("bearing {d} is outside 0–360");
        }
        d
    };
    Ok((deg.rem_euclid(360.0), tol))
}

fn split_tol(s: &str) -> (&str, Option<&str>) {
    for sep in ["±", "+-", "/"] {
        if let Some((a, b)) = s.split_once(sep) {
            return (a, Some(b));
        }
    }
    (s, None)
}

pub fn parse_number_tol(s: &str, default_tol: f64) -> Result<(f64, f64)> {
    let (val, tol) = split_tol(s.trim());
    let v: f64 = val.trim().trim_end_matches('°').parse().map_err(|_| anyhow::anyhow!("{s:?} is not a number"))?;
    let t = match tol {
        Some(t) => t.trim().trim_end_matches('°').parse().map_err(|_| anyhow::anyhow!("bad tolerance in {s:?}"))?,
        None => default_tol,
    };
    Ok((v, t))
}

pub fn parse_phase(s: &str) -> Result<(Phase, Option<bool>)> {
    let s = s.to_lowercase();
    let (waxing, rest) = if let Some(r) = s.strip_prefix("waxing") {
        (Some(true), r)
    } else if let Some(r) = s.strip_prefix("waning") {
        (Some(false), r)
    } else {
        (None, s.as_str())
    };
    let p = match rest.trim_matches(|c: char| c == '-' || c == '_' || c == ' ') {
        "new" => Phase::New,
        "crescent" => Phase::Crescent,
        "quarter" | "half" | "first-quarter" | "last-quarter" => Phase::Quarter,
        "gibbous" => Phase::Gibbous,
        "full" => Phase::Full,
        other => bail!("unknown moon phase {other:?} (new, crescent, quarter, gibbous, full; optionally waxing-/waning-)"),
    };
    Ok((p, waxing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(el: f64, az: f64, wx: Option<Wx>) -> Moment {
        Moment {
            sun: Horizontal { elevation: el, azimuth: az },
            sun_rising: true,
            moon: Moon { pos: Horizontal { elevation: -30.0, azimuth: 0.0 }, illumination: 0.5, waxing: true },
            wx,
        }
    }

    #[test]
    fn bearings_parse() {
        assert_eq!(parse_bearing("SE", 10.0).unwrap(), (135.0, 10.0));
        assert_eq!(parse_bearing("nnw±5", 10.0).unwrap(), (337.5, 5.0));
        assert_eq!(parse_bearing("300+-20", 10.0).unwrap(), (300.0, 20.0));
        assert_eq!(parse_bearing("45°/3", 10.0).unwrap(), (45.0, 3.0));
        assert!(parse_bearing("up", 10.0).is_err());
        assert!(parse_bearing("400", 10.0).is_err());
    }

    #[test]
    fn phases_parse() {
        assert_eq!(parse_phase("waxing-crescent").unwrap(), (Phase::Crescent, Some(true)));
        assert_eq!(parse_phase("full").unwrap(), (Phase::Full, None));
        assert!(parse_phase("blue").is_err());
    }

    #[test]
    fn shadow_bearing_is_opposite_the_sun() {
        // Sun in the south (180°) casts shadows pointing north (0°).
        let m = moment(30.0, 180.0, None);
        assert_eq!(score(&Obs::ShadowBearing(0.0, 10.0), &m).value, 1.0);
        assert_eq!(score(&Obs::ShadowBearing(180.0, 10.0), &m).value, 0.0);
        // 20° off with a 10° tolerance is half credit.
        assert!((score(&Obs::ShadowBearing(20.0, 10.0), &m).value - 0.5).abs() < 1e-9);
    }

    #[test]
    fn shadow_ratio_maps_to_sun_height() {
        // A shadow as long as the object is tall means the sun is 45° up.
        assert!((ratio_to_elevation(1.0) - 45.0).abs() < 1e-9);
        assert_eq!(score(&Obs::ShadowRatio(1.0, 2.0), &moment(45.5, 0.0, None)).value, 1.0);
        assert_eq!(score(&Obs::ShadowRatio(1.0, 2.0), &moment(30.0, 0.0, None)).value, 0.0);
    }

    #[test]
    fn missing_weather_is_neutral_not_a_verdict() {
        let sc = score(&Obs::Sky(Sky::Overcast), &moment(30.0, 0.0, None));
        assert_eq!(sc.value, 1.0);
        assert!(!sc.checked);
    }

    #[test]
    fn sunny_hour_gives_shadows_and_dull_hour_does_not() {
        let sunny = Wx { sunshine: Some(3600.0), cloud: Some(5.0), ..Default::default() };
        let dull = Wx { sunshine: Some(0.0), cloud: Some(100.0), ..Default::default() };
        assert_eq!(score(&Obs::Shadows(true), &moment(30.0, 0.0, Some(sunny.clone()))).value, 1.0);
        assert_eq!(score(&Obs::Shadows(true), &moment(30.0, 0.0, Some(dull.clone()))).value, 0.0);
        assert_eq!(score(&Obs::Shadows(false), &moment(30.0, 0.0, Some(dull))).value, 1.0);
        assert_eq!(score(&Obs::Shadows(false), &moment(30.0, 0.0, Some(sunny))).value, 0.0);
        assert_eq!(score(&Obs::Shadows(true), &moment(-5.0, 0.0, None)).value, 0.0);
    }

    #[test]
    fn light_bands() {
        assert_eq!(score(&Obs::Light(Light::Day), &moment(40.0, 0.0, None)).value, 1.0);
        assert_eq!(score(&Obs::Light(Light::Day), &moment(-5.0, 0.0, None)).value, 0.0);
        assert_eq!(score(&Obs::Light(Light::Night), &moment(-20.0, 0.0, None)).value, 1.0);
        assert_eq!(score(&Obs::Light(Light::Twilight), &moment(-6.0, 0.0, None)).value, 1.0);
        assert_eq!(score(&Obs::Light(Light::Sunset), &moment(2.0, 270.0, None)).value, 0.0, "the sun is rising in this moment");
        assert_eq!(score(&Obs::Light(Light::Sunrise), &moment(2.0, 90.0, None)).value, 1.0);
    }

    #[test]
    fn calm_air_does_not_rule_out_a_wind_direction() {
        let calm = Wx { wind_speed: Some(0.5), wind_dir: Some(90.0), ..Default::default() };
        assert!(score(&Obs::WindFrom(270.0, 30.0), &moment(10.0, 0.0, Some(calm))).value > 0.5);
        let windy = Wx { wind_speed: Some(6.0), wind_dir: Some(90.0), ..Default::default() };
        assert_eq!(score(&Obs::WindFrom(270.0, 30.0), &moment(10.0, 0.0, Some(windy))).value, 0.0);
    }
}
