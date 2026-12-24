//! The light of the hour: the sun's way over the sky, exposure, and the haze's colour with it.

use glam::{Vec3, Vec4};

use crusader_sim::maps::{Hour, Lighting};

pub const HOURS: [Hour; 6] = Hour::ALL;

/// Use simulation time so pauses, late joins and spectators see the same sky.
pub fn lighting_for(own: Lighting, hour: Hour, seconds: f32) -> Lighting {
    match hour {
        Hour::Dawn => Lighting {
            sun_elevation: 7.0,
            sun_azimuth: 95.0,
            ev100: 12.0,
            ..own
        },
        Hour::Noon => Lighting {
            sun_elevation: 66.0,
            sun_azimuth: 170.0,
            ev100: 14.6,
            ..own
        },
        Hour::Dusk => Lighting {
            sun_elevation: 5.0,
            sun_azimuth: 268.0,
            ev100: 11.6,
            ..own
        },
        Hour::Night => Lighting {
            sun_elevation: -30.0,
            sun_azimuth: 290.0,
            ev100: 1.2,
            haze: own.haze * 0.6,
        },
        Hour::Own => own,
        Hour::Cycle => {
            let keys = [
                (0., Hour::Dawn),
                (7., Hour::Noon),
                (14., Hour::Dusk),
                (16., Hour::Night),
                (20., Hour::Night),
                (22., Hour::Dawn),
            ];
            let minute = (seconds / 60.).rem_euclid(22.);
            let i = keys
                .partition_point(|(at, _)| *at <= minute)
                .clamp(1, keys.len() - 1);
            let (start, from) = keys[i - 1];
            let (end, to) = keys[i];
            let a = lighting_for(own, from, 0.);
            let b = lighting_for(own, to, 0.);
            let t = (minute - start) / (end - start);
            let mix = |x: f32, y: f32| x + (y - x) * t;
            let turn = (b.sun_azimuth - a.sun_azimuth).rem_euclid(360.);
            Lighting {
                sun_elevation: mix(a.sun_elevation, b.sun_elevation),
                sun_azimuth: a.sun_azimuth + turn * t,
                ev100: mix(a.ev100, b.ev100),
                haze: mix(a.haze, b.haze),
            }
        }
    }
}

/// The haze's colour over `biome` with the sun at `sun_elevation` degrees. Fog is blended in
/// after exposure, so it must darken with the light itself: by day it is the biome's dust or
/// sea air, at sunrise and sunset it warms and dims, and by night it is a dark moonlit blue.
pub fn fog_color_for(biome: crusader_sim::maps::Biome, sun_elevation: f32) -> Vec4 {
    let day = match biome {
        crusader_sim::maps::Biome::Green => Vec3::new(0.37, 0.48, 0.61),
        crusader_sim::maps::Biome::Coastal => Vec3::new(0.42, 0.54, 0.67),
        _ => Vec3::new(0.55, 0.53, 0.52),
    };
    let golden = Vec3::new(0.62, 0.44, 0.3);
    let night = Vec3::new(0.012, 0.017, 0.032);
    let c = if sun_elevation >= 15.0 {
        day
    } else if sun_elevation >= 2.0 {
        golden.lerp(day, (sun_elevation - 2.0) / 13.0)
    } else if sun_elevation >= -8.0 {
        night.lerp(golden * 0.6, (sun_elevation + 8.0) / 10.0)
    } else {
        night
    };
    c.extend(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::maps::{self, MapId};

    #[test]
    fn cycle_repeats_and_fixed_hours_ignore_elapsed_time() {
        for map in [MapId::Hattin, MapId::Acre] {
            let own = maps::spec(map).lighting;
            for (minute, preset) in [
                (0., Hour::Dawn),
                (7., Hour::Noon),
                (14., Hour::Dusk),
                (18., Hour::Night),
                (22., Hour::Dawn),
            ] {
                let at = lighting_for(own, Hour::Cycle, minute * 60.);
                let fixed = lighting_for(own, preset, 0.);
                assert!((at.sun_elevation - fixed.sun_elevation).abs() < 0.001);
                assert!((at.ev100 - fixed.ev100).abs() < 0.001);
                assert_eq!(fixed.ev100, lighting_for(own, preset, 999.).ev100);
            }
            let morning = lighting_for(own, Hour::Cycle, 180.);
            assert!((7.0..66.0).contains(&morning.sun_elevation));
        }
    }
}
