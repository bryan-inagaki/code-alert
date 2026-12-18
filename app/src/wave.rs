//! The wave: the small creature that shows a session's state. It is drawn as the shape of the sound that
//! plays at the same moment. Working is a rolling wave, needs-you is dots that hop up twice, done is two
//! dots that step down and settle, and an error is a jagged line. Each change of state is a short move timed
//! to the notes of its sound, counted from the moment the state began.
//!
//! Everything here is in glyph units: the wave is about 20 units wide, and `scale` turns units into points.

use crate::model::Phase;
use crate::palette::{CORAL, DONE, FAINT, NEED, WORK};

/// A colour as red, green and blue.
pub type Rgb = [u8; 3];

/// One piece of the creature: a bar, a dot, or a stroke of the jagged line, all drawn as a capsule.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Turned by this many degrees.
    pub r: f32,
    pub c: Rgb,
    /// Opacity, 0 to 1.
    pub o: f32,
    /// Glow, 0 to 1.
    pub g: f32,
}

/// What the creature is showing.
#[derive(Clone, Debug)]
pub struct Look {
    pub phase: Phase,
    /// Seconds since the state began.
    pub since: f32,
    /// A finished turn that took long: it gets the bigger finish.
    pub long: bool,
    /// A finished turn nobody has looked at yet is drawn at full strength.
    pub unread: bool,
    /// Subagents beside the wave: how far each has split off (0 to 1) and how far it has come back (0 to 1).
    pub kids: Vec<(f32, f32)>,
    /// The pointer is on it: the wave stands up a little.
    pub perk: bool,
}

impl Look {
    /// A state shown in its settled pose.
    pub fn steady(phase: Phase) -> Self {
        Self { phase, since: SETTLED, long: false, unread: true, kids: vec![], perk: false }
    }
}

/// Long enough after any change for every move to have finished.
pub const SETTLED: f32 = 30.0;

/// A state as a small number, for front ends in other languages.
pub fn phase_code(phase: Phase) -> u8 {
    match phase {
        Phase::Ready => 0,
        Phase::Thinking => 1,
        Phase::Tool => 2,
        Phase::Subagents => 3,
        Phase::NeedsApproval => 4,
        Phase::Question => 5,
        Phase::PlanReview => 6,
        Phase::Attention => 7,
        Phase::Compacting => 8,
        Phase::Done => 9,
        Phase::Failed => 10,
    }
}

/// The state a number from `phase_code` stands for; anything else is `Ready`.
pub fn phase_from_code(code: u8) -> Phase {
    match code {
        1 => Phase::Thinking,
        2 => Phase::Tool,
        3 => Phase::Subagents,
        4 => Phase::NeedsApproval,
        5 => Phase::Question,
        6 => Phase::PlanReview,
        7 => Phase::Attention,
        8 => Phase::Compacting,
        9 => Phase::Done,
        10 => Phase::Failed,
        _ => Phase::Ready,
    }
}

/// A subagent beside the wave, from the seconds since it split off and since it came back
/// (negative while it still runs): how far it is out and how far home, each from 0 to 1.
pub fn kid(out_secs: f32, back_secs: f32) -> (f32, f32) {
    let out = (out_secs.max(0.0) / 0.45).min(1.0);
    let home = if back_secs >= 0.0 { (back_secs / 0.4).min(1.0) } else { 0.0 };
    (if out.is_finite() { out } else { 1.0 }, if home.is_finite() { home } else { 0.0 })
}

const SHAPE: [f32; 5] = [0.45, 0.75, 1.0, 0.75, 0.45];
const ZIG: [(f32, f32); 6] = [(-8.0, 2.0), (-4.5, -4.0), (-1.0, 4.0), (2.5, -4.0), (6.0, 4.0), (8.5, 0.0)];

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// How far `t` is through a move that starts at `start` and lasts `dur`, from 0 to 1.
fn prog(t: f32, start: f32, dur: f32) -> f32 {
    ((t - start) / dur).clamp(0.0, 1.0)
}

/// Overshoots a little and comes back: a hop that lands.
fn back(k: f32) -> f32 {
    let (c1, c3) = (1.70158, 2.70158);
    1.0 + c3 * (k - 1.0).powi(3) + c1 * (k - 1.0).powi(2)
}

