mod astro;
mod observe;
mod report;
mod solve;
mod update;
mod weather;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use clap::{Args, Parser, Subcommand, ValueEnum};
use observe::{Falling, Ground, Light, Obs, Sky, Wind};

#[derive(Parser)]
#[command(name = "skywitness", version, about = "Find when a photo or video could have been taken: from what's visible in it, and the sky and weather record.", long_about = None)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Search a time window for moments that fit everything you can see in the footage.
    Solve(SolveArgs),
    /// Show the sun, the moon and the recorded weather at one place and moment.
    Sky(SkyArgs),
    /// Update skywitness to the latest GitHub release.
    Update {
        /// Only say whether an update is available.
        #[arg(long)]
        check: bool,
    },
}

#[derive(Args)]
struct Where {
    /// Coordinates as LAT,LON (decimal degrees, north and east positive).
    #[arg(long, value_name = "LAT,LON", allow_hyphen_values = true)]
    at: Option<String>,
    /// A place name to look up instead of --at (city or town).
    #[arg(long)]
    place: Option<String>,
    /// Time zone for the times you type and the times shown (IANA name, e.g. Europe/Kyiv). Default: the place's own.
    #[arg(long)]
    tz: Option<String>,
    /// Use astronomy only; skip the weather download.
    #[arg(long)]
    offline: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum LightArg {
    Day,
    Golden,
    Sunrise,
    Sunset,
    Twilight,
    Night,
}
#[derive(Clone, Copy, ValueEnum)]
enum SkyArg {
    Clear,
    Partly,
    Overcast,
}
#[derive(Clone, Copy, ValueEnum)]
enum GroundArg {
    Dry,
    Wet,
    Snow,
    NoSnow,
}
#[derive(Clone, Copy, ValueEnum)]
enum FallingArg {
    Rain,
    Snow,
    Nothing,
}
#[derive(Clone, Copy, ValueEnum)]
enum WindArg {
    Calm,
    Breezy,
    Strong,
}
#[derive(Clone, Copy, ValueEnum)]
enum YesNo {
    Yes,
    No,
}

#[derive(Args)]
struct SolveArgs {
    #[command(flatten)]
    place: Where,
    /// Start of the search window: YYYY-MM-DD or "YYYY-MM-DD HH:MM" (local time).
    #[arg(long)]
    from: Option<String>,
    /// End of the search window (a bare date includes that whole day).
    #[arg(long)]
    to: Option<String>,
    /// A claimed time to test: "YYYY-MM-DD HH:MM". Without --from/--to, the search covers 3 days either side.
    #[arg(long)]
    claim: Option<String>,
    /// Minutes between checked moments.
    #[arg(long, default_value_t = 10)]
    step: u32,

    // ---- what the footage shows ----
    /// Overall light level.
    #[arg(long, help_heading = "Observations")]
    light: Option<LightArg>,
    /// Cloud cover.
    #[arg(long, help_heading = "Observations")]
    sky: Option<SkyArg>,
    /// Are there sharp shadows from direct sun?
    #[arg(long, help_heading = "Observations")]
    shadows: Option<YesNo>,
    /// Compass bearing shadows point toward, e.g. 310, NW, or 310±5 (default ±10°). Measure it against a street or building on a map.
    #[arg(long, value_name = "BEARING", help_heading = "Observations")]
    shadow_bearing: Option<String>,
    /// Shadow length divided by the height of the thing casting it, e.g. 1.6 or 1.6±3 (tolerance in degrees of sun height, default ±2.5).
    #[arg(long, value_name = "RATIO", help_heading = "Observations")]
    shadow_ratio: Option<String>,
    /// Compass bearing of the visible sun (default ±10°).
    #[arg(long, value_name = "BEARING", help_heading = "Observations")]
    sun_bearing: Option<String>,
    /// Sun height above horizon in degrees, if you can measure it (default ±3°).
    #[arg(long, value_name = "DEG", help_heading = "Observations", allow_hyphen_values = true)]
    sun_elevation: Option<String>,
    /// State of the ground.
    #[arg(long, help_heading = "Observations")]
    ground: Option<GroundArg>,
    /// What is falling from the sky.
    #[arg(long, help_heading = "Observations")]
    falling: Option<FallingArg>,
    /// Fog or mist visible? (weak evidence: weather models catch fog poorly)
    #[arg(long, help_heading = "Observations")]
    fog: Option<YesNo>,
    /// Direction the wind comes FROM (flags and smoke stream away from it), e.g. W or 270±30 (default ±40°).
    #[arg(long, value_name = "BEARING", help_heading = "Observations")]
    wind_from: Option<String>,
    /// Wind strength.
    #[arg(long, help_heading = "Observations")]
    wind: Option<WindArg>,
    /// It looks warmer than this many °C (t-shirts, no breath).
    #[arg(long, value_name = "C", help_heading = "Observations", allow_hyphen_values = true)]
    temp_above: Option<f64>,
    /// It looks colder than this many °C (visible breath, ice, heavy coats).
    #[arg(long, value_name = "C", help_heading = "Observations", allow_hyphen_values = true)]
    temp_below: Option<f64>,
    /// Is the moon in the sky?
    #[arg(long, help_heading = "Observations")]
    moon: Option<YesNo>,
    /// Moon phase: new, crescent, quarter, gibbous, full; prefix waxing- or waning- if you can tell (lit side on the right = waxing in the northern hemisphere).
    #[arg(long, value_name = "PHASE", help_heading = "Observations")]
    moon_phase: Option<String>,
    /// Compass bearing of the moon (default ±10°).
    #[arg(long, value_name = "BEARING", help_heading = "Observations")]
    moon_bearing: Option<String>,
    /// Moon height above horizon in degrees (default ±4°).
    #[arg(long, value_name = "DEG", help_heading = "Observations", allow_hyphen_values = true)]
    moon_elevation: Option<String>,

