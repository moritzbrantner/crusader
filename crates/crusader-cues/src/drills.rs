//! What the soldiers have practised with each weapon, as `examples/drill.rs` worked it out.

use crusader_melee::drill::Drill;
use crusader_melee::solid::Board;
use crusader_sim::soldier::MeleeWeapon;
use std::sync::OnceLock;

/// A weapon, the shield beside it, and whether he rides.
pub type Kit = (MeleeWeapon, Option<Board>, bool);

const ROUND: Option<Board> = Some(Board::Round(0.33));

/// Everything a soldier may find himself fighting with: his kit, the same once the shield is in
/// splinters, and on foot once the horse is dead.
pub const KITS: [Kit; 19] = [
    (MeleeWeapon::ArmingSword, Some(Board::Kite), false),
    (MeleeWeapon::ArmingSword, None, false),
    (MeleeWeapon::Falchion, None, false),
    (MeleeWeapon::GreatSword, None, false),
    (MeleeWeapon::Sabre, ROUND, false),
    (MeleeWeapon::Sabre, None, false),
    (MeleeWeapon::Sabre, None, true),
    (MeleeWeapon::Sabre, ROUND, true),
    (MeleeWeapon::Mace, Some(Board::Kite), false),
    (MeleeWeapon::Mace, None, false),
    (MeleeWeapon::Dagger, None, false),
    (MeleeWeapon::BeardedAxe, None, false),
    (MeleeWeapon::Spear, Some(Board::Kite), false),
    (MeleeWeapon::Spear, ROUND, false),
    (MeleeWeapon::Spear, None, false),
    (MeleeWeapon::Lance, Some(Board::Kite), true),
    (MeleeWeapon::Lance, None, true),
    (MeleeWeapon::Lance, Some(Board::Kite), false),
    (MeleeWeapon::Lance, None, false),
];

/// The drill for this kit, if there is one.
pub fn drill(kit: Kit) -> Option<&'static Drill> {
    static ALL: OnceLock<Vec<Drill>> = OnceLock::new();
    let all = ALL.get_or_init(|| read(include_bytes!("drills.bin")).unwrap_or_default());
    all.get(KITS.iter().position(|k| *k == kit)?)
}

/// The drills of [`KITS`] in their order.
pub fn read(mut from: &[u8]) -> Option<Vec<Drill>> {
    let mut all = Vec::with_capacity(KITS.len());
    while !from.is_empty() {
        let (d, much) = Drill::read(from)?;
        all.push(d);
        from = from.get(much..)?;
    }
    Some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::soldier::class_info;
    use crusader_sim::wire::CLASSES;

    #[test]
    fn every_soldier_has_practised_with_what_he_carries() {
        for class in CLASSES {
            let info = class_info(class);
            for shield in [crate::board(info), None] {
                for rides in [false, class.mounted()] {
                    let kit = (info.melee, shield, rides);
                    assert!(KITS.contains(&kit), "{class:?}: {kit:?}");
                }
            }
        }
    }

    #[test]
    fn every_kit_has_its_drill() {
        assert_eq!(
            read(include_bytes!("drills.bin")).map(|d| d.len()),
            Some(KITS.len())
        );
    }
}