fn out_cubic(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(3)
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| lerp(x as f32, y as f32, k).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

fn bar(x: f32, h: f32, c: Rgb) -> Part {
    Part { x, y: 0.0, w: 2.4, h, r: 0.0, c, o: 1.0, g: 0.0 }
}

fn dot(x: f32, y: f32, d: f32, c: Rgb) -> Part {
    Part { x, y, w: d, h: d, r: 0.0, c, o: 1.0, g: 0.0 }
}

fn blend(a: Part, b: Part, k: f32) -> Part {
    Part {
        x: lerp(a.x, b.x, k),
        y: lerp(a.y, b.y, k),
        w: lerp(a.w, b.w, k).max(0.0),
        h: lerp(a.h, b.h, k).max(0.0),
        r: lerp(a.r, b.r, k),
        c: if k < 0.5 { a.c } else { b.c },
        o: lerp(a.o, b.o, k).clamp(0.0, 1.0),
        g: lerp(a.g, b.g, k.clamp(0.0, 1.0)),
    }
}

/// The rolling wave. `bump` adds height to one bar, for the ripple when a command starts.
fn wave(t: f32, speed: f32, amp: f32, c: Rgb, spacing: f32, bump: impl Fn(usize) -> f32) -> Vec<Part> {
    SHAPE
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let roll = 0.5 + 0.5 * (t * speed - i as f32 * 0.8).sin();
            bar((i as f32 - 2.0) * spacing, 3.0 + 10.0 * s * (0.35 + 0.65 * roll) * amp + bump(i), c)
        })
        .collect()
}

fn done_dots() -> [Part; 5] {
    let a = dot(-3.5, -3.0, 4.4, DONE);
    let b = dot(3.5, 3.0, 5.2, DONE);
    [a, a, b, b, b]
}

/// Drops whatever is there into the two done dots, on the two notes of the Done sound.
fn settle(from: Vec<Part>, lt: f32, start: f32) -> Vec<Part> {
    let to = done_dots();
    from.into_iter().enumerate().map(|(i, p)| blend(p, to[i], back(prog(lt, start + if i < 2 { 0.0 } else { 0.1 }, 0.22)))).collect()
}

/// The creature's pieces at time `t` (seconds, any clock), for a state that began `look.since` seconds ago.
pub fn parts(look: &Look, t: f64) -> Vec<Part> {
    // Large times lose precision in f32; the wave only needs a repeating clock.
    let t = (t % 3600.0) as f32;
    let lt = look.since.max(0.0);
    let mut parts = match look.phase {
        Phase::Ready => {
            let breath = 0.5 + 0.5 * (t * 1.1).sin();
            SHAPE.iter().enumerate().map(|(i, s)| bar((i as f32 - 2.0) * 4.0, 2.4 + 2.2 * s * breath, FAINT)).collect()
        }
        Phase::Thinking | Phase::Subagents => wave(t, 2.6, 1.0, WORK, 4.0, |_| 0.0),
        Phase::Tool => {
            let ph = ((lt % 1.4) / 0.55) * 6.0 - 1.0;
            wave(t, 4.6, 0.85, WORK, 4.0, |i| 4.0 * (-(ph - i as f32).powi(2)).exp())
        }
        Phase::Compacting => {
            let env = if lt < 1.5 {
                (lt / 1.5).powf(1.1)
            } else if lt < 3.6 {
                1.0 - ((lt - 1.5) / 2.1).powf(0.8)
            } else {
                0.0
            };
            let mut p = wave(t, 2.2, 0.5 + 0.9 * env, WORK, 4.0 + 1.8 * env, |_| 0.0);
            p.iter_mut().for_each(|p| p.g = env * 0.8);
            p
        }
        Phase::NeedsApproval | Phase::Question | Phase::PlanReview | Phase::Attention => needs(lt, t),
        Phase::Done if look.long => long_finish(lt, t),
        Phase::Done => settle(wave(t, 3.2, 1.0, WORK, 4.0, |_| 0.0), lt, 0.0),
        Phase::Failed => broke(lt, t),
    };
    if look.phase == Phase::Done && !look.unread {
        parts.iter_mut().for_each(|p| p.o *= 0.55);
    }
    if look.perk {
        for p in parts.iter_mut().filter(|p| p.r == 0.0 && p.h > p.w * 1.3) {
            p.h *= 1.25;
            p.y -= 0.6;
        }
    }
    if !look.kids.is_empty() {
        // The wave moves over to make room, and each subagent's small wave splits off to its left.
        let room = look.kids.iter().map(|(out, home)| out * (1.0 - home)).fold(0.0f32, f32::max);
        parts.iter_mut().for_each(|p| p.x += 7.0 * room);
        for (n, (out, home)) in look.kids.iter().take(2).enumerate() {
            let (out, home) = (out_cubic(out.clamp(0.0, 1.0)), home.clamp(0.0, 1.0));
            let at = 7.0 * room - (14.5 + 9.0 * n as f32) * out * (1.0 - home);
            let c = mix(WORK, DONE, home * 2.0);
            for j in 0..3 {
                let roll = 0.5 + 0.5 * (t * 5.0 - j as f32 * 0.9 - n as f32 * 1.7).sin();
                let h = (1.6 + 6.0 * [0.6, 1.0, 0.6][j] * (0.4 + 0.6 * roll)) * out * (1.0 - home * 0.6);
                parts.push(Part { x: at + (j as f32 - 1.0) * 3.0, y: 0.0, w: 1.8, h, r: 0.0, c, o: out * (1.0 - home), g: 0.0 });
            }
        }
    }
    parts
}

