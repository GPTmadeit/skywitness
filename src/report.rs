//! Terminal and JSON output.

use crate::Resolved;
use crate::observe::{Moment, Obs};
use crate::solve::{Slot, Verdict, windows};
use chrono::{DateTime, Duration, NaiveDate, Timelike, Utc};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Ctx<'a> {
    pub place: &'a Resolved,
    pub obs: &'a [Obs],
    pub step: Duration,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub sources: Vec<String>,
    pub color: bool,
}

impl Ctx<'_> {
    fn paint(&self, code: &str, s: &str) -> String {
        if self.color { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
    }
    fn local(&self, t: DateTime<Utc>) -> String {
        t.with_timezone(&self.place.tz).format("%a %Y-%m-%d %H:%M").to_string()
    }
    fn hm(&self, t: DateTime<Utc>) -> String {
        t.with_timezone(&self.place.tz).format("%H:%M").to_string()
    }
}

fn mark(ctx: &Ctx, v: f64) -> String {
    if v >= 0.8 {
        ctx.paint("32", "✔")
    } else if v >= 0.3 {
        ctx.paint("33", "~")
    } else {
        ctx.paint("31", "✘")
    }
}

const CELLS_PER_HOUR: u32 = 2;

pub fn text(ctx: &Ctx, slots: &[Slot], claim: Option<&Slot>, top: usize) {
    let p = ctx.place;
    println!("{}  {}  ({:.4}, {:.4})  times in {}", ctx.paint("1", "skywitness"), p.name, p.lat, p.lon, p.tz);
    println!("window  {} → {}, every {} min", ctx.local(ctx.from), ctx.local(ctx.to), ctx.step.num_minutes());
    println!("seen    {}", ctx.obs.iter().map(|o| o.to_string()).collect::<Vec<_>>().join(" · "));
    for s in &ctx.sources {
        println!("data    {s}");
    }
    println!();

    // ---- timeline ----
    let mut days: BTreeMap<NaiveDate, Vec<Option<Verdict>>> = BTreeMap::new();
    let cells = (24 * CELLS_PER_HOUR) as usize;
    for s in slots {
        if s.t < ctx.from || s.t > ctx.to {
            continue;
        }
        let lt = s.t.with_timezone(&ctx.place.tz);
        let row = days.entry(lt.date_naive()).or_insert_with(|| vec![None; cells]);
        let i = (lt.hour() * CELLS_PER_HOUR + lt.minute() * CELLS_PER_HOUR / 60) as usize;
        row[i] = Some(row[i].map_or(s.verdict, |v| v.max(s.verdict)));
    }
    let mut ruler = String::from("               ");
    for h in (0..24).step_by(3) {
        ruler.push_str(&format!("{h:02}{}", " ".repeat((3 * CELLS_PER_HOUR - 2) as usize)));
    }
    println!("{}", ctx.paint("2", &ruler));
    let empty = |row: &Vec<Option<Verdict>>| row.iter().all(|c| matches!(c, None | Some(Verdict::RuledOut)));
    let list: Vec<(&NaiveDate, &Vec<Option<Verdict>>)> = days.iter().collect();
    let mut i = 0;
    while i < list.len() {
        let (d, row) = list[i];
        let run = list[i..].iter().take_while(|(_, r)| empty(r)).count();
        if run >= 3 {
            let last = list[i + run - 1].0;
            println!("{}  {}", d.format("%a %Y-%m-%d"), ctx.paint("2", &format!("· · ·  {run} days, nothing fits (through {})", last.format("%a %Y-%m-%d"))));
            i += run;
            continue;
        }
        i += 1;
        let line: String = row
            .iter()
            .map(|c| match c {
                Some(Verdict::Fits) => ctx.paint("32", "█"),
                Some(Verdict::Marginal) => ctx.paint("33", "▒"),
                Some(Verdict::RuledOut) => ctx.paint("2", "·"),
                None => " ".into(),
            })
            .collect();
        println!("{}  {line}", d.format("%a %Y-%m-%d"));
    }
    println!("{}", ctx.paint("2", "               █ fits   ▒ marginal   · ruled out"));
    println!();

    // ---- best windows ----
    let in_range: Vec<&Slot> = slots.iter().filter(|s| s.t >= ctx.from && s.t <= ctx.to).collect();
    let mut ws = windows(slots, ctx.step);
    ws.retain(|w| w.end > ctx.from && w.start <= ctx.to);
    let fitting = in_range.iter().filter(|s| s.verdict == Verdict::Fits).count();
    let total_min = in_range.len() as i64 * ctx.step.num_minutes();
    let fit_min = fitting as i64 * ctx.step.num_minutes();
    println!(
        "{}  {} of {} checked ({:.1}%) fit everything, in {} separate window{}",
        ctx.paint("1", "result"),
        dur(fit_min),
        dur(total_min),
        if total_min > 0 { 100.0 * fit_min as f64 / total_min as f64 } else { 0.0 },
        ws.len(),
        if ws.len() == 1 { "" } else { "s" }
    );
    ws.sort_by(|a, b| slots[b.peak].total.total_cmp(&slots[a.peak].total).then(a.start.cmp(&b.start)));
    for w in ws.iter().take(top) {
        let pk = &slots[w.peak];
        let same_day = w.start.with_timezone(&ctx.place.tz).date_naive() == (w.end - Duration::seconds(1)).with_timezone(&ctx.place.tz).date_naive();
        let end = if same_day { ctx.hm(w.end) } else { ctx.local(w.end) };
        println!("  {} – {}   best {} (score {:.2})", ctx.local(w.start), end, ctx.hm(pk.t), pk.total);
        for (o, s) in ctx.obs.iter().zip(&pk.scores) {
            println!("      {} {:<34} {}", mark(ctx, s.value), o.to_string(), ctx.paint("2", &s.why));
        }
    }
    if ws.len() > top {
        println!("  … {} more (raise --top)", ws.len() - top);
    }
    if ws.is_empty() {
        println!("  Nothing fits all observations. Check the near-misses below, or loosen a tolerance.");
        let mut best: Vec<&&Slot> = in_range.iter().collect();
        best.sort_by(|a, b| b.total.total_cmp(&a.total));
        for s in best.iter().take(3) {
            println!("  near miss {} (score {:.2})", ctx.local(s.t), s.total);
            for (o, sc) in ctx.obs.iter().zip(&s.scores) {
                println!("      {} {:<34} {}", mark(ctx, sc.value), o.to_string(), ctx.paint("2", &sc.why));
            }
        }
    }
    println!();

    // ---- which observation did the work ----
    if ctx.obs.len() > 1 && !in_range.is_empty() {
        println!("{}  share of the window each observation rules out on its own", ctx.paint("1", "power "));
        let mut rows: Vec<(String, f64, usize)> = ctx
            .obs
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let out = in_range.iter().filter(|s| s.scores[i].value < 0.3).count();
                let unchecked = in_range.iter().filter(|s| !s.scores[i].checked).count();
                (o.to_string(), out as f64 / in_range.len() as f64, unchecked)
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (name, frac, unchecked) in rows {
            let bar = "■".repeat((frac * 30.0).round() as usize);
            let note = if unchecked > 0 { ctx.paint("33", &format!("  ({} unchecked: no data)", dur(unchecked as i64 * ctx.step.num_minutes()))) } else { String::new() };
            println!("  {:<34} {:>5.1}% {}{note}", name, frac * 100.0, ctx.paint("36", &bar));
        }
        println!();
    }

    // ---- claim ----
    if let Some(c) = claim {
        let label = match c.verdict {
            Verdict::Fits => ctx.paint("1;32", "CONSISTENT"),
            Verdict::Marginal => ctx.paint("1;33", "DOUBTFUL"),
            Verdict::RuledOut => ctx.paint("1;31", "INCONSISTENT"),
        };
        println!("{}  {} → {label} (score {:.2})", ctx.paint("1", "claim "), ctx.local(c.t), c.total);
        for (o, s) in ctx.obs.iter().zip(&c.scores) {
            println!("      {} {:<34} {}", mark(ctx, s.value), o.to_string(), ctx.paint("2", &s.why));
        }
        if c.verdict != Verdict::Fits {
            let nearest = ws.iter().min_by_key(|w| {
                if c.t < w.start {
                    (w.start - c.t).num_seconds()
                } else if c.t > w.end {
                    (c.t - w.end).num_seconds()
                } else {
                    0
                }
            });
            match nearest {
                Some(w) => {
                    let gap = if c.t < w.start { w.start - c.t } else { c.t - w.end };
                    println!("      nearest fitting window: {} – {} ({} {})", ctx.local(w.start), ctx.hm(w.end), dur(gap.num_minutes()), if c.t < w.start { "later" } else { "earlier" });
                }
                None => println!("      nothing in the window fits"),
            }
        }
        if c.scores.iter().any(|s| !s.checked) {
            println!("      {}", ctx.paint("33", "some checks had no data at this time and were not counted"));
        }
        println!();
    }

    println!(
        "{}",
        ctx.paint(
            "2",
            "Weather is a ~10–25 km grid model, not a station: treat a single weather mismatch as doubt, not proof.\nAstronomy is exact to well under a degree; your measurement of bearings and ratios is the weak link."
        )
    );
}

