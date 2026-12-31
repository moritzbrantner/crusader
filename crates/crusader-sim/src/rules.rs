//! Every number of the fight worth arguing about, by name, so that the combat greybox can offer a
//! slider for each. A battle fights by the defaults; what a weapon does by itself is in
//! [`crate::soldier::melee_stats`].

macro_rules! rules {
    ($($name:ident: $value:expr, $min:expr, $max:expr, $label:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Rules { $(#[doc = $label] pub $name: f32,)* }
        impl Default for Rules {
            fn default() -> Self { Self { $($name: $value,)* } }
        }
        impl Rules {
            /// (name, value, least, most, label)
            pub fn list(&self) -> Vec<(&'static str, f32, f32, f32, &'static str)> {
                vec![$((stringify!($name), self.$name, $min, $max, $label),)*]
            }
            /// How far round to each side a raised guard stops blows, degrees.
            pub fn reaches(&self, shield: bool) -> f32 {
                if shield { self.shield } else { self.covers }
            }
            /// Whether there is a rule of that name to set.
            pub fn set(&mut self, name: &str, value: f32) -> bool {
                match name {
                    $(stringify!($name) => self.$name = value.clamp($min, $max),)*
                    _ => return false,
                }
                true
            }
        }
    };
}

rules! {
    pace: 0.67, 0.5, 1.6, "Speed of blows";
    tap: 0.16, 0.05, 0.3, "Shorter than this is a stab (s)";
    charging: 0.7, 0.2, 1.5, "Time to a full charge (s)";
    charge: 0.5, 0.0, 1.5, "Harder when fully charged";
    led: 35.0, 0.0, 90.0, "Most a blow is led round once let go (°)";
    covers: 45.0, 15.0, 90.0, "How far a weapon guards round (°)";
    shield: 75.0, 30.0, 180.0, "How far a shield reaches round (°)";
    turning: 270.0, 90.0, 720.0, "How fast a raised shield follows (°/s)";
    aside: 60.0, 0.0, 120.0, "A blow drives a shield aside (°)";
    driven: 1.4, 0.0, 3.0, "And it stays slow for (s)";
    parry: 0.25, 0.05, 0.5, "Parry window (s)";
    opening: 0.95, 0.2, 1.5, "Parried foe stays open (s)";
    breath: 1.0, 0.0, 3.0, "Breath that blows and guards cost";
    damage: 1.0, 0.2, 3.0, "Damage";
    stagger: 1.0, 0.0, 2.0, "Stagger when hit";
}

#[test]
fn rules_are_set_by_name_and_within_bounds() {
    let mut r = Rules::default();
    assert!(r.set("parry", 9.0) && r.parry == 0.5);
    assert!(!r.set("nothing", 1.0));
}
