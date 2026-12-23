//! The battlefields: where they lie, how their ground is shaped and what stands on them.
//!
//! Each map is a recipe, not a file: the terrain comes from seeded noise (rust-kernels'
//! `noise-kernels`) shaped by the map's hills, coast and valleys, then flattened under its
//! banners, camps and towns; [`crate::layout`] raises the walls, houses and tents from the
//! same seed.

use glam::{Vec2, Vec3};

use crate::Team;
use crate::maths::Exact;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapId {
    Hattin,
    Arsuf,
    Acre,
    Montgisard,
    Kerak,
    Jerusalem,
    Jaffa,
    Beirut,
}

impl MapId {
    /// Field identifier shared by game captures, dedicated servers and examples.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name.trim().to_lowercase().as_str() {
            "hattin" => MapId::Hattin,
            "arsuf" => MapId::Arsuf,
            "acre" => MapId::Acre,
            "montgisard" => MapId::Montgisard,
            "kerak" => MapId::Kerak,
            "jerusalem" => MapId::Jerusalem,
            "jaffa" => MapId::Jaffa,
            "beirut" => MapId::Beirut,
            _ => return None,
        })
    }

    pub const ALL: [MapId; 8] = [
        MapId::Hattin,
        MapId::Arsuf,
        MapId::Acre,
        MapId::Montgisard,
        MapId::Kerak,
        MapId::Jerusalem,
        MapId::Jaffa,
        MapId::Beirut,
    ];
}

/// The look of the land: which palette the ground and the vegetation take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    /// Dry basalt plateau with yellow grass and thorn scrub.
    Arid,
    /// Coastal plain: sand, dune grass and oak woods inland.
    Coastal,
    /// Green Judean foothills with olive groves.
    Green,
    /// Bare desert mountains and wadis.
    Desert,
}

#[derive(Clone, Copy, Debug)]
pub struct Hill {
    pub at: Vec2,
    pub radius: f32,
    pub height: f32,
    /// 1 for a smooth dome, larger for a flatter top with steeper flanks.
    pub plateau: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Sea {
    /// Unit direction from the land toward the sea.
    pub toward: Vec2,
    /// Signed distance from the map centre along `toward` where the beach meets the water.
    pub shore: f32,
}

#[derive(Clone, Debug)]
pub struct TerrainSpec {
    pub base: f32,
    pub rolling_amp: f32,
    pub rolling_scale: f32,
    pub detail_amp: f32,
    pub hills: Vec<Hill>,
    pub sea: Option<Sea>,
    /// A dry stream bed or valley: polyline, width and depth.
    pub valley: Option<(Vec<Vec2>, f32, f32)>,
    /// How much of the ground breaks out as rock (0..1).
    pub rockiness: f32,
}

/// What kind of settlement or works a map's layout raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settlement {
    /// A few stone houses around a well.
    Village,
    /// A walled city with towers, a breach and a siege camp before it.
    WalledCity,
    /// A ruined walled town.
    RuinedTown,
    /// A chapel ruin on a hill and farmsteads.
    Farmsteads,
    /// A castle on a spur.
    Castle,
}

#[derive(Clone, Debug)]
pub struct PointSpec {
    pub name: &'static str,
    pub at: Vec2,
    /// Who holds it when the battle begins.
    pub owner: Option<Team>,
}

/// Stable order for saved skirmish choices and the snapshot protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Hour {
    Own,
    Dawn,
    Noon,
    Dusk,
    Night,
    Cycle,
}

