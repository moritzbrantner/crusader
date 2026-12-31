# Attacks and their limits

Every blow of the battles is worked out beforehand as one movement: wound up, struck, and back to
rest. The game only plays it. This page has the limits those movements are made within.

## Attack angles

Angles run clockwise from straight above, as the striker sees them: 90° is a blow from his right,
270° from his left.

| Angle | Stroke | Drawn back behind the crosshair |
| --- | --- | --- |
| 340–20° | overhead | 121° |
| 20–65° | falling forehand | 104° |
| 65–115° | level forehand | 109° |
| 115–160° | rising forehand | 78° |
| **160–200°** | **none** | |
| 200–245° | rising backhand | 88° |
| 245–295° | level backhand | 115° |
| 295–340° | falling backhand | 117° |

- Between the middles of two strokes a blow is made of both, so a little further round is always
  nearly the same blow.
- Nobody cuts straight up between his own feet. A blow wanted from 160–200° comes from the nearer
  end of that gap. While he winds up he may be led across it.
- Beside a shield a low or level backhand (200–280°) is drawn back 58° only, so that the blade
  stays before the shield; from there to 320° it goes over into the full 117° over the shoulder.
- A rider strikes from no lower than 100° on either side; his horse is below that.
- A stab comes from the hip, or from over the shoulder. A spear and a lance only stab.
- How far a blow carries past the crosshair depends on the weapon (`Way` in `strokes.rs`): a dagger
  54°, a mace 63°, a bearded axe 69°, a sword 77°, a great sword 86°, a sabre 89°.

`crates/crusader-melee/src/strokes.rs` has these numbers and the way of hand and elbow.

## The rules of a fight

`crates/crusader-sim/src/rules.rs` has these numbers; the combat greybox has a slider for each.
Blows go at 0.67 of the speeds written beside each weapon, so that they can be seen and answered: the times to
wind up, charge and strike are half as long again as given here.

- **Stab or slash:** a button let go within 0.16 s stabs. Held, it winds up a slash, led round with
  the mouse. Once ready it is charged for another 0.7 s, up to half as hard again.
- **Leading on:** let go, a slash is still led round until it reaches the crosshair, up to 35°.
- **Guard:** a weapon stops blows within 45° of the side it is held to. A shield covers
  75°, stops arrows and lances from the front, and wears. It turns toward a new side at 270° a second;
  a blade is there at once.
- **Shield driven aside:** a blow it stops without a parry pushes it 60° on, and for 1.4 s it turns at
  a third of its speed. The striker is ready again in two thirds of a second.
- **Parry:** a guard toward the blow, raised at most 0.25 s before it lands. The striker stands open
  for 0.95 s, and the next blow against him is ready in half the time.
- **Breath:** a blow costs 0.09 of it (two-handed 0.12), a blow stopped 0.18 (from an axe, a mace or
  a great sword 0.27), up to 1.6 times that if it was charged, a kick 0.1, a feint 0.04. It comes
  back in four seconds, much slower behind a raised guard. Without enough of it a guard breaks and
  he reels for 0.9 s; nearly without any he strikes slowly.
- **Blades that meet** in the middle of two blows stop each other.

## Joints

| Joint | Range |
| --- | --- |
| trunk against the hips' lead | turned 42° either way, 18° forward, 6° back, 13° aside |
| collarbone | 6° down to 32° up, 18° back to 28° forward |
| upper arm, turned about itself | 82° inward, 52° outward, 90° outward when raised aside |
| elbow | 4–138° |
| forearm, from thumb up | 78° palm up, 74° palm down |
| wrist | 52° back, 48° toward the palm, 30° and 20° aside |
| wrist under a shield's straps | 10° and 16°, 12° aside |

`crates/crusader-melee/src/upper.rs` has them.

## Nothing goes through anything

Head, trunk, legs, arms, shield, weapon with its crossguard or head, and the horse are solid
(`solid.rs`). A planned movement keeps 1.4 cm between them where there is room. Where one movement
passes into another, or he runs, he gives way to what he would touch, softly. A blow that is
stopped by shield or blade recoils the way it came, body and legs with it.

Men afoot keep 1.25 m from a foe (less with a short weapon) and 0.8 m from a friend, softly (`march.rs`), and their arms make
room, slowly, for the bodies and shields of those about them (`crowd.rs`). Two blades may still
cross for a moment, and a blow goes into the man it is meant for before it recoils.

## Working them out

`cargo run --release -p crusader-cues --example drill` writes `crates/crusader-cues/src/drills.bin`.
It takes five to ten minutes. Run it again whenever strokes, bodies, shields or the measurements of a
weapon change; `-- Sabre` renews only kits with that in their name.

Then look at what came of it:

- `--example clear` must end with 0 things wrong: nothing deeper than 1.2 cm in anything else, no
  joint out of its range, no hand off the grip, no arm that flicks or trembles. Where one movement breaks off into
  another a touch of a few ticks is let pass. CI runs the same.
- `--example battle` poses everyone in a real battle of bots and says how much their arms tremble
  in it, and how often something is in something else, of himself or of others.
- `--example smooth` lists for every blow how much the arms tremble from one tick to the next and
  how far the weapon is from the one the battle strikes with.

The arms still find their own way, frame by frame, for bows, crossbows and a couched lance.