/// Needs you: dots that hop up twice with the two knocks, then hop now and then while it waits.
fn needs(lt: f32, t: f32) -> Vec<Part> {
    let (low, high) = (3.5, -3.5);
    let odd = if lt < 0.11 {
        low
    } else if lt < 0.42 {
        lerp(low, high, back(prog(lt, 0.11, 0.16)))
    } else if lt < 0.53 {
        lerp(high, low, prog(lt, 0.42, 0.06))
    } else {
        lerp(low, high, back(prog(lt, 0.53, 0.16)))
    };
    let hop = if lt > 1.4 { (std::f32::consts::PI * prog((lt - 1.4) % 3.2, 0.0, 0.36)).sin() * 2.4 } else { 0.0 };
    let pulse = 0.6 + 0.4 * (0.5 + 0.5 * (t * 3.0).sin());
    let to: Vec<Part> = [-8.0, -3.0, 3.0, 8.0, 0.0]
        .iter()
        .enumerate()
        .map(|(i, &x)| match i {
            4 => Part { x: 0.0, y: 0.0, w: 0.0, h: 0.0, r: 0.0, c: NEED, o: 0.0, g: 0.0 },
            _ if i % 2 == 1 => dot(x, odd - hop, 4.4, NEED),
            _ => Part { o: pulse, ..dot(x, low - hop * 0.3, 4.4, NEED) },
        })
        .collect();
    let from = wave(t, 3.2, 1.0, WORK, 4.0, |_| 0.0);
    let k = back(prog(lt, 0.0, 0.16));
    from.into_iter().zip(to).map(|(a, b)| blend(a, b, k)).collect()
}

/// Long task done: the bars climb in three steps with the chords 4, 5 and 1, glow, then settle into done.
fn long_finish(lt: f32, t: f32) -> Vec<Part> {
    let levels: [[f32; 5]; 4] = [[4.0; 5], [5.0, 7.0, 9.0, 7.0, 5.0], [7.0, 10.0, 13.0, 10.0, 7.0], [10.0, 14.0, 18.0, 14.0, 10.0]];
    let starts = [0.0, 0.24, 0.52];
    let l = if lt < 0.24 {
        1
    } else if lt < 0.52 {
        2
    } else {
        3
    };
    let k = back(prog(lt, starts[l - 1], 0.14));
    let c = mix(WORK, DONE, prog(lt, 0.52, 0.3));
    let glow = if lt > 0.52 { (1.0 - (lt - 0.9) / 0.9).clamp(0.0, 1.0) } else { 0.0 };
    let climb = (0..5)
        .map(|i| {
            let mut b = bar((i as f32 - 2.0) * 4.0, lerp(levels[l - 1][i], levels[l][i], k), c);
            b.y = -lerp((l - 1) as f32, l as f32, k) * 0.8;
            if lt > 0.52 {
                b.h += (t * 9.0 - i as f32).sin() * 0.7;
            }
            b.g = glow;
            b
        })
        .collect();
    settle(climb, lt, 1.7)
}