    // ---- output ----
    /// How many best windows to list.
    #[arg(long, default_value_t = 8)]
    top: usize,
    /// Machine-readable output.
    #[arg(long)]
    json: bool,
    /// No colours.
    #[arg(long)]
    plain: bool,
}

#[derive(Args)]
struct SkyArgs {
    #[command(flatten)]
    place: Where,
    /// The moment: "YYYY-MM-DD HH:MM" (local time).
    #[arg(long)]
    time: String,
}

pub struct Resolved {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub tz: Tz,
}

fn resolve(w: &Where) -> Result<Resolved> {
    let (name, lat, lon, tz_name) = match (&w.at, &w.place) {
        (Some(at), _) => {
            let (a, b) = at.split_once(',').context("--at wants LAT,LON")?;
            let lat: f64 = a.trim().parse().context("bad latitude")?;
            let lon: f64 = b.trim().parse().context("bad longitude")?;
            if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                bail!("coordinates out of range");
            }
            (format!("{lat:.5}, {lon:.5}"), lat, lon, None)
        }
        (None, Some(p)) => {
            if w.offline {
                bail!("--place needs the network; use --at LAT,LON with --offline");
            }
            let pl = weather::geocode(p)?;
            (pl.name, pl.lat, pl.lon, pl.tz)
        }
        (None, None) => bail!("say where: --at LAT,LON or --place NAME"),
    };
    let tz_name = match (&w.tz, tz_name) {
        (Some(t), _) => t.clone(),
        (None, Some(t)) => t,
        (None, None) if w.offline => {
            eprintln!("note: no --tz given; times are UTC");
            "UTC".into()
        }
        (None, None) => weather::timezone_of(lat, lon).unwrap_or_else(|e| {
            eprintln!("note: couldn't look up the time zone ({e}); times are UTC");
            "UTC".into()
        }),
    };
    let tz: Tz = tz_name.parse().map_err(|_| anyhow::anyhow!("unknown time zone {tz_name:?}"))?;
    Ok(Resolved { name, lat, lon, tz })
}

/// Parses a local date or date-time in `tz`. A trailing Z means UTC. `end_of_day` makes a bare
/// date mean the end of that day.
fn parse_time(s: &str, tz: Tz, end_of_day: bool) -> Result<DateTime<Utc>> {
    let s = s.trim();
    let (s, utc) = match s.strip_suffix('Z').or_else(|| s.strip_suffix('z')) {
        Some(r) => (r, true),
        None => (s, false),
    };
    let ndt = ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M", "%Y-%m-%dT%H:%M"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(s, f).ok())
        .or_else(|| {
            NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| if end_of_day { d.and_hms_opt(23, 59, 59).unwrap() } else { d.and_hms_opt(0, 0, 0).unwrap() })
        })
        .with_context(|| format!("can't read {s:?} as a time; use YYYY-MM-DD or \"YYYY-MM-DD HH:MM\""))?;
    if utc {
        return Ok(ndt.and_utc());
    }
    tz.from_local_datetime(&ndt).earliest().map(|t| t.with_timezone(&Utc)).with_context(|| format!("{s} doesn't exist in {tz} (clocks went forward)"))
}

