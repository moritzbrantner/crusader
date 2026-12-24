//! Finds a whole movement of trunk and arms at once: every moment of it in the joints' ranges and
//! clear of body, shield and weapon, near what is asked, and with no more jerk than it takes.
//! It is worked out beforehand (`crusader-cues --example drill`); the game only plays it.

use super::*;

/// One moment of a movement: what is asked, how much each hand minds it, and a pose it must have.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub task: Task,
    pub minds: [f32; 2],
    pub pin: Option<Upper>,
}

/// The room everything keeps, metres.
const ROOM: f32 = 0.014;
/// And as he goes, whatever his legs do.
const SPACE: f32 = 0.03;
/// What he holds keeps more from a horse, which goes up and down under him, and some from legs that
/// may walk.
const ASTIR: f32 = 0.08;
/// How much jerk and acceleration weigh against what is asked.
const JERK: f64 = 34.0;
const PUSH: f64 = 5.0;
/// Joined freedoms: what one moment shares with the three before it.
const BAND: usize = 4 * FREE;

/// How a freedom's haste weighs against the others'.
fn heft(n: usize) -> f64 {
    match n {
        0..TRUNK => 2.5,
        SLIDE => 6.0,
        _ => [1.6, 1.6, 1.0, 0.8, 1.0, 0.8, 0.45, 0.6, 0.6, 0.6][(n - TRUNK) % ARM],
    }
}

/// Lower half of a symmetric system in which only near moments are joined.
struct Banded {
    n: usize,
    a: Vec<f64>,
    b: Vec<f64>,
}

impl Banded {
    fn new(n: usize) -> Self {
        Self {
            n,
            a: vec![0.0; n * BAND],
            b: vec![0.0; n],
        }
    }

    fn add(&mut self, i: usize, j: usize, x: f64) {
        self.a[i * BAND + (i - j)] += x;
    }

    fn solve(mut self) -> Vec<f64> {
        for i in 0..self.n {
            let from = i.saturating_sub(BAND - 1);
            for j in from..=i {
                let least = from.max(j.saturating_sub(BAND - 1));
                let mut s = self.a[i * BAND + (i - j)];
                for k in least..j {
                    s -= self.a[i * BAND + (i - k)] * self.a[j * BAND + (j - k)];
                }
                self.a[i * BAND + (i - j)] = if i == j {
                    s.max(1e-9).sqrt()
                } else {
                    s / self.a[j * BAND]
                };
            }
        }
        for i in 0..self.n {
            for j in i.saturating_sub(BAND - 1)..i {
                self.b[i] -= self.a[i * BAND + (i - j)] * self.b[j];
            }
            self.b[i] /= self.a[i * BAND];
        }
        for i in (0..self.n).rev() {
            for j in i + 1..(i + BAND).min(self.n) {
                self.b[i] -= self.a[j * BAND + (j - i)] * self.b[j];
            }
            self.b[i] /= self.a[i * BAND];
        }
        self.b
    }
}

impl Upper {
    /// How far each freedom is outside its range.
    fn outside(&self, t: &Task) -> [f32; FREE] {
        let mut d = [0.0; FREE];
        let (down, up) = t.haft.map_or((0.0, 0.0), |h| (h.1, h.2));
        d[SLIDE] = self.slide.clamp(-down, up) - self.slide;
        for (k, a) in self.arms.iter().enumerate() {
            let at = TRUNK + ARM * k;
            for (n, x) in [
                (RAISE, a.collar[0]),
                (FORTH, a.collar[1]),
                (FLEX, a.flex),
                (ROLL, a.roll),
                (BEND, a.bend),
                (TILT, a.tilt),
                (SLANT, a.slant),
            ] {
                // Short of the very end, so that nothing has to be stopped there.
                let (least, most) = self.range(k, n);
                let near = ((most - least) * 0.03).min(0.02);
                d[at + n] = x.clamp(least + near, most - near) - x;
            }
            let side = [1.0f32, -1.0][k];
            let (now, least, most) = twist(a.shoulder, side);
            d[at + TWIST] = (now.clamp(least + 0.03, most - 0.03) - now) * side;
        }
        d
    }

    /// Of a few ways to stand like this, the easiest.
    pub fn standing(t: &Task) -> Self {
        let mut u = easiest(t, 20);
        u.settle(t, 80);
        u
    }

    /// The same way of standing as here, for this task.
    pub fn stood(mut self, t: &Task) -> Self {
        self.strapped = t.board.is_some();
        self.settle(t, 80);
        self
    }
}