impl Hour {
    pub const ALL: [Self; 6] = [
        Self::Own,
        Self::Dawn,
        Self::Noon,
        Self::Dusk,
        Self::Night,
        Self::Cycle,
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|hour| hour.label().eq_ignore_ascii_case(name))
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Own => "Own",
            Self::Dawn => "Dawn",
            Self::Noon => "Noon",
            Self::Dusk => "Dusk",
            Self::Night => "Night",
            Self::Cycle => "Cycle",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lighting {
    /// Sun elevation and azimuth in degrees (azimuth 0 = from the north, 90 = from the east).
    pub sun_elevation: f32,
    pub sun_azimuth: f32,
    /// Visibility in metres for the haze.
    pub haze: f32,
    /// Exposure.
    pub ev100: f32,
}

#[derive(Clone, Debug)]
pub struct MapSpec {
    pub id: MapId,
    pub name: &'static str,
    pub date: &'static str,
    pub blurb: &'static str,
    pub seed: u64,
    /// Side of the square terrain, metres; the map is centred on the origin.
    pub size: f32,
    /// Half side of the playable square inside it.
    pub play_half: f32,
    pub biome: Biome,
    pub terrain: TerrainSpec,
    pub settlement: Settlement,
    pub settlement_at: Vec2,
    pub points: Vec<PointSpec>,
    /// Each team's rear spawn (camp), which cannot be captured.
    pub bases: [Vec2; 2],
    pub lighting: Lighting,
    /// Roads between named places, as polylines.
    pub roads: Vec<Vec<Vec2>>,
    /// Who attacks (spawns more aggressively, has more tickets) where it matters.
    pub attacker: Option<Team>,
    pub tickets: [u32; 2],
}

pub fn spec(id: MapId) -> MapSpec {
    match id {
        MapId::Hattin => hattin(),
        MapId::Arsuf => arsuf(),
        MapId::Acre => acre(),
        MapId::Montgisard => montgisard(),
        MapId::Kerak => kerak(),
        MapId::Jerusalem => jerusalem(),
        MapId::Jaffa => jaffa(),
        MapId::Beirut => beirut(),
    }
}

fn v(x: f32, z: f32) -> Vec2 {
    Vec2::new(x, z)
}

fn hattin() -> MapSpec {
    MapSpec {
        id: MapId::Hattin,
        name: "Horns of Hattin",
        date: "4 July 1187",
        blurb: "Parched and surrounded, the army of Jerusalem fights for the springs below the twin peaks of an extinct volcano. Saladin's host holds the water.",
        seed: 1187,
        size: 520.0,
        play_half: 165.0,
        biome: Biome::Arid,
        terrain: TerrainSpec {
            base: 0.0,
            rolling_amp: 7.0,
            rolling_scale: 140.0,
            detail_amp: 0.6,
            hills: vec![
                Hill {
                    at: v(-55.0, -120.0),
                    radius: 55.0,
                    height: 26.0,
                    plateau: 1.6,
                },
                Hill {
                    at: v(60.0, -125.0),
                    radius: 50.0,
                    height: 22.0,
                    plateau: 1.6,
                },
                Hill {
                    at: v(0.0, -150.0),
                    radius: 90.0,
                    height: 10.0,
                    plateau: 1.0,
                },
                Hill {
                    at: v(210.0, 160.0),
                    radius: 120.0,
                    height: 30.0,
                    plateau: 1.0,
                },
                Hill {
                    at: v(-230.0, 150.0),
                    radius: 110.0,
                    height: 24.0,
                    plateau: 1.0,
                },
            ],
            sea: None,
            valley: Some((
                vec![
                    v(-260.0, 40.0),
                    v(-120.0, 60.0),
                    v(-40.0, 30.0),
                    v(80.0, 70.0),
                    v(260.0, 40.0),
                ],
                14.0,
                3.0,
            )),
            rockiness: 0.55,
        },
        settlement: Settlement::Village,
        settlement_at: v(-95.0, 55.0),
        points: vec![
            PointSpec {
                name: "Springs of Kafr Hattin",
                at: v(-95.0, 55.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Northern Horn",
                at: v(60.0, -118.0),
                owner: None,
            },
            PointSpec {
                name: "The Saddle",
                at: v(0.0, -60.0),
                owner: None,
            },
            PointSpec {
                name: "Thorn Plateau",
                at: v(85.0, 40.0),
                owner: Some(Team::Crusaders),
            },
            PointSpec {
                name: "Southern Horn",
                at: v(-55.0, -114.0),
                owner: None,
            },
        ],
        bases: [v(130.0, 135.0), v(-140.0, -40.0)],
        lighting: Lighting {
            sun_elevation: 62.0,
            sun_azimuth: 150.0,
            haze: 2600.0,
            ev100: 14.0,
        },
        roads: vec![vec![
            v(130.0, 135.0),
            v(85.0, 40.0),
            v(0.0, -60.0),
            v(-95.0, 55.0),
            v(-140.0, -40.0),
        ]],
        attacker: None,
        tickets: [220, 220],
    }
}

fn arsuf() -> MapSpec {
    MapSpec {
        id: MapId::Arsuf,
        name: "Arsuf",
        date: "7 September 1191",
        blurb: "King Richard's column marches south along the coast. From the forest of Arsuf the Sultan's army falls upon the rearguard; the Hospitallers break ranks and charge.",
        seed: 1191,
        size: 520.0,
        play_half: 170.0,
        biome: Biome::Coastal,
        terrain: TerrainSpec {
            base: 2.0,
            rolling_amp: 4.5,
            rolling_scale: 110.0,
            detail_amp: 0.4,
            hills: vec![
                Hill {
                    at: v(180.0, -60.0),
                    radius: 130.0,
                    height: 16.0,
                    plateau: 1.0,
                },
                Hill {
                    at: v(120.0, 150.0),
                    radius: 80.0,
                    height: 10.0,
                    plateau: 1.2,
                },
                Hill {
                    at: v(-20.0, -170.0),
                    radius: 60.0,
                    height: 9.0,
                    plateau: 1.6,
                },
            ],
            sea: Some(Sea {
                toward: v(-1.0, 0.0),
                shore: 120.0,
            }),
            valley: None,
            rockiness: 0.15,
        },
        settlement: Settlement::RuinedTown,
        settlement_at: v(-20.0, -150.0),
        points: vec![
            PointSpec {
                name: "Arsuf Gate",
                at: v(-20.0, -150.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Coast Road",
                at: v(-60.0, 0.0),
                owner: None,
            },
            PointSpec {
                name: "Forest Edge",
                at: v(95.0, -20.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "The Orchard",
                at: v(30.0, 110.0),
                owner: Some(Team::Crusaders),
            },
        ],
        bases: [v(-70.0, 160.0), v(150.0, -130.0)],
        lighting: Lighting {
            sun_elevation: 34.0,
            sun_azimuth: 110.0,
            haze: 3200.0,
            ev100: 13.7,
        },
        roads: vec![vec![
            v(-70.0, 200.0),
            v(-70.0, 160.0),
            v(-60.0, 0.0),
            v(-40.0, -100.0),
            v(-20.0, -150.0),
            v(-15.0, -230.0),
        ]],
        attacker: None,
        tickets: [220, 220],
    }
}

fn acre() -> MapSpec {
    MapSpec {
        id: MapId::Acre,
        name: "Siege of Acre",
        date: "July 1191",
        blurb: "After two years of siege the walls of Acre are breached. The crusaders storm through the gap beneath the Accursed Tower while the garrison fights street by street.",
        seed: 1189,
        size: 520.0,
        play_half: 160.0,
        biome: Biome::Coastal,
        terrain: TerrainSpec {
            base: 3.0,
            rolling_amp: 3.0,
            rolling_scale: 120.0,
            detail_amp: 0.3,
            hills: vec![
                Hill {
                    at: v(170.0, 120.0),
                    radius: 120.0,
                    height: 14.0,
                    plateau: 1.0,
                },
                Hill {
                    at: v(30.0, 150.0),
                    radius: 70.0,
                    height: 5.0,
                    plateau: 1.0,
                },
            ],
            sea: Some(Sea {
                toward: v(-0.6, -0.8),
                shore: 150.0,
            }),
            valley: None,
            rockiness: 0.1,
        },
        settlement: Settlement::WalledCity,
        settlement_at: v(-60.0, -60.0),
        points: vec![
            PointSpec {
                name: "Siege Camp",
                at: v(70.0, 95.0),
                owner: Some(Team::Crusaders),
            },
            PointSpec {
                name: "The Breach",
                at: v(5.0, 2.0),
                owner: None,
            },
            PointSpec {
                name: "Accursed Tower",
                at: v(-28.0, -16.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Market Square",
                at: v(-70.0, -60.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Toron Hill",
                at: v(110.0, -10.0),
                owner: None,
            },
        ],
        bases: [v(120.0, 150.0), v(-110.0, -105.0)],
        lighting: Lighting {
            sun_elevation: 18.0,
            sun_azimuth: 255.0,
            haze: 3000.0,
            ev100: 13.0,
        },
        roads: vec![
            vec![v(120.0, 150.0), v(70.0, 95.0), v(30.0, 35.0), v(5.0, 2.0)],
            vec![v(110.0, -10.0), v(70.0, 95.0)],
        ],
        attacker: Some(Team::Crusaders),
        tickets: [260, 200],
    }
}

fn montgisard() -> MapSpec {
    MapSpec {
        id: MapId::Montgisard,
        name: "Montgisard",
        date: "25 November 1177",
        blurb: "The leper king Baldwin IV, sixteen years old, falls upon Saladin's scattered army in the hills near Ramla. Five hundred knights against an army.",
        seed: 1177,
        size: 520.0,
        play_half: 165.0,
        biome: Biome::Green,
        terrain: TerrainSpec {
            base: 0.0,
            rolling_amp: 12.0,
            rolling_scale: 120.0,
            detail_amp: 0.5,
            hills: vec![
                Hill {
                    at: v(-80.0, -90.0),
                    radius: 60.0,
                    height: 16.0,
                    plateau: 1.4,
                },
                Hill {
                    at: v(110.0, 80.0),
                    radius: 70.0,
                    height: 12.0,
                    plateau: 1.0,
                },
                Hill {
                    at: v(250.0, -200.0),
                    radius: 140.0,
                    height: 35.0,
                    plateau: 1.0,
                },
            ],
            sea: None,
            valley: Some((
                vec![
                    v(-260.0, 120.0),
                    v(-100.0, 60.0),
                    v(0.0, 0.0),
                    v(90.0, -60.0),
                    v(260.0, -120.0),
                ],
                18.0,
                4.0,
            )),
            rockiness: 0.3,
        },
        settlement: Settlement::Farmsteads,
        settlement_at: v(-80.0, -90.0),
        points: vec![
            PointSpec {
                name: "Hill Chapel",
                at: v(-80.0, -90.0),
                owner: None,
            },
            PointSpec {
                name: "The Ford",
                at: v(5.0, 2.0),
                owner: None,
            },
            PointSpec {
                name: "Olive Grove",
                at: v(100.0, 75.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Ramla Road",
                at: v(-95.0, 95.0),
                owner: Some(Team::Crusaders),
            },
        ],
        bases: [v(-150.0, 130.0), v(140.0, -100.0)],
        lighting: Lighting {
            sun_elevation: 22.0,
            sun_azimuth: 215.0,
            haze: 2100.0,
            ev100: 13.2,
        },
        roads: vec![vec![
            v(-150.0, 130.0),
            v(-95.0, 95.0),
            v(-20.0, 30.0),
            v(5.0, 2.0),
            v(100.0, 75.0),
            v(150.0, 150.0),
        ]],
        attacker: None,
        tickets: [200, 240],
    }
}

fn kerak() -> MapSpec {
    MapSpec {
        id: MapId::Kerak,
        name: "Wadi of Kerak",
        date: "1183",
        blurb: "Beneath the castle of Kerak, Reynald's garrison sallies into the wadi against the besiegers. Sand, scree and sheer valley walls.",
        seed: 1183,
        size: 520.0,
        play_half: 160.0,
        biome: Biome::Desert,
        terrain: TerrainSpec {
            base: 0.0,
            rolling_amp: 9.0,
            rolling_scale: 90.0,
            detail_amp: 0.8,
            hills: vec![
                Hill {
                    at: v(-170.0, 0.0),
                    radius: 110.0,
                    height: 34.0,
                    plateau: 1.5,
                },
                Hill {
                    at: v(180.0, 20.0),
                    radius: 120.0,
                    height: 30.0,
                    plateau: 1.3,
                },
                Hill {
                    at: v(10.0, -150.0),
                    radius: 55.0,
                    height: 24.0,
                    plateau: 2.2,
                },
            ],
            sea: None,
            valley: Some((
                vec![
                    v(-40.0, 260.0),
                    v(0.0, 120.0),
                    v(-10.0, 0.0),
                    v(15.0, -90.0),
                    v(0.0, -260.0),
                ],
                26.0,
                6.0,
            )),
            rockiness: 0.75,
        },
        settlement: Settlement::Castle,
        settlement_at: v(10.0, -150.0),
        points: vec![
            PointSpec {
                name: "Castle Gate",
                at: v(10.0, -118.0),
                owner: Some(Team::Crusaders),
            },
            PointSpec {
                name: "Dry Well",
                at: v(-5.0, -20.0),
                owner: None,
            },
            PointSpec {
                name: "Scree Slope",
                at: v(-75.0, 40.0),
                owner: None,
            },
            PointSpec {
                name: "Besiegers' Camp",
                at: v(20.0, 115.0),
                owner: Some(Team::Saracens),
            },
        ],
        bases: [v(60.0, -150.0), v(-10.0, 160.0)],
        lighting: Lighting {
            sun_elevation: 7.0,
            sun_azimuth: 95.0,
            haze: 3600.0,
            ev100: 11.9,
        },
        roads: vec![vec![
            v(10.0, -118.0),
            v(-5.0, -20.0),
            v(10.0, 60.0),
            v(20.0, 115.0),
            v(-10.0, 160.0),
        ]],
        attacker: None,
        tickets: [200, 220],
    }
}

/// Where the light comes from: a unit vector pointing from the scene toward the sun.
pub fn sun_direction(lighting: &Lighting) -> Vec3 {
    let el = lighting.sun_elevation.to_radians();
    let az = lighting.sun_azimuth.to_radians();
    // North is -Z, east is +X.
    Vec3::new(
        az.sine() * el.cosine(),
        el.sine(),
        -az.cosine() * el.cosine(),
    )
    .normalize()
}

fn jerusalem() -> MapSpec {
    MapSpec {
        id: MapId::Jerusalem,
        name: "Siege of Jerusalem",
        date: "September 1187",
        blurb: "After Hattin the Holy City has almost no knights left. Balian of Ibelin arms its burghers while Saladin's sappers bring down the wall by the Damascus Gate. Hold the breach, or storm it.",
        seed: 118_709,
        size: 520.0,
        play_half: 160.0,
        biome: Biome::Arid,
        terrain: TerrainSpec {
            base: 0.0,
            rolling_amp: 8.0,
            rolling_scale: 110.0,
            detail_amp: 0.5,
            hills: vec![
                Hill {
                    at: v(-55.0, -55.0),
                    radius: 95.0,
                    height: 12.0,
                    plateau: 1.8,
                },
                Hill {
                    at: v(130.0, -40.0),
                    radius: 70.0,
                    height: 22.0,
                    plateau: 1.2,
                },
                Hill {
                    at: v(40.0, 150.0),
                    radius: 90.0,
                    height: 9.0,
                    plateau: 1.0,
                },
            ],
            sea: None,
            valley: Some((
                vec![
                    v(-250.0, 60.0),
                    v(-100.0, 70.0),
                    v(30.0, 40.0),
                    v(70.0, -60.0),
                    v(60.0, -260.0),
                ],
                16.0,
                5.0,
            )),
            rockiness: 0.45,
        },
        settlement: Settlement::WalledCity,
        settlement_at: v(-60.0, -60.0),
        points: vec![
            PointSpec {
                name: "Saladin's Camp",
                at: v(70.0, 100.0),
                owner: Some(Team::Saracens),
            },
            PointSpec {
                name: "Breach by the Damascus Gate",
                at: v(5.0, -40.0),
                owner: None,
            },
            PointSpec {
                name: "Tower of David",
                at: v(-28.0, -16.0),
                owner: Some(Team::Crusaders),
            },
            PointSpec {
                name: "Temple Mount",
                at: v(-70.0, -60.0),
                owner: Some(Team::Crusaders),
            },
            PointSpec {
                name: "Mount of Olives",
                at: v(125.0, -35.0),
                owner: None,
            },
        ],
        bases: [v(-110.0, -105.0), v(120.0, 150.0)],
        lighting: Lighting {
            sun_elevation: 40.0,
            sun_azimuth: 120.0,
            haze: 3200.0,
            ev100: 13.6,
        },
        roads: vec![
            vec![
                v(120.0, 150.0),
                v(70.0, 100.0),
                v(30.0, 10.0),
                v(5.0, -40.0),
            ],
            vec![v(125.0, -35.0), v(70.0, 100.0)],
        ],
        attacker: Some(Team::Saracens),
        tickets: [200, 260],
    }
}

/// A landing across the grain of the coastal road, with a second route inland.
fn jaffa() -> MapSpec {
    let mut field = arsuf();
    field.id = MapId::Jaffa;
    field.name = "Battle of Jaffa";
    field.date = "August 1192";
    field.blurb = "Richard lands on the coast. The Franks must break out from the shore through the ruined town before the defenders close the road.";
    field.seed = 119_208;
    field.settlement_at = v(-32., -25.);
    field.terrain.rolling_amp = 2.8;
    field.terrain.hills = vec![Hill {
        at: v(95., -58.),
        radius: 85.,
        height: 12.,
        plateau: 1.4,
    }];
    field.bases = [v(-85., 140.), v(145., -95.)];
    field.points = vec![
        PointSpec {
            name: "Landing Beach",
            at: v(-88., 65.),
            owner: Some(Team::Crusaders),
        },
        PointSpec {
            name: "Ruined Gate",
            at: field.settlement_at,
            owner: None,
        },
        PointSpec {
            name: "Orchard",
            at: v(42., 48.),
            owner: None,
        },
        PointSpec {
            name: "Ramla Road",
            at: v(98., -55.),
            owner: Some(Team::Saracens),
        },
    ];
    let [beach, gate, orchard, road] = [0, 1, 2, 3].map(|i| field.points[i].at);
    field.roads = vec![
        vec![field.bases[0], beach, gate, road, field.bases[1]],
        vec![beach, orchard, road],
    ];
    field
}

/// The same city wall footprint as Acre, approached along a ravine from the east.
fn beirut() -> MapSpec {
    let mut field = acre();
    field.id = MapId::Beirut;
    field.name = "Beirut";
    field.date = "October 1197";
    field.seed = 119_710;
    field.terrain.base = 9.0;
    field.blurb = "A coastal stronghold on the road north from Sidon. Take the ridge to flank the siege camp, or press through the breach to the harbour.";
    field.terrain.sea = Some(Sea {
        toward: v(-1., 0.),
        shore: 145.,
    });
    field.terrain.hills = vec![
        Hill {
            at: v(100., -72.),
            radius: 98.,
            height: 24.,
            plateau: 1.6,
        },
        Hill {
            at: v(-18., 125.),
            radius: 65.,
            height: 11.,
            plateau: 1.2,
        },
    ];
    field.terrain.valley = Some((vec![v(195., 90.), v(95., 55.), v(24., 24.)], 22., 4.));
    field.bases[0] = v(135., 112.);
    field.points[0].at = v(86., 60.);
    field.points[2].name = "East Tower";
    field.points[3].name = "Harbour Quarter";
    field.points[4] = PointSpec {
        name: "Ridge Pass",
        at: v(85., -62.),
        owner: None,
    };
    field.roads = vec![
        vec![
            field.bases[0],
            field.points[0].at,
            v(52., 72.),
            v(24., 24.),
            field.points[1].at,
        ],
        vec![
            field.points[0].at,
            v(113., 18.),
            field.points[4].at,
            v(5., -55.),
        ],
    ];
    field.lighting.sun_azimuth = 82.;
    field
}
