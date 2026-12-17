//! The goldfish in the fishbowl: where it swims and how its body moves. A small steering model:
//! it cruises between spots with bursts of tail beats and glides, turns around (seen edge-on
//! halfway through the turn), rests now and then, comes up to gulp air when you fall behind and
//! darts for the drop each time you drink. Pure logic; buddy.rs draws it.

use crate::hydration::Mood;
use eframe::egui::{Vec2, vec2};
use std::f32::consts::{PI, TAU};

/// The water the fish can use, in the bowl's art units (x right, y down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tank {
    pub center: Vec2,
    pub radius: f32,
    /// The sand, and the water surface.
    pub floor: f32,
    pub surface: f32,
}

/// How far the drawn fish reaches from its centre: snout, tail tip, dorsal fin and belly fins.
/// It keeps all of itself clear of the glass, the sand and the air.
const AHEAD: f32 = 12.5;
const BEHIND: f32 = 22.0;
const ABOVE: f32 = 11.5;
const BELOW: f32 = 9.5;
/// How fast bubbles rise, in art units per second.
pub const BUBBLE_SPEED: f32 = 11.0;
/// Seconds to turn around, and for one gulp.
const TURN: f64 = 0.6;
const GULP: f64 = 0.7;

impl Tank {
    /// Top and bottom of the band where the fish fits (the bottom wins in shallow water).
    fn band(&self) -> (f32, f32) {
        let bottom = self.floor - BELOW - 0.5;
        ((self.surface + ABOVE + 0.5).min(bottom), bottom)
    }

    /// Half the width of water all along the fish's height, at height `y`.
    fn half_width(&self, y: f32) -> f32 {
        let dy = (y - self.center.y).abs() + ABOVE.max(BELOW);
        ((self.radius - 2.5).powi(2) - dy * dy).max(0.0).sqrt()
    }