/// One way to stand that does for all of these moments: near what is asked on the whole and clear
/// of him in every one; the best found from any of `firsts` on. `sways` is how he stands in each
/// of them when he stands so.
pub fn steady(tasks: &[Task], firsts: &[Upper], sways: &dyn Fn(&Upper, usize) -> Upper) -> Upper {
    let ill = |u: &Upper| {
        let asked = u.cost(&tasks[0]);
        let deep = tasks.iter().enumerate().map(|(k, t)| {
            let at = sways(u, k);
            let mut deep = 0.0f32;
            at.figure(t, &at.shape())
                .touches(0.0, |touch| deep = deep.max(touch.deep));
            (400.0 * deep).powi(2)
        });
        asked + deep.fold(0.0, f32::max)
    };
    let mut best = (firsts[0], f32::MAX);
    for first in firsts {
        let mut u = *first;
        for round in 0..150 {
            u = steadier(tasks, &u, round, sways);
            if round >= 60 {
                let ill = ill(&u);
                if ill < best.1 {
                    best = (u, ill);
                }
            }
        }
    }
    best.0
}

fn steadier(
    tasks: &[Task],
    u: &Upper,
    round: usize,
    sways: &dyn Fn(&Upper, usize) -> Upper,
) -> Upper {
    let space = if round < 60 { ROOM } else { SPACE };
    let share = 1.0 / tasks.len() as f64;
    let mut sum = Sum::new();
    for (k, t) in tasks.iter().enumerate() {
        let mut one = Sum::new();
        u.asks(t, &u.shape(), &mut one);
        for n in 0..FREE {
            sum.b[n] += one.b[n] * share;
            for m in 0..=n {
                sum.a[n][m] += one.a[n][m] * share;
            }
        }
        let at = sways(u, k);
        let s = at.shape();
        at.figure(t, &s).touches(space, |touch| {
            let d = at.parting(t, &s, &touch);
            let w = f64::from(60.0f32 * 60.0);
            for n in 0..FREE {
                let dn = w * f64::from(d[n]);
                sum.b[n] += dn * f64::from(touch.deep + space);
                for m in 0..=n {
                    sum.a[n][m] += dn * f64::from(d[m]);
                }
            }
        });
    }
    for (n, by) in u.outside(&tasks[0]).into_iter().enumerate() {
        if by != 0.0 {
            sum.one(n, by, if n == SLIDE { 600.0 } else { 60.0 });
        }
        sum.one(n, 0.0, if n == SLIDE { 6.0 } else { 1.5 });
    }
    let (low, high) = ([-0.25; FREE], [0.25; FREE]);
    let ease = if round < 90 { 0.7 } else { 0.3 };
    u.moved(&sum.solve(&low, &high).map(|x| x * ease)).held()
}

impl Moment {
    fn asked(&self) -> Task {
        let mut t = self.task;
        for (e, much) in t.errands.iter_mut().zip(self.minds) {
            let asks = [
                &mut e.hand,
                &mut e.blade,
                &mut e.edge,
                &mut e.elbow,
                &mut e.face,
            ];
            for (_, w) in asks.into_iter().flatten() {
                *w *= much;
            }
        }
        t
    }
}

/// How bad it is: what is asked and not done, haste, and what is in anything else.
fn cost(moments: &[Moment], way: &[Upper], beside: Option<&[Upper]>) -> f64 {
    let mut c = 0.0;
    for (m, u) in moments.iter().zip(way) {
        let t = m.asked();
        c += f64::from(u.cost(&t));
        let s = u.shape();
        u.figure(&t, &s).touches(0.0, |touch| {
            c += f64::from(400.0 * (touch.deep - 0.004).max(0.0)).powi(2);
        });
    }
    haste(way, |_, n, jerk, push| {
        c += (JERK * heft(n) * jerk).powi(2) + (PUSH * heft(n) * push).powi(2);
    });
    if let Some(beside) = beside {
        for (a, b) in way.iter().zip(beside) {
            c += a
                .to(b)
                .iter()
                .map(|x| f64::from(BESIDE * x).powi(2))
                .sum::<f64>();
        }
    }
    c
}

/// Jerk and acceleration of every freedom, a moment being the unit of time.
fn haste(way: &[Upper], mut each: impl FnMut(usize, usize, f64, f64)) {
    let steps: Vec<_> = way.windows(2).map(|w| w[0].to(&w[1])).collect();
    for t in 0..way.len() {
        for n in 0..FREE {
            let v = |t: usize| f64::from(steps[t][n]);
            let push = if t >= 1 && t < steps.len() {
                v(t) - v(t - 1)
            } else {
                0.0
            };
            let jerk = if t >= 1 && t + 1 < steps.len() {
                v(t + 1) - 2.0 * v(t) + v(t - 1)
            } else {
                0.0
            };
            each(t, n, jerk, push);
        }
    }
}

/// How much a movement minds being unlike the one for the next side.
const BESIDE: f32 = 3.5;

