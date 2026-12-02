// Generated from Skyfield 1.x + DE421 (apparent, topocentric, 10 °C / 1010 hPa refraction).
    #[test]
    fn reference_0() {
        let t = at(2025, 3, 18, 12, 13);
        let s = sun(t, 50.85, 4.35);
        assert!((s.elevation - (38.210)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 187.149) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, 50.85, 4.35);
        assert!((m.pos.elevation - (-48.290)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 303.639) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.8474).abs() < 0.01, "illum {}", m.illumination);
    }
    #[test]
    fn reference_1() {
        let t = at(2024, 6, 21, 4, 0);
        let s = sun(t, 51.5, -0.12);
        assert!((s.elevation - (1.529)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 52.189) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, 51.5, -0.12);
        assert!((m.pos.elevation - (-11.902)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 239.031) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.9893).abs() < 0.01, "illum {}", m.illumination);
    }
    #[test]
    fn reference_2() {
        let t = at(2023, 12, 1, 22, 30);
        let s = sun(t, -33.87, 151.21);
        assert!((s.elevation - (45.870)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 87.279) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, -33.87, 151.21);
        assert!((m.pos.elevation - (-0.279)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 299.756) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.7947).abs() < 0.01, "illum {}", m.illumination);
    }
    #[test]
    fn reference_3() {
        let t = at(2026, 9, 10, 15, 45);
        let s = sun(t, 40.71, -74.0);
        assert!((s.elevation - (50.962)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 152.483) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, 40.71, -74.0);
        assert!((m.pos.elevation - (53.572)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 161.504) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.003072).abs() < 0.01, "illum {}", m.illumination);
    }
    #[test]
    fn reference_4() {
        let t = at(2022, 1, 15, 9, 0);
        let s = sun(t, 64.15, -21.94);
        assert!((s.elevation - (-10.372)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 117.490) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, 64.15, -21.94);
        assert!((m.pos.elevation - (3.913)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 325.975) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.9384).abs() < 0.01, "illum {}", m.illumination);
    }
    #[test]
    fn reference_5() {
        let t = at(2025, 7, 4, 18, 20);
        let s = sun(t, 35.68, 139.69);
        assert!((s.elevation - (-12.643)).abs() < 0.05, "sun el {}", s.elevation);
        assert!(angle_diff(s.azimuth, 49.461) < 0.1, "sun az {}", s.azimuth);
        let m = moon(t, 35.68, 139.69);
        assert!((m.pos.elevation - (-39.804)).abs() < 0.5, "moon el {}", m.pos.elevation);
        assert!(angle_diff(m.pos.azimuth, 278.062) < 0.7, "moon az {}", m.pos.azimuth);
        assert!((m.illumination - 0.6824).abs() < 0.01, "illum {}", m.illumination);
    }