    /// The nearest spot where the whole fish fits, facing `facing` (-1..1, as `Fish::facing`):
    /// its long tail needs more room behind it than its snout in front.
    pub fn clamp(&self, p: Vec2, facing: f32) -> Vec2 {
        let (top, bottom) = self.band();
        let y = p.y.clamp(top, bottom);
        let w = self.half_width(y);
        let (mid, half) = ((AHEAD + BEHIND) / 2.0, (BEHIND - AHEAD) / 2.0);
        let (left, right) = (mid + half * facing, mid - half * facing);
        let (lo, hi) = (self.center.x - w + left, self.center.x + w - right);
        vec2(if lo <= hi { p.x.clamp(lo, hi) } else { (lo + hi) / 2.0 }, y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Cruise,
    Rest,
    Feed,
    Gasp,
}

#[derive(Clone, Debug)]
pub struct Fish {
    pub pos: Vec2,
    vel: Vec2,
    /// Which way it heads: 1 right, -1 left. During a turn it already holds the new way.
    heading: f32,
    turn_end: f64,
    /// Tail beat phase and strength (0..1), and the pectoral fins' phase.
    pub tail: f32,
    pub beat: f32,
    pub fin: f32,
    target: Vec2,
    mode: Mode,
    /// End of the current rest, spots left in this outing, end of the current burst of beats.
    until: f64,
    spots: u32,
    burst: f64,
    gulp: f64,
    next_gulp: f64,
    next_bubble: f64,
    noticed: f64,
    /// When and where each bubble left the mouth.
    bubbles: [(f64, Vec2); 4],
    now: f64,
    surface: f32,
    seed: u32,
}

impl Default for Fish {
    fn default() -> Self {
        Self {
            pos: vec2(-4.0, -36.0),
            vel: Vec2::ZERO,
            heading: 1.0,
            turn_end: f64::MIN,
            tail: 0.9,
            beat: 0.4,
            fin: 0.0,
            target: vec2(-4.0, -36.0),
            mode: Mode::Rest,
            until: 1.5,
            spots: 0,
            burst: f64::MIN,
            gulp: f64::MIN,
            next_gulp: 0.0,
            next_bubble: 4.0,
            noticed: f64::MIN,
            bubbles: [(f64::MIN, Vec2::ZERO); 4],
            now: 0.0,
            surface: -60.0,
            seed: 0x6D2B_79F5,
        }
    }
}

impl Fish {
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    /// -1..1: which way it faces. Through a turn it passes 0, when it is seen edge-on.
    pub fn facing(&self) -> f32 {
        if self.now < self.turn_end {
            let k = (1.0 - (self.turn_end - self.now) / TURN) as f32;
            -self.heading * (PI * k).cos()
        } else {
            self.heading
        }
    }

    /// Nose up (negative) or down, in radians, following where it swims.
    pub fn pitch(&self) -> f32 {
        (self.vel.y / (self.vel.x.abs() + 6.0)).atan().clamp(-0.45, 0.45) * 0.8
    }

    /// How open the mouth is, 0..1.
    pub fn mouth(&self) -> f32 {
        let k = (self.now - self.gulp) / GULP;
        if (0.0..1.0).contains(&k) { (PI * k as f32).sin() } else { 0.0 }
    }

    /// Bubbles on their way up: where each one left the mouth, and its age in seconds.
    pub fn bubbles(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.bubbles.iter().map(|&(t, at)| (at, (self.now - t) as f32)).filter(|&(_, age)| (0.0..8.0).contains(&age))
    }

    /// Whether it needs frames: anything moving, opening or rising.
    pub fn moving(&self) -> bool {
        let t = self.now;
        let rising = self.bubbles.iter().any(|&(at, p)| t >= at - 0.5 && p.y - BUBBLE_SPEED * (t - at) as f32 > self.surface);
        let far = (self.target - self.pos).length() >= 2.0;
        matches!(self.mode, Mode::Cruise | Mode::Feed)
            || far
            || self.vel.length() > 1.0
            || self.beat > 0.1
            || t < self.turn_end
            || t < self.gulp + GULP
            || rising
    }

    /// When a still fish will move again (it may rest for good: then far away).
    pub fn wake_at(&self) -> f64 {
        match self.mode {
            Mode::Rest => self.until,
            Mode::Gasp => self.next_gulp,
            _ => self.now,
        }
    }

    /// Darts to the surface above `x`, where a drink lands.
    pub fn feed(&mut self, x: f32, tank: &Tank) {
        self.mode = Mode::Feed;
        self.target = tank.clamp(vec2(x, tank.surface), (x - self.pos.x).signum());
    }

    /// Comes to have a look at the pointer, now and then.
    pub fn notice(&mut self, t: f64, at: Vec2, tank: &Tank) {
        if t - self.noticed > 5.0 && matches!(self.mode, Mode::Cruise | Mode::Rest) && self.until < f64::MAX {
            self.noticed = t;
            self.mode = Mode::Cruise;
            self.spots = 1;
            let way = (at.x - self.pos.x).signum();
            self.target = tank.clamp(at - vec2(10.0 * way, 0.0), way);
        }
    }

    fn gulp_now(&mut self, t: f64) {
        self.gulp = t;
        self.bubble(t + 0.35);
    }

    fn bubble(&mut self, t: f64) {
        let mouth = self.pos + vec2(11.5 * self.heading, 0.5);
        let oldest = (0..self.bubbles.len()).min_by(|&a, &b| self.bubbles[a].0.total_cmp(&self.bubbles[b].0)).unwrap_or(0);
        self.bubbles[oldest] = (t, mouth);
    }

    /// A spot to swim to, not too close to where it is now.
    fn wander(&mut self, tank: &Tank, mood: Mood) -> Vec2 {
        let (top, bottom) = tank.band();
        let mut best = self.pos;
        for _ in 0..4 {
            let (r1, r2) = (self.rand(), self.rand());
            let y = if mood == Mood::Thirsty && r1 < 0.4 { top } else { top + (bottom - top) * r1 };
            let x = tank.center.x + tank.half_width(y) * (2.0 * r2 - 1.0);
            best = tank.clamp(vec2(x, y), (x - self.pos.x).signum());
            if (best - self.pos).length() > 16.0 {
                break;
            }
        }
        best
    }

    /// What to do next, from the mood and where it got to.
    fn choose(&mut self, t: f64, tank: &Tank, mood: Mood) {
        let arrived = (self.target - self.pos).length() < 2.0;
        if mood == Mood::Asleep && self.mode != Mode::Feed {
            if self.until < f64::MAX {
                self.mode = Mode::Rest;
                self.until = f64::MAX;
                self.target = vec2(self.pos.x, tank.floor);
            }
            self.target = tank.clamp(self.target, self.facing());
            return;
        }
        if self.until == f64::MAX {
            self.until = t + 1.0; // woke up
        }
        if mood == Mood::Parched && self.mode != Mode::Feed {
            if self.mode != Mode::Gasp {
                self.mode = Mode::Gasp;
                self.next_gulp = t + 1.5;
            }
            self.target = tank.clamp(vec2(self.target.x, tank.surface), self.facing());
            if arrived && t >= self.next_gulp {
                self.gulp_now(t);
                self.next_gulp = t + 2.4 + 1.5 * self.rand() as f64;
            }
            return;
        }
        match self.mode {
            Mode::Gasp => {
                self.mode = Mode::Cruise;
                self.spots = 2;
                self.target = self.wander(tank, mood);
            }
            Mode::Rest if t >= self.until => {
                self.mode = Mode::Cruise;
                self.spots = 1 + (self.rand() * 3.0) as u32;
                self.target = self.wander(tank, mood);
            }
            Mode::Feed if arrived => {
                self.gulp_now(t);
                self.mode = Mode::Cruise;
                self.spots = 1 + (self.rand() * 2.0) as u32;
                self.target = self.wander(tank, mood);
            }
            Mode::Cruise if arrived => {
                if mood == Mood::Thirsty && self.pos.y <= tank.band().0 + 1.0 {
                    self.gulp_now(t);
                }
                self.spots = self.spots.saturating_sub(1);
                if self.spots == 0 {
                    self.mode = Mode::Rest;
                    let r = self.rand() as f64;
                    self.until = t + if mood == Mood::Done { 3.0 + 4.0 * r } else { 4.0 + 7.0 * r };
                    self.target = self.pos;
                } else {
                    self.target = self.wander(tank, mood);
                }
            }
            _ => {}
        }
        if self.mode == Mode::Cruise && t >= self.next_bubble {
            self.bubble(t);
            self.next_bubble = t + 2.5 + 3.0 * self.rand() as f64;
        }
        if self.mode == Mode::Feed {
            self.target.y = tank.surface; // the water may still be rising
        }
        self.target = tank.clamp(self.target, (self.target.x - self.pos.x).signum());
    }

    /// Advances to time `t` (seconds); returns whether it still needs frames.
    pub fn step(&mut self, t: f64, tank: &Tank, mood: Mood) -> bool {
        let dt = (t - self.now).clamp(0.0, 0.05) as f32;
        self.now = t;
        self.surface = tank.surface;
        self.choose(t, tank, mood);
        let to = self.target - self.pos;
        let dist = to.length();
        let cruise = match (self.mode, mood) {
            (Mode::Feed, _) => 32.0,
            (Mode::Rest, _) => 5.0,
            (Mode::Gasp, _) => 9.0,
            (_, Mood::Done) => 19.0,
            (_, Mood::Thirsty) => 9.0,
            _ => 14.0,
        };
        // it swims forwards: a target behind means turning around first
        if t >= self.turn_end && to.x * self.heading < -4.0 {
            self.heading = -self.heading;
            self.turn_end = t + TURN;
        }
        let turning = t < self.turn_end;
        let want = if dist < 1.5 { Vec2::ZERO } else { to / dist * cruise * (dist / 14.0).min(1.0) };
        // burst and coast: a few strong beats when too slow, then a glide
        if t >= self.burst && self.vel.length() < want.length() * 0.7 {
            self.burst = t + 0.5;
        }
        let thrust = t < self.burst;
        let mut acc = (want - self.vel) * if thrust { 3.4 } else { 0.8 };
        if turning {
            acc *= 0.3;
        }
        self.vel += acc * dt;
        self.vel *= (-0.7 * dt).exp(); // water drag
        self.pos += self.vel * dt;
        let inside = tank.clamp(self.pos, self.facing());
        if inside.x != self.pos.x {
            self.vel.x = 0.0;
        }
        if inside.y != self.pos.y {
            self.vel.y = 0.0;
        }
        self.pos = inside;
        let speed = self.vel.length();
        let goal = if thrust {
            1.0
        } else if turning {
            0.7
        } else {
            (speed / 40.0).min(0.2)
        };
        self.beat += (goal - self.beat) * (1.0 - (-5.0 * dt).exp());
        self.tail = (self.tail + TAU * (1.1 + 3.2 * self.beat) * dt) % TAU;
        let hover = 1.0 - (speed / 14.0).min(1.0);
        self.fin = (self.fin + TAU * (0.9 + 1.8 * hover) * dt) % TAU;
        // hovering still: settle for good instead of drifting invisibly (and costing frames)
        if matches!(self.mode, Mode::Rest | Mode::Gasp) && dist < 2.0 && speed < 1.0 && self.beat < 0.1 && !turning && !thrust {
            self.vel = Vec2::ZERO;
            self.beat = 0.0;
        }
        self.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank(surface: f32) -> Tank {
        Tank { center: vec2(0.0, -44.0), radius: 42.0, floor: -12.0, surface }
    }

    #[test]
    fn it_stays_in_the_water() {
        let mut f = Fish::default();
        let moods = [Mood::Happy, Mood::Thirsty, Mood::Parched, Mood::Done, Mood::Fine, Mood::Asleep];
        for i in 0..60 * 240 {
            let t = i as f64 / 60.0;
            let k = (t / 40.0).fract() as f32; // the water rises and falls
            let tk = tank(-30.0 - 44.0 * (1.0 - (2.0 * k - 1.0).abs()));
            let mood = moods[(t / 23.0) as usize % moods.len()];
            if i % 700 == 0 {
                f.feed(0.0, &tk);
            }
            f.step(t, &tk, mood);
            let fits = tk.clamp(f.pos, f.facing());
            assert!((fits - f.pos).length() < 0.01, "sticks out of the water at {t}: {:?}", f.pos);
            assert!(f.pos.x.is_finite() && f.tail.is_finite());
        }
    }

    #[test]
    fn it_rests_and_lets_the_app_sleep() {
        let mut f = Fish::default();
        let tk = tank(-60.0);
        let rested = (0..60 * 60).any(|i| {
            let t = i as f64 / 60.0;
            !f.step(t, &tk, Mood::Happy) && f.wake_at() > t
        });
        assert!(rested, "a happy fish takes breaks");
    }

    #[test]
    fn it_turns_around_for_food_behind_it() {
        let mut f = Fish { pos: vec2(14.0, -40.0), target: vec2(14.0, -40.0), mode: Mode::Cruise, spots: 9, ..Fish::default() };
        let tk = tank(-60.0);
        f.feed(-14.0, &tk);
        let (mut turned, mut ate) = (false, false);
        for i in 0..60 * 4 {
            f.step(i as f64 / 60.0, &tk, Mood::Happy);
            turned |= f.facing() < -0.9;
            ate |= (f.pos.x + 14.0).abs() < 4.0 && f.pos.y <= tk.band().0 + 2.0;
        }
        assert!(turned, "it faces the food");
        assert!(ate, "and gets to it, up at the surface");
    }

    #[test]
    fn it_gasps_at_the_surface_when_parched() {
        let mut f = Fish { vel: Vec2::ZERO, beat: 0.0, ..Fish::default() };
        let tk = tank(-50.0);
        let mut gulped = false;
        let mut settled = false;
        for i in 0..60 * 12 {
            let t = i as f64 / 60.0;
            let moving = f.step(t, &tk, Mood::Parched);
            gulped |= f.mouth() > 0.5;
            settled |= gulped && !moving && f.wake_at() > t;
        }
        assert!(f.pos.y <= tk.band().0 + 2.0, "up at the surface: {:?}", f.pos);
        assert!(gulped);
        assert!(settled, "rests between gulps without busy-spinning");
    }
}