fn dur(min: i64) -> String {
    let (d, h, m) = (min / 1440, (min % 1440) / 60, min % 60);
    match (d, h, m) {
        (0, 0, m) => format!("{m} min"),
        (0, h, 0) => format!("{h} h"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn moment_json(m: &Moment) -> Value {
    json!({
        "sun": { "elevation": m.sun.elevation, "azimuth": m.sun.azimuth, "rising": m.sun_rising },
        "moon": { "elevation": m.moon.pos.elevation, "azimuth": m.moon.pos.azimuth, "illumination": m.moon.illumination, "waxing": m.moon.waxing },
        "weather": m.wx.as_ref().map(|w| json!({
            "temperature_c": w.temp, "cloud_cover_pct": w.cloud, "weather_code": w.code,
            "wind_speed_ms": w.wind_speed, "wind_from_deg": w.wind_dir,
            "precip_hour_mm": w.precip_now, "precip_6h_mm": w.precip_6h, "precip_24h_mm": w.precip_24h,
            "snow_depth_m": w.snow_depth, "sunshine_s": w.sunshine,
        })),
    })
}

fn slot_json(ctx: &Ctx, s: &Slot) -> Value {
    json!({
        "utc": s.t.to_rfc3339(),
        "local": s.t.with_timezone(&ctx.place.tz).to_rfc3339(),
        "score": s.total,
        "verdict": format!("{:?}", s.verdict),
        "checks": ctx.obs.iter().zip(&s.scores).map(|(o, sc)| json!({ "observation": o.to_string(), "score": sc.value, "why": sc.why, "checked": sc.checked })).collect::<Vec<_>>(),
        "sky": moment_json(&s.moment),
    })
}

pub fn json(ctx: &Ctx, slots: &[Slot], claim: Option<&Slot>) -> Value {
    let ws = windows(slots, ctx.step);
    json!({
        "place": { "name": ctx.place.name, "lat": ctx.place.lat, "lon": ctx.place.lon, "tz": ctx.place.tz.to_string() },
        "from": ctx.from.to_rfc3339(),
        "to": ctx.to.to_rfc3339(),
        "step_minutes": ctx.step.num_minutes(),
        "observations": ctx.obs.iter().map(|o| o.to_string()).collect::<Vec<_>>(),
        "data_sources": ctx.sources,
        "windows": ws.iter().map(|w| json!({ "start": w.start.to_rfc3339(), "end": w.end.to_rfc3339(), "best": slot_json(ctx, &slots[w.peak]) })).collect::<Vec<_>>(),
        "claim": claim.map(|c| slot_json(ctx, c)),
        "slots": slots.iter().map(|s| json!({ "utc": s.t.to_rfc3339(), "score": s.total, "verdict": format!("{:?}", s.verdict) })).collect::<Vec<_>>(),
    })
}

pub fn sky(p: &Resolved, t: DateTime<Utc>, m: &Moment) {
    let compass = |deg: f64| ["N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW", "NW", "NNW"][((deg / 22.5).round() as usize) % 16];
    println!("{}  ({:.4}, {:.4})", p.name, p.lat, p.lon);
    println!("{}  ({} UTC)", t.with_timezone(&p.tz).format("%a %Y-%m-%d %H:%M %Z"), t.format("%H:%M"));
    let s = m.sun;
    println!("sun   {:+.2}° up, bearing {:.1}° ({}), {}", s.elevation, s.azimuth, compass(s.azimuth), if m.sun_rising { "rising" } else { "setting" });
    if s.elevation > 0.5 {
        println!("      shadows point {:.1}° ({}), length = {:.2} × height", (s.azimuth + 180.0) % 360.0, compass((s.azimuth + 180.0) % 360.0), 1.0 / s.elevation.to_radians().tan());
    }
    let mo = m.moon;
    println!("moon  {:+.2}° up, bearing {:.1}° ({}), {:.0}% lit, {}", mo.pos.elevation, mo.pos.azimuth, compass(mo.pos.azimuth), mo.illumination * 100.0, if mo.waxing { "waxing" } else { "waning" });
    match &m.wx {
        None => println!("weather  (none)"),
        Some(w) => {
            let f = |v: Option<f64>, unit: &str| v.map(|x| format!("{x:.1}{unit}")).unwrap_or("?".into());
            println!("weather  {} · cloud {} · wind {} from {} · code {}", f(w.temp, " °C"), f(w.cloud, "%"), f(w.wind_speed, " m/s"), f(w.wind_dir, "°"), f(w.code, ""));
            println!("         precip {} this hour, {} last 6 h, {} last 24 h · snow depth {} · sunshine {}", f(w.precip_now, " mm"), f(w.precip_6h, " mm"), f(w.precip_24h, " mm"), f(w.snow_depth.map(|d| d * 100.0), " cm"), f(w.sunshine.map(|x| x / 60.0), " min/h"));
        }
    }
}