fn observations(a: &SolveArgs) -> Result<Vec<Obs>> {
    let mut o = Vec::new();
    if let Some(l) = a.light {
        o.push(Obs::Light(match l {
            LightArg::Day => Light::Day,
            LightArg::Golden => Light::Golden,
            LightArg::Sunrise => Light::Sunrise,
            LightArg::Sunset => Light::Sunset,
            LightArg::Twilight => Light::Twilight,
            LightArg::Night => Light::Night,
        }));
    }
    if let Some(s) = a.sky {
        o.push(Obs::Sky(match s {
            SkyArg::Clear => Sky::Clear,
            SkyArg::Partly => Sky::Partly,
            SkyArg::Overcast => Sky::Overcast,
        }));
    }
    if let Some(s) = a.shadows {
        o.push(Obs::Shadows(matches!(s, YesNo::Yes)));
    }
    if let Some(b) = &a.shadow_bearing {
        let (d, t) = observe::parse_bearing(b, 10.0)?;
        o.push(Obs::ShadowBearing(d, t));
    }
    if let Some(r) = &a.shadow_ratio {
        let (r, t) = observe::parse_number_tol(r, 2.5)?;
        if r <= 0.0 {
            bail!("--shadow-ratio must be positive");
        }
        o.push(Obs::ShadowRatio(r, t));
    }
    if let Some(b) = &a.sun_bearing {
        let (d, t) = observe::parse_bearing(b, 10.0)?;
        o.push(Obs::SunBearing(d, t));
    }
    if let Some(e) = &a.sun_elevation {
        let (e, t) = observe::parse_number_tol(e, 3.0)?;
        o.push(Obs::SunElevation(e, t));
    }
    if let Some(g) = a.ground {
        o.push(Obs::Ground(match g {
            GroundArg::Dry => Ground::Dry,
            GroundArg::Wet => Ground::Wet,
            GroundArg::Snow => Ground::Snow,
            GroundArg::NoSnow => Ground::NoSnow,
        }));
    }
    if let Some(f) = a.falling {
        o.push(Obs::Falling(match f {
            FallingArg::Rain => Falling::Rain,
            FallingArg::Snow => Falling::Snow,
            FallingArg::Nothing => Falling::Nothing,
        }));
    }
    if let Some(f) = a.fog {
        o.push(Obs::Fog(matches!(f, YesNo::Yes)));
    }
    if let Some(b) = &a.wind_from {
        let (d, t) = observe::parse_bearing(b, 40.0)?;
        o.push(Obs::WindFrom(d, t));
    }
    if let Some(w) = a.wind {
        o.push(Obs::Wind(match w {
            WindArg::Calm => Wind::Calm,
            WindArg::Breezy => Wind::Breezy,
            WindArg::Strong => Wind::Strong,
        }));
    }
    if let Some(t) = a.temp_above {
        o.push(Obs::TempAbove(t));
    }
    if let Some(t) = a.temp_below {
        o.push(Obs::TempBelow(t));
    }
    if let Some(m) = a.moon {
        o.push(Obs::MoonUp(matches!(m, YesNo::Yes)));
    }
    if let Some(p) = &a.moon_phase {
        let (p, w) = observe::parse_phase(p)?;
        o.push(Obs::MoonPhase(p, w));
    }
    if let Some(b) = &a.moon_bearing {
        let (d, t) = observe::parse_bearing(b, 10.0)?;
        o.push(Obs::MoonBearing(d, t));
    }
    if let Some(e) = &a.moon_elevation {
        let (e, t) = observe::parse_number_tol(e, 4.0)?;
        o.push(Obs::MoonElevation(e, t));
    }
    Ok(o)
}

