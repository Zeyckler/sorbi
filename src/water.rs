//! Water surface physics. The surface is the sum of the standing waves a container allows, one
//! per cosine mode, each a damped oscillator tuned with the dispersion of real water waves: long
//! waves run on gravity (slower in shallow water), short ripples on surface tension, and
//! viscosity calms the short ones first. Splashes kick the modes and throw droplets that fall
//! back in, sideways jolts slosh the water, and the volume never changes (there is no mode for
//! the mean level). It only does work while something moves.

use std::f32::consts::PI;

const MODES: usize = 32;
/// Gravity and surface tension, in container widths: they set how fast each wavelength runs.
const GRAVITY: f32 = 38.0;
const TENSION: f32 = 0.0015;
/// Depth of the water in container widths.
const DEPTH: f32 = 0.5;
/// Damping of every mode, plus viscosity, which grows with the square of the wavenumber.
const DAMP: f32 = 0.75;
const VISCOSITY: f32 = 0.0008;
/// How hard splashes and jolts kick the surface.
const SPLASH: f32 = 26.0;
const SLOSH: f32 = 10.0;
/// Droplets fall with this gravity, in art units per second squared.
const DROP_GRAVITY: f32 = 260.0;
/// Below this total amplitude (art units) the water counts as still; above this one it spills.
const STILL: f32 = 0.06;
const MAX_WAVE: f32 = 10.0;

/// A droplet thrown up by a splash.
#[derive(Clone, Copy, Debug)]
pub struct Droplet {
    /// Across the container: 0 = left wall, 1 = right wall.
    pub u: f32,
    /// Height relative to the rest level, in art units, negative is up.
    pub y: f32,
    pub r: f32,
    vu: f32,
    vy: f32,
}

#[derive(Clone, Debug)]
pub struct Water {
    /// Amplitude of each mode, cos((n + 1)·π·u), in art units (positive is down), and its rate.
    a: [f32; MODES],
    b: [f32; MODES],
    drops: Vec<Droplet>,
    seed: u32,
}

impl Default for Water {
    fn default() -> Self {
        Self { a: [0.0; MODES], b: [0.0; MODES], drops: Vec::new(), seed: 0x2545_F491 }
    }
}

/// Wavenumber of mode `n`, in radians per container width.
fn kappa(n: usize) -> f32 {
    (n + 1) as f32 * PI
}

/// Angular frequency of mode `n`: gravity waves with a touch of surface tension.
fn omega(n: usize) -> f32 {
    let k = kappa(n);
    (GRAVITY * k * (k * DEPTH).tanh() + TENSION * k * k * k).sqrt()
}

fn damping(n: usize) -> f32 {
    DAMP + VISCOSITY * kappa(n) * kappa(n)
}

impl Water {
    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    /// Something falls in at `u` (0 = left wall, 1 = right wall). `strength` pushes the surface
    /// down there; strong splashes throw droplets.
    pub fn splash(&mut self, u: f32, strength: f32) {
        let u = u.clamp(0.0, 1.0);
        let w = 0.035; // width of the impact, in container widths
        let area = 2.0 * w * (2.0 * PI).sqrt();
        for (n, b) in self.b.iter_mut().enumerate() {
            let k = kappa(n);
            *b += strength * SPLASH * area * (-(k * w).powi(2) / 2.0).exp() * (k * u).cos();
        }
        let count = ((strength - 2.0) / 1.2).clamp(0.0, 7.0) as usize;
        for i in 0..count {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let (spread, lift, r) = (self.rand(), self.rand(), self.rand());
            self.drops.push(Droplet {
                u,
                y: -0.5,
                r: 0.8 + 0.9 * r,
                vu: side * (0.08 + 0.3 * spread),
                vy: -(48.0 + 36.0 * lift) * (strength / 9.0).sqrt().min(1.4),
            });
        }
        self.limit();
    }

    /// A sideways jolt, e.g. from the window being dragged. Positive piles the water up on the
    /// right. A tilt only has odd modes, falling off with the square of their number.
    pub fn shove(&mut self, push: f32) {
        for n in (0..MODES).step_by(2) {
            let m = (n + 1) as f32;
            self.b[n] += push * SLOSH * omega(n) * 4.0 / (m * m * PI * PI);
        }
        self.limit();
    }

    /// Keeps the waves within what a container can hold: no mode, and no sum of them, beyond
    /// `MAX_WAVE` art units.
    fn limit(&mut self) {
        for n in 0..MODES {
            let cap = MAX_WAVE / ((n + 1) as f32).sqrt();
            let envelope = (self.a[n].powi(2) + (self.b[n] / omega(n)).powi(2)).sqrt();
            if envelope > cap {
                self.a[n] *= cap / envelope;
                self.b[n] *= cap / envelope;
            }
        }
        let total = self.amplitude();
        if total > MAX_WAVE {
            let k = MAX_WAVE / total;
            self.a.iter_mut().chain(self.b.iter_mut()).for_each(|x| *x *= k);
        }
    }

