//! Every number worth arguing about, by name, so the greybox can offer sliders for them.

macro_rules! tuning {
    ($($name:ident: $value:expr, $min:expr, $max:expr, $label:expr;)*) => {
        #[derive(Clone, Debug)]
        pub struct Tuning { $(#[doc = $label] pub $name: f32,)* }
        impl Default for Tuning {
            fn default() -> Self { Self { $($name: $value,)* } }
        }
        impl Tuning {
            /// (name, value, least, most, label)
            pub fn list(&self) -> Vec<(&'static str, f32, f32, f32, &'static str)> {
                vec![$((stringify!($name), self.$name, $min, $max, $label),)*]
            }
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

tuning! {
    swing_speed: 1.0, 0.5, 1.6, "Swing speed";
    tap_time: 0.16, 0.05, 0.3, "Shorter than this is a stab (s)";
    charge_time: 0.7, 0.2, 1.5, "Time to a full charge (s)";
    charge: 0.5, 0.0, 1.5, "Harder when charged";
    windup_time: 0.32, 0.05, 0.8, "Shortest wind-up (s)";
    windup_speed: 1.0, 0.4, 2.0, "Wind-up speed";
    steer: 0.8, 0.0, 2.5, "Mouse bends the arc";
    steer_limit: 35.0, 0.0, 110.0, "Most an arc can bend (°)";
    pull: 0.3, 0.0, 0.8, "Mouse drives the blade faster";
    dial_speed: 1.0, 0.3, 3.0, "Mouse moves the weapon";
    parry_window: 0.17, 0.05, 0.5, "Parry window (s)";
    parry_opening: 0.8, 0.2, 1.5, "Parried foe stays open (s)";
    sweep_parry: 1.8, 0.8, 6.0, "Beat a blow aside (guard m/s)";
    guard_size: 0.07, 0.02, 0.25, "Guard thickness (m)";
    guard_assist: 0.0, 0.0, 1.0, "Guard finds the blow by itself";
    block_cost: 1.0, 0.0, 3.0, "Stamina lost blocking";
    damage: 0.9, 0.2, 3.0, "Damage";
    stagger: 1.0, 0.0, 2.0, "Stagger when hit";
    lunge: 1.0, 0.0, 2.5, "Step into a blow";
    move_speed: 1.0, 0.5, 1.6, "Movement speed";
    face_assist: 0.6, 0.0, 1.0, "Face the foe while fighting";
    friendly: 1.0, 0.0, 1.0, "Arrows hit friends too (0 no, 1 yes)";
    arrows: 1.0, 0.2, 2.5, "Arrow damage";
    horse_speed: 1.0, 0.5, 1.5, "Horses' speed";
    lance: 1.0, 0.2, 2.5, "Couched lance";
    trample: 1.0, 0.0, 2.5, "Ridden down";
    brace: 1.0, 0.0, 2.5, "Spears against horses";
    crowd: 2.0, 1.0, 6.0, "Bots striking one man at once";
}