fn solve(a: SolveArgs) -> Result<()> {
    let obs = observations(&a)?;
    if obs.is_empty() {
        bail!("give at least one observation (see `skywitness solve --help`, section Observations)");
    }
    let place = resolve(&a.place)?;
    let claim = a.claim.as_deref().map(|c| parse_time(c, place.tz, false)).transpose()?;
    let (from, to) = match (&a.from, &a.to, claim) {
        (Some(f), Some(t), _) => (parse_time(f, place.tz, false)?, parse_time(t, place.tz, true)?),
        (Some(f), None, _) => {
            let f = parse_time(f, place.tz, false)?;
            (f, f + Duration::days(1) - Duration::seconds(1))
        }
        (None, Some(_), _) => bail!("--to needs --from"),
        (None, None, Some(c)) => (c - Duration::days(3), c + Duration::days(3)),
        (None, None, None) => bail!("give a window (--from, --to) or a --claim"),
    };
    if to <= from {
        bail!("--to must be after --from");
    }
    if to - from > Duration::days(400) {
        bail!("window is longer than 400 days; narrow it down");
    }
    if a.step == 0 {
        bail!("--step must be at least 1 minute");
    }
    let step = Duration::minutes(a.step as i64);
    if let Some(c) = claim
        && (c < from || c > to)
    {
        bail!("the claimed time is outside the search window");
    }

    let wants_weather = obs.iter().any(|o| o.needs_weather());
    let hist = if wants_weather && !a.place.offline {
        if !a.json {
            eprintln!("fetching weather history…");
        }
        let h = weather::History::fetch(place.lat, place.lon, from, to)?;
        if h.is_empty() {
            eprintln!("warning: no weather data for this window (future dates?); weather checks are skipped");
        }
        Some(h)
    } else {
        if wants_weather {
            eprintln!("note: --offline, so weather observations are not checked");
        }
        None
    };

    // Align steps to whole minutes of the step size so a claim on the hour is a scanned moment.
    let from_aligned = {
        let s = step.num_seconds();
        DateTime::from_timestamp(from.timestamp().div_euclid(s) * s, 0).unwrap()
    };
    let slots = solve::scan(from_aligned, to, step, place.lat, place.lon, &obs, hist.as_ref());
    let claim_slot = claim.map(|c| solve::evaluate(c, place.lat, place.lon, &obs, hist.as_ref()));
    let ctx = report::Ctx { place: &place, obs: &obs, step, from, to, sources: hist.as_ref().map(|h| h.sources.clone()).unwrap_or_default(), color: !a.plain && !a.json && std::io::IsTerminal::is_terminal(&std::io::stdout()) };
    if a.json {
        println!("{}", serde_json::to_string_pretty(&report::json(&ctx, &slots, claim_slot.as_ref()))?);
    } else {
        report::text(&ctx, &slots, claim_slot.as_ref(), a.top);
    }
    Ok(())
}

fn sky(a: SkyArgs) -> Result<()> {
    let place = resolve(&a.place)?;
    let t = parse_time(&a.time, place.tz, false)?;
    let hist = if a.place.offline { None } else { Some(weather::History::fetch(place.lat, place.lon, t, t)?) };
    report::sky(&place, t, &solve::moment_at(t, place.lat, place.lon, hist.as_ref()));
    Ok(())
}

fn main() {
    let cli = Cli::parse();
    let r = match cli.cmd {
        Cmd::Solve(a) => solve(a),
        Cmd::Sky(a) => sky(a),
        Cmd::Update { check } => run_update(check),
    };
    if let Err(e) = r {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run_update(check_only: bool) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");
    match update::check()? {
        None => println!("skywitness {current} is the latest."),
        Some(u) if check_only => println!("skywitness {} is available (you have {current}). Run `skywitness update`.", u.version),
        Some(u) => {
            println!("downloading skywitness {}…", u.version);
            update::install(&u)?;
            println!("updated {current} → {}.", u.version);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_times_respect_the_zone() {
        let tz: Tz = "Europe/Brussels".parse().unwrap();
        assert_eq!(parse_time("2025-03-18 13:13", tz, false).unwrap(), Utc.with_ymd_and_hms(2025, 3, 18, 12, 13, 0).unwrap());
        assert_eq!(parse_time("2025-07-01T13:00", tz, false).unwrap(), Utc.with_ymd_and_hms(2025, 7, 1, 11, 0, 0).unwrap());
        assert_eq!(parse_time("2025-07-01 13:00Z", tz, false).unwrap(), Utc.with_ymd_and_hms(2025, 7, 1, 13, 0, 0).unwrap());
        assert_eq!(parse_time("2025-07-01", tz, true).unwrap(), Utc.with_ymd_and_hms(2025, 7, 1, 21, 59, 59).unwrap());
        assert!(parse_time("2025-03-30 02:30", tz, false).is_err(), "skipped by DST");
        assert!(parse_time("yesterday", tz, false).is_err());
    }
}