/// Error: the bars jolt on the crack, shake, and fall into a jagged line on the second chord.
fn broke(lt: f32, t: f32) -> Vec<Part> {
    let zig: Vec<Part> = ZIG
        .windows(2)
        .map(|w| {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
            Part { x: (ax + bx) / 2.0, y: (ay + by) / 2.0, w: len + 1.8, h: 1.8, r: (by - ay).atan2(bx - ax).to_degrees(), c: CORAL, o: 1.0, g: 0.0 }
        })
        .collect();
    let k = out_cubic(prog(lt, 0.21, 0.14));
    let shake = 2.2 * (-lt * 6.0).exp() * (lt * 70.0).sin();
    wave(t, 4.0, 1.0, WORK, 4.0, |_| 0.0)
        .into_iter()
        .zip(zig)
        .map(|(p, z)| {
            let jolt = Part { h: lerp(p.h, 15.0, back(prog(lt, 0.0, 0.06))), c: mix(WORK, CORAL, prog(lt, 0.0, 0.1)), ..p };
            let mut b = blend(jolt, z, k);
            b.x += shake;
            b
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Phase; 11] = [
        Phase::Ready,
        Phase::Thinking,
        Phase::Tool,
        Phase::Subagents,
        Phase::Compacting,
        Phase::NeedsApproval,
        Phase::Question,
        Phase::PlanReview,
        Phase::Attention,
        Phase::Done,
        Phase::Failed,
    ];

    #[test]
    fn every_state_stays_whole_and_in_its_place_at_every_moment() {
        for phase in ALL {
            for long in [false, true] {
                for kids in [vec![], vec![(1.0, 0.0), (0.5, 0.3)]] {
                    let mut tenth = 0;
                    while tenth < 120 {
                        let look = Look { phase, since: tenth as f32 / 10.0, long, unread: true, kids: kids.clone(), perk: tenth % 2 == 0 };
                        for p in parts(&look, 1.0e6 + tenth as f64) {
                            for v in [p.x, p.y, p.w, p.h, p.r, p.o, p.g] {
                                assert!(v.is_finite(), "{phase:?} at {tenth}: {p:?}");
                            }
                            // Within the pill's wing, which is about 38 points wide.
                            let reach = if p.r == 0.0 { p.w / 2.0 } else { p.w.max(p.h) / 2.0 };
                            assert!(p.x.abs() + reach <= 22.0, "{phase:?} at {tenth}: {p:?}");
                            assert!((0.0..=1.0).contains(&p.o), "{phase:?}: {p:?}");
                        }
                        tenth += 1;
                    }
                }
            }
        }
    }

    #[test]
    fn states_keep_their_numbers() {
        for phase in ALL {
            assert_eq!(phase_from_code(phase_code(phase)), phase);
        }
        assert_eq!(phase_from_code(200), Phase::Ready);
        assert_eq!(kid(0.225, -1.0), (0.5, 0.0));
        assert_eq!(kid(30.0, 0.2), (1.0, 0.5));
    }

    #[test]
    fn each_state_lands_in_its_own_pose() {
        let at = |phase, long| parts(&Look { long, ..Look::steady(phase) }, 0.0);
        // Done: two dots, the second lower and larger.
        let done = at(Phase::Done, false);
        assert!(done.iter().all(|p| p.w == p.h));
        assert!(done[0].y < done[4].y && done[0].w < done[4].w);
        // A long task lands in the same place.
        let long = at(Phase::Done, true);
        assert!(done.iter().zip(&long).all(|(a, b)| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01));
        // Needs you: four dots, every other one up.
        let needs = at(Phase::NeedsApproval, false);
        assert!(needs[1].y < needs[0].y && needs[3].y < needs[2].y && needs[4].o == 0.0);
        // An error is a line of strokes at an angle.
        assert!(at(Phase::Failed, false).iter().all(|p| p.r != 0.0 && p.h < 2.0));
        // Working is upright bars.
        assert!(at(Phase::Tool, false).iter().all(|p| p.h > p.w));
    }
}
