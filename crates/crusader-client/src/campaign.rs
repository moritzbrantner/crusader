//! The campaign: the wars of Outremer from Montgisard to Beirut, fought in order for one side.
//! Each battle must be won to march on to the next; the enemy grows harder and the hosts larger
//! as the war goes on. Progress is kept in the `Save` scope of [`crate::settings`].

use crusader_sim::maps::MapId;
use crusader_sim::{BattleConfig, Team};

pub struct CampaignBattle {
    pub map: MapId,
    /// Soldiers per army in the field at once.
    pub army_size: usize,
    /// How well the enemy fights, 0..1.
    pub difficulty: f32,
    /// The hour it is fought at (see [`crate::daylight::HOURS`]).
    pub hour: usize,
    /// What the Franks are told before it.
    pub cross: &'static str,
    /// What the Sultan's men are told before it.
    pub sultan: &'static str,
}

pub const BATTLES: [CampaignBattle; 8] = [
    CampaignBattle {
        map: MapId::Montgisard,
        army_size: 40,
        difficulty: 0.3,
        hour: 0,
        cross: "Saladin has marched past Ascalon toward Jerusalem with his army strung out and his baggage heavy. The young King Baldwin, sick with leprosy, has slipped out with a few hundred knights and the Templars of Gaza. Strike his column before it can form.",
        sultan: "The road to Jerusalem lies open and the Franks are shut up in Ascalon. Your men are scattered foraging when a dust cloud rises at Montgisard. Rally to the standard and hold the field.",
    },
    CampaignBattle {
        map: MapId::Kerak,
        army_size: 44,
        difficulty: 0.4,
        hour: 0,
        cross: "Reynald of Châtillon has raided the Red Sea and the Hajj road; now Saladin has come for his castle of Kerak in the middle of a wedding feast. The garrison sallies into the wadi below: drive the besiegers from the valley before their mangonels bring down the walls.",
        sultan: "Reynald, breaker of truces, hides behind the walls of Kerak, and now his garrison has sallied into the wadi. Throw them back up the valley and hold it before the Franks bring relief.",
    },
    CampaignBattle {
        map: MapId::Hattin,
        army_size: 52,
        difficulty: 0.5,
        hour: 2,
        cross: "The army of Jerusalem has marched from Sephoria without water, and Saladin's host has ringed it on the Horns of Hattin. The springs below are your only hope. Break through, or the kingdom falls with you.",
        sultan: "The Franks are parched and surrounded on the Horns of Hattin; the grass burns around them. Hold the springs, keep them from the water, and the True Cross is yours.",
    },
    CampaignBattle {
        map: MapId::Jerusalem,
        army_size: 56,
        difficulty: 0.55,
        hour: 1,
        cross: "After Hattin there is no army left. Balian of Ibelin has knighted every boy who can hold a sword. Saladin's miners have brought down the northern wall: hold the breach and the holy places.",
        sultan: "Jerusalem is all but undefended. The miners have brought down a stretch of the northern wall. Storm the breach and take the city for Islam after eighty-eight years.",
    },
    CampaignBattle {
        map: MapId::Acre,
        army_size: 60,
        difficulty: 0.65,
        hour: 3,
        cross: "Two years before the walls of Acre, and now the kings of England and France have come. The Accursed Tower is breached at last. Carry the breach and the city will fall.",
        sultan: "The garrison of Acre has held for two years, but the Franks have brought down the Accursed Tower. Hold the breach until the Sultan's army can break their lines from behind.",
    },
    CampaignBattle {
        map: MapId::Arsuf,
        army_size: 64,
        difficulty: 0.75,
        hour: 0,
        cross: "King Richard marches south along the coast to Jaffa, the fleet at his right hand. At the forest of Arsuf the whole of Saladin's army falls upon the column. Keep the order until the moment to charge.",
        sultan: "The Franks' column crawls down the coast under a rain of arrows. At Arsuf the Sultan throws his whole army at their rearguard. Break their order and the Lionheart's march ends here.",
    },
    CampaignBattle {
        map: MapId::Jaffa,
        army_size: 68,
        difficulty: 0.8,
        hour: 1,
        cross: "Land at Jaffa and drive inland. Take the ruined gate before the enemy can cut the beach road behind you.",
        sultan: "Richard has landed on the coast. Cover the orchard with archers and ride down the beach road to split his line.",
    },
    CampaignBattle {
        map: MapId::Beirut,
        army_size: 72,
        difficulty: 0.85,
        hour: 3,
        cross: "The road north leads to Beirut. Secure the siege camp to keep stones falling on the walls, then push through to the harbour.",
        sultan: "Ride out through the pass to silence the siege engines. If the camp holds, draw the enemy into the narrow streets.",
    },
];

impl CampaignBattle {
    pub fn briefing(&self, team: Team) -> &'static str {
        match team {
            Team::Crusaders => self.cross,
            Team::Saracens => self.sultan,
        }
    }

    pub fn config(&self, team: Team, seed: u64) -> BattleConfig {
        BattleConfig {
            map: self.map,
            army_size: self.army_size,
            player_team: team,
            difficulty: self.difficulty,
            seed,
        }
    }
}

/// Where the campaign stands after a battle: `won` advances it, a defeat leaves it where it was.
pub fn after_battle(
    c: crate::settings::Campaign,
    won: bool,
    kills: u32,
    deaths: u32,
) -> crate::settings::Campaign {
    crate::settings::Campaign {
        next: if won {
            (c.next + 1).min(BATTLES.len())
        } else {
            c.next
        },
        kills: c.kills + kills,
        deaths: c.deaths + deaths,
        ..c
    }
}

/// Whether the war has been won.
pub fn finished(c: &crate::settings::Campaign) -> bool {
    c.next >= BATTLES.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Campaign;

    #[test]
    fn battles_run_in_historical_order_and_grow_harder() {
        let years = [1177, 1183, 1187, 1187, 1191, 1191, 1192, 1197];
        for (b, y) in BATTLES.iter().zip(years) {
            let spec = crusader_sim::maps::spec(b.map);
            assert!(
                spec.date.contains(&y.to_string()),
                "{} is not {y}",
                spec.date
            );
        }
        for w in BATTLES.windows(2) {
            assert!(w[1].difficulty > w[0].difficulty);
            assert!(w[1].army_size >= w[0].army_size);
        }
        let maps: std::collections::HashSet<_> = BATTLES.iter().map(|b| b.map).collect();
        assert_eq!(maps.len(), MapId::ALL.len(), "every field is fought once");
    }

    #[test]
    fn a_victory_marches_on_and_a_defeat_does_not() {
        let c = Campaign {
            team: Some(Team::Crusaders),
            next: 2,
            kills: 10,
            deaths: 3,
        };
        let lost = after_battle(c, false, 4, 2);
        assert_eq!((lost.next, lost.kills, lost.deaths), (2, 14, 5));
        let won = after_battle(c, true, 6, 0);
        assert_eq!(won.next, 3);
        let mut last = Campaign {
            next: BATTLES.len() - 1,
            ..c
        };
        last = after_battle(last, true, 0, 0);
        assert!(finished(&last));
        assert_eq!(after_battle(last, true, 0, 0).next, BATTLES.len());
    }
}
