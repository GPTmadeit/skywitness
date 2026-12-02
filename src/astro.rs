//! Sun and Moon positions, computed locally (no network).
//! Sun: NOAA/Meeus solar algorithm, about 0.01° in this era.
//! Moon: Meeus ch. 47 main terms with topocentric parallax, about 0.3°.
//! Both are far finer than anything you can measure from a photo.

use chrono::{DateTime, Utc};

fn sind(x: f64) -> f64 {
    x.to_radians().sin()
}
fn cosd(x: f64) -> f64 {
    x.to_radians().cos()
}
fn norm360(x: f64) -> f64 {
    x.rem_euclid(360.0)
}

/// Smallest angle between two compass bearings, 0..=180.
pub fn angle_diff(a: f64, b: f64) -> f64 {
    let d = norm360(a - b);
    if d > 180.0 { 360.0 - d } else { d }
}

#[derive(Clone, Copy, Debug)]
pub struct Horizontal {
    /// Degrees above the horizon, refraction included.
    pub elevation: f64,
    /// Compass bearing, degrees clockwise from true north.
    pub azimuth: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Moon {
    pub pos: Horizontal,
    /// 0 = new, 1 = full.
    pub illumination: f64,
    pub waxing: bool,
}

fn julian_day(t: DateTime<Utc>) -> f64 {
    t.timestamp() as f64 / 86400.0 + t.timestamp_subsec_nanos() as f64 / 86_400e9 + 2440587.5
}

fn centuries(jd: f64) -> f64 {
    (jd - 2451545.0) / 36525.0
}

fn obliquity(t: f64) -> f64 {
    let omega = 125.04 - 1934.136 * t;
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    eps0 + 0.00256 * cosd(omega)
}

/// Greenwich mean sidereal time, degrees.
fn gmst(jd: f64) -> f64 {
    let t = centuries(jd);
    norm360(280.46061837 + 360.98564736629 * (jd - 2451545.0) + 0.000387933 * t * t - t * t * t / 38_710_000.0)
}

/// Apparent ecliptic longitude of the Sun, degrees.
fn sun_longitude(t: f64) -> f64 {
    let l0 = 280.46646 + t * (36000.76983 + t * 0.0003032);
    let m = 357.52911 + t * (35999.05029 - 0.0001537 * t);
    let c = sind(m) * (1.914602 - t * (0.004817 + 0.000014 * t)) + sind(2.0 * m) * (0.019993 - 0.000101 * t) + sind(3.0 * m) * 0.000289;
    let omega = 125.04 - 1934.136 * t;
    norm360(l0 + c - 0.00569 - 0.00478 * sind(omega))
}

fn ecliptic_to_equatorial(lon: f64, lat: f64, eps: f64) -> (f64, f64) {
    let ra = (sind(lon) * cosd(eps) - (lat.to_radians().tan()) * sind(eps)).atan2(cosd(lon)).to_degrees();
    let dec = (sind(lat) * cosd(eps) + cosd(lat) * sind(eps) * sind(lon)).asin().to_degrees();
    (norm360(ra), dec)
}

/// Geometric (airless) altitude and azimuth.
fn to_horizontal(ra: f64, dec: f64, jd: f64, lat: f64, lon: f64) -> (f64, f64) {
    let h = norm360(gmst(jd) + lon - ra);
    let alt = (sind(lat) * sind(dec) + cosd(lat) * cosd(dec) * cosd(h)).asin().to_degrees();
    let az = sind(h).atan2(cosd(h) * sind(lat) - (dec.to_radians().tan()) * cosd(lat)).to_degrees();
    (alt, norm360(az + 180.0))
}

/// Standard atmospheric refraction (Bennett), degrees to add to a geometric altitude.
fn refraction(alt: f64) -> f64 {
    if alt < -1.5 {
        return 0.0;
    }
    let a = alt.max(-1.0);
    1.02 / ((a + 10.3 / (a + 5.11)).to_radians().tan()) / 60.0
}

pub fn sun(t: DateTime<Utc>, lat: f64, lon: f64) -> Horizontal {
    let jd = julian_day(t);
    let tc = centuries(jd);
    let (ra, dec) = ecliptic_to_equatorial(sun_longitude(tc), 0.0, obliquity(tc));
    let (alt, az) = to_horizontal(ra, dec, jd, lat, lon);
    Horizontal { elevation: alt + refraction(alt), azimuth: az }
}

pub fn moon(t: DateTime<Utc>, lat: f64, lon: f64) -> Moon {
    let jd = julian_day(t);
    let tc = centuries(jd);
    let d = norm360(297.8501921 + 445267.1114034 * tc);
    let m = norm360(357.5291092 + 35999.0502909 * tc);
    let mp = norm360(134.9633964 + 477198.8675055 * tc);
    let f = norm360(93.2720950 + 483202.0175233 * tc);
    let lp = 218.3164477 + 481267.88123421 * tc;
    let mlon = norm360(
        lp + 6.288774 * sind(mp) + 1.274027 * sind(2.0 * d - mp) + 0.658314 * sind(2.0 * d) + 0.213618 * sind(2.0 * mp)
            - 0.185116 * sind(m)
            - 0.114332 * sind(2.0 * f)
            + 0.058793 * sind(2.0 * d - 2.0 * mp)
            + 0.057066 * sind(2.0 * d - m - mp)
            + 0.053322 * sind(2.0 * d + mp)
            + 0.045758 * sind(2.0 * d - m)
            - 0.040923 * sind(m - mp)
            - 0.034720 * sind(d)
            - 0.030383 * sind(m + mp),
    );
    let mlat = 5.128122 * sind(f) + 0.280602 * sind(mp + f) + 0.277693 * sind(mp - f) + 0.173237 * sind(2.0 * d - f) + 0.055413 * sind(2.0 * d - mp + f)
        + 0.046271 * sind(2.0 * d - mp - f);
    let dist = 385000.56 - 20905.355 * cosd(mp) - 3699.111 * cosd(2.0 * d - mp) - 2955.968 * cosd(2.0 * d) - 569.925 * cosd(2.0 * mp);
    let (ra, dec) = ecliptic_to_equatorial(mlon, mlat, obliquity(tc));
    let (alt, az) = to_horizontal(ra, dec, jd, lat, lon);
    // Seen from the surface the Moon sits up to ~1° lower than from Earth's centre.
    let parallax = (6378.14 / dist).asin().to_degrees();
    let alt = alt - parallax * cosd(alt);

    let i = 180.0 - d - 6.289 * sind(mp) + 2.100 * sind(m) - 1.274 * sind(2.0 * d - mp) - 0.658 * sind(2.0 * d) - 0.214 * sind(2.0 * mp) - 0.110 * sind(d);
    let elong = norm360(mlon - sun_longitude(tc));
    Moon { pos: Horizontal { elevation: alt + refraction(alt), azimuth: az }, illumination: (1.0 + cosd(i)) / 2.0, waxing: elong < 180.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    // Reference values from Skyfield (DE421) for the same instants and places.
    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, mo, d, h, mi, 0).unwrap()
    }

    #[test]
    fn angle_diff_wraps() {
        assert_eq!(angle_diff(350.0, 10.0), 20.0);
        assert_eq!(angle_diff(10.0, 350.0), 20.0);
        assert_eq!(angle_diff(0.0, 180.0), 180.0);
    }

    include!("astro_reference.rs");
}