    /// The most the surface can be away from rest, in art units.
    fn amplitude(&self) -> f32 {
        (0..MODES).map(|n| (self.a[n].powi(2) + (self.b[n] / omega(n)).powi(2)).sqrt()).sum()
    }

    /// How stirred the water is, from 0 (still) to 1: for motion that calms down with it.
    pub fn activity(&self) -> f32 {
        (self.amplitude() / 1.5).min(1.0)
    }

    pub fn moving(&self) -> bool {
        !self.drops.is_empty() || self.a.iter().chain(&self.b).any(|&x| x != 0.0)
    }

    /// Advances the simulation; returns whether the water is still moving. Each mode is solved
    /// exactly, so any frame length is stable.
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.moving() {
            return false;
        }
        let dt = dt.clamp(0.0, 0.05); // after a pause, don't make up for lost time
        for n in 0..MODES {
            let (w, g) = (omega(n), damping(n));
            let wd = (w * w - g * g).max(1e-3).sqrt();
            let (s, c) = (wd * dt).sin_cos();
            let e = (-g * dt).exp();
            let (a, b) = (self.a[n], self.b[n]);
            let q = (b + g * a) / wd;
            self.a[n] = e * (a * c + q * s);
            self.b[n] = e * (b * c - (wd * a + g * q) * s);
        }
        for d in &mut self.drops {
            d.u += d.vu * dt;
            if !(0.0..=1.0).contains(&d.u) {
                d.u = d.u.clamp(0.0, 1.0);
                d.vu = -d.vu; // off the wall
            }
            d.y += d.vy * dt + 0.5 * DROP_GRAVITY * dt * dt;
            d.vy += DROP_GRAVITY * dt;
        }
        let mut landed = Vec::new();
        let mut flying = std::mem::take(&mut self.drops);
        flying.retain(|d| {
            let down = d.vy > 0.0 && d.y >= self.height(d.u);
            if down {
                landed.push((d.u, d.r));
            }
            !down
        });
        self.drops = flying;
        for (u, r) in landed {
            self.splash(u, 1.4 * r); // too weak to throw more droplets
        }
        if self.drops.is_empty() && self.amplitude() < STILL {
            *self = Self { seed: self.seed, ..Self::default() };
            return false;
        }
        true
    }

    /// Surface height at `u` (0..1 across the container), in art units, positive is down.
    pub fn height(&self, u: f32) -> f32 {
        // cos((n + 1)θ) by the Chebyshev recurrence: one cosine per call.
        let c1 = (PI * u.clamp(0.0, 1.0)).cos();
        let (mut prev, mut cur, mut h) = (1.0f32, c1, 0.0);
        for a in &self.a {
            h += a * cur;
            (prev, cur) = (cur, 2.0 * c1 * cur - prev);
        }
        h
    }

    pub fn droplets(&self) -> &[Droplet] {
        &self.drops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut Water, secs: f32) {
        for _ in 0..(secs * 60.0) as usize {
            w.step(1.0 / 60.0);
        }
    }

    #[test]
    fn a_splash_makes_waves_that_settle() {
        let mut w = Water::default();
        assert!(!w.step(0.016), "still water does no work");
        w.splash(0.5, 9.0);
        assert!(!w.droplets().is_empty(), "a drink throws droplets");
        run(&mut w, 0.05);
        assert!(w.height(0.5) > 1.0, "the drop pushes the middle down: {}", w.height(0.5));
        assert!(w.height(0.5) < 8.0);
        assert!(w.activity() > 0.5, "well stirred: {}", w.activity());
        let mut frames = 0;
        while w.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 60 * 12, "waves must die out");
        }
        assert_eq!(w.height(0.5), 0.0);
        assert_eq!(w.activity(), 0.0);
        assert!(w.droplets().is_empty(), "droplets fall back in");
    }

    #[test]
    fn the_volume_never_changes() {
        let mut w = Water::default();
        w.splash(0.3, 12.0);
        w.shove(1.0);
        for _ in 0..90 {
            w.step(1.0 / 60.0);
            let mean: f32 = (0..=400).map(|i| w.height(i as f32 / 400.0)).sum::<f32>() / 401.0;
            assert!(mean.abs() < 0.02, "mean level moved: {mean}");
        }
    }

    #[test]
    fn a_shove_piles_the_water_up_on_the_right() {
        let mut w = Water::default();
        w.shove(1.0);
        run(&mut w, 0.12);
        assert!(w.height(1.0) < -1.0 && w.height(0.0) > 1.0, "{} {}", w.height(0.0), w.height(1.0));
    }

    #[test]
    fn long_frames_stay_stable() {
        let mut w = Water::default();
        w.splash(0.2, 20.0);
        w.shove(3.0);
        for _ in 0..200 {
            w.step(0.25);
            assert!(w.a.iter().chain(&w.b).all(|x| x.is_finite()));
            assert!((0..=20).all(|i| w.height(i as f32 / 20.0).abs() < 12.0));
        }
    }
}
