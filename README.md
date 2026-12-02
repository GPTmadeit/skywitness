# skywitness

**Tell it what you can see in a photo or video, and it tells you when it could have been taken.**

Chronolocation (working out *when* footage was shot) is a core step in verifying images from conflicts, protests, disasters and viral claims. Today it's done by hand: you check a sun calculator for shadow angles, then a moon calculator, then a weather archive, one guessed date at a time, and cross-reference them in your head.

skywitness turns this around. You describe the footage once. It checks **every 10 minutes across a date window** (days, weeks, up to a year) against the sun, the moon and the recorded weather at that place, and shows you **every moment that fits all of it**. It can also give a verdict on a specific claimed time, and it tells you which observation rules out the most time.

```
$ skywitness solve --place Edinburgh --from 2025-09-01 --to 2025-11-30 \
    --shadows yes --shadow-bearing 40±8 --shadow-ratio 2.8 --ground dry --wind calm \
    --claim "2025-10-21 15:20"

               00    03    06    09    12    15    18    21
Mon 2025-09-01  · · ·  20 days, nothing fits (through Sat 2025-09-20)
Sun 2025-09-21  ·······························▒▒▒··············
...
Sun 2025-10-12  ····························▒████···············
Mon 2025-10-13  ····························▒████···············
Tue 2025-10-14  ····························▒████···············

result  12 h 50 min of 91 d 1 h checked (0.6%) fit everything, in 12 separate windows

power   share of the window each observation rules out on its own
  shadows point 40° ±8                89.4% ■■■■■■■■■■■■■■■■■■■■■■■■■■■
  shadow/height 2.80 (sun 19.7° ±2.5)  84.9% ■■■■■■■■■■■■■■■■■■■■■■■■■
  sharp shadows                       72.4% ■■■■■■■■■■■■■■■■■■■■■■
  ...

claim   Tue 2025-10-21 15:20 → INCONSISTENT (score 0.00)
      ✘ sharp shadows                      0 min sunshine that hour, sun +16.9°
      ✘ ground: dry                        0.6 mm last 6 h, 3.7 mm last 24 h
      nearest fitting window: Sat 2025-10-18 14:40 – 15:40 (2 d 23 h earlier)
```

Three months narrowed to under 13 hours, and the claimed date is ruled out with the reasons shown.

## Install

Download the binary for your platform from the [latest release](https://github.com/GPTmadeit/skywitness/releases/latest), make it executable, and put it on your PATH:

```sh
chmod +x skywitness-x86_64-unknown-linux-gnu
mv skywitness-x86_64-unknown-linux-gnu ~/.local/bin/skywitness
```

Or build from source with `cargo install --git https://github.com/GPTmadeit/skywitness`.

**Updating:** `skywitness update` downloads the newest release for your platform, checks it against the published SHA-256 sums and replaces itself. `skywitness update --check` only reports whether a newer version exists.

## Usage

```sh
skywitness solve --place "Kharkiv" --from 2025-03-01 --to 2025-04-15 --light day --sky overcast --ground snow
skywitness solve --at 48.8584,2.2945 --claim "2025-06-02 19:30" --shadows yes --shadow-bearing ESE
skywitness solve --at 50.45,30.52 --tz Europe/Kyiv --offline --from 2025-01-01 --to 2025-12-31 \
    --light night --moon-phase full --moon-bearing E±15 --moon-elevation 10
skywitness sky --place Edinburgh --time "2025-10-14 15:20"     # what the sky and weather were at one moment
```

Where: `--at LAT,LON` or `--place NAME`. Times are typed and shown in the place's local time zone (override with `--tz`; add `Z` for UTC). `--json` prints machine-readable output for scripts and reports.

### Observations

| Flag | What you see | How it's checked |
|---|---|---|
| `--light day/golden/sunrise/sunset/twilight/night` | overall light | sun elevation band (sunrise/sunset also check whether the sun is rising) |
| `--sky clear/partly/overcast` | cloud | modelled total cloud cover |
| `--shadows yes/no` | sharp shadows, or flat diffuse light | sun above horizon **and** recorded sunshine minutes in that hour |
| `--shadow-bearing 310±5` | compass direction shadows point | sun azimuth + 180° |
| `--shadow-ratio 1.6` | shadow length ÷ height of the object | sun elevation = atan(1/ratio) |
| `--sun-bearing`, `--sun-elevation` | the sun itself in shot | sun position |
| `--ground dry/wet/snow/no-snow` | the ground | rain in the last 6 / 24 h, snow depth |
| `--falling rain/snow/nothing` | precipitation in shot | precipitation that hour and the weather code |
| `--fog yes/no` | fog or mist | weather code (weak evidence, see below) |
| `--wind-from W±30`, `--wind calm/breezy/strong` | flags, smoke, trees | 10 m wind direction and speed |
| `--temp-above 20`, `--temp-below 0` | t-shirts, visible breath, ice | 2 m temperature |
| `--moon yes/no`, `--moon-phase waxing-crescent`, `--moon-bearing`, `--moon-elevation` | the moon | moon position and phase |

Bearings take degrees or compass points (`SE`, `NNW`), with an optional tolerance (`135±5`, `135+-5` or `135/5`).

**Measuring a shadow bearing:** find the street or wall the shadow runs along on a map or satellite image, read that line's compass bearing, and note which way along it the shadow points. **Shadow ratio:** pick something vertical whose height you can estimate (a person ≈ 1.7 m, a door ≈ 2 m, a lamp post) and compare it with the length of its shadow on flat ground.

### Reading the output

- **Timeline:** one row per day, two cells per hour. `█` fits everything, `▒` marginal, `·` ruled out. Runs of empty days are folded into one line.
- **Windows:** each run of fitting moments, with every check explained at its best moment.
- **Power:** how much of the window each observation rules out on its own. Use it to see which details are doing the work, and which are worth measuring more carefully.
- **Claim:** `CONSISTENT`, `DOUBTFUL` or `INCONSISTENT`, with the failing checks and the nearest time that would fit.

Each check scores 0–1 and falls off softly outside its tolerance. A moment **fits** when the product of the scores is at least 0.5 and no single check is below 0.3.

## What it can and can't tell you

- **The astronomy is accurate.** Sun positions match Skyfield/JPL DE421 to within 0.05° and the moon to within 0.5° (the test suite checks this). Any error almost always comes from your measurement, so give an honest tolerance.
- **The weather is a model, not a witness.** History comes from [Open-Meteo](https://open-meteo.com/): ERA5/ECMWF reanalysis on a ~10–25 km grid for the past, and the operational model analysis for the last ~6 days. Local showers, fog, valley inversions and city effects can be missed. A single weather mismatch is a reason for doubt, not proof. Fog is scored as weak evidence on purpose.
- **"Fits" means not contradicted.** A time that fits is still only one candidate. Use skywitness to narrow the search and to test claims, then confirm with other evidence.
- Shadow geometry assumes flat, level ground and a vertical object.
- Future dates have no weather. Weather checks with no data are reported as unchecked and don't count either way.

## Credits

- Weather and geocoding: [Open-Meteo](https://open-meteo.com/) (CC BY 4.0), with ERA5 data from the Copernicus Climate Change Service / ECMWF. The free API is for non-commercial use. Archive responses are cached in `~/.cache/skywitness`.
- Solar algorithm after NOAA / Jean Meeus, *Astronomical Algorithms*; lunar position after Meeus, chapter 47.
- Reference values in the tests come from [Skyfield](https://rhodesmill.org/skyfield/).

MIT licensed.