/// Betters a first idea of a movement until it is as good as it gets. `beside` is the movement for
/// the side next to this one, which it should not be needlessly unlike.
pub fn better(
    moments: &[Moment],
    mut way: Vec<Upper>,
    beside: Option<&[Upper]>,
    rounds: usize,
) -> (Vec<Upper>, f64) {
    let len = moments.len();
    let mut best = (way.clone(), f64::MAX);
    for round in 0..rounds {
        let mut sys = Banded::new(len * FREE);
        let hard = 60.0 + 340.0 * smoothly(round as f32 / (rounds as f32 * 0.6));
        for (t, m) in moments.iter().enumerate() {
            let (u, task) = (&way[t], m.asked());
            let s = u.shape();
            let mut sum = Sum::new();
            u.asks(&task, &s, &mut sum);
            u.figure(&task, &s).touches(ROOM + ASTIR + 0.03, |touch| {
                let d = u.parting(&task, &s, &touch);
                let astir = match touch.what.1 {
                    "horse" | "horse's neck" if touch.of.0 == Of::Arm(0, 2) => ASTIR,
                    "right thigh" | "left thigh" if touch.of.0 == Of::Arm(0, 2) => ASTIR * 0.4,
                    _ => 0.0,
                };
                let need = touch.deep + ROOM + astir;
                // What still has room is only kept from being rushed at.
                let much = if need > 0.0 {
                    hard
                } else {
                    hard * 0.1 * (1.0 + need / 0.03).max(0.0)
                };
                let w = f64::from(much * much);
                for n in 0..FREE {
                    let dn = w * f64::from(d[n]);
                    sum.b[n] += dn * f64::from(need.max(0.0));
                    for k in 0..=n {
                        sum.a[n][k] += dn * f64::from(d[k]);
                    }
                }
            });
            for (n, by) in u.outside(&task).into_iter().enumerate() {
                if by != 0.0 {
                    sum.one(n, by, if n == SLIDE { 600.0 } else { 60.0 });
                }
            }
            if let Some(b) = beside {
                for (n, by) in u.to(&b[t]).into_iter().enumerate() {
                    sum.one(n, by, BESIDE);
                }
            }
            if let Some(pin) = &m.pin {
                for (n, by) in u.to(pin).into_iter().enumerate() {
                    sum.one(n, by, 600.0);
                }
            }
            for n in 0..FREE {
                sum.one(n, 0.0, if n == SLIDE { 6.0 } else { 0.8 });
                sys.b[t * FREE + n] += sum.b[n];
                for (k, x) in sum.a[n][..=n].iter().enumerate() {
                    sys.add(t * FREE + n, t * FREE + k, *x);
                }
            }
        }
        let mut join = |at: usize, n: usize, parts: &[f64], left: f64, w: f64| {
            for (i, x) in parts.iter().enumerate() {
                let a = (at + i) * FREE + n;
                sys.b[a] -= w * w * x * left;
                for (j, y) in parts[..=i].iter().enumerate() {
                    sys.add(a, (at + j) * FREE + n, w * w * x * y);
                }
            }
        };
        haste(&way, |t, n, jerk, push| {
            if t >= 1 && t + 1 < len {
                join(t - 1, n, &[1.0, -2.0, 1.0], push, PUSH * heft(n));
            }
            if t >= 1 && t + 2 < len {
                join(t - 1, n, &[-1.0, 3.0, -3.0, 1.0], jerk, JERK * heft(n));
            }
        });
        let d = sys.solve();
        for (t, u) in way.iter_mut().enumerate() {
            let mut by: [f32; FREE] = std::array::from_fn(|n| d[t * FREE + n] as f32);
            let most = by.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            // Short steps at last, so that it does not go to and fro between two ways.
            let least = if round * 3 > rounds * 2 { 0.08 } else { 0.3 };
            if most > least {
                by = by.map(|x| x * least / most);
            }
            *u = u.moved(&by);
        }
        if round * 3 > rounds * 2 {
            let c = cost(moments, &way, beside);
            if c < best.1 {
                best = (way.clone(), c);
            }
        }
    }
    best
}

fn smoothly(t: f32) -> f32 {
    crate::smooth(t)
}

/// First ideas of a movement: following what is asked moment by moment, from its beginning or from
/// the moment `from` on.
pub fn ideas(moments: &[Moment], first: Upper, from: usize) -> Vec<Vec<Upper>> {
    let follow = |start: Upper, moments: &mut dyn Iterator<Item = &Moment>| {
        let mut u = start;
        moments
            .map(|m| {
                u.settle(&m.task, 4);
                u
            })
            .collect::<Vec<_>>()
    };
    let one = follow(first, &mut moments.iter());
    let there = Upper::standing(&moments[from].task);
    let mut two = follow(there, &mut moments[..from].iter().rev());
    two.reverse();
    two.extend(follow(there, &mut moments[from..].iter()));
    vec![one, two]
}
