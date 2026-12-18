//! The buddy: procedural vector art for every style and mood.
//! Art is drawn in a 100×100 box: x from -50 to 50, y from -100 (top) to 0 (the floor).
//! Filled polygons must be convex (that is what egui fills; the pen turns them clockwise);
//! water, sand and other wavy things are strip meshes instead.

use crate::fish::{BUBBLE_SPEED, Fish, Tank};
use crate::hydration::Mood;
use crate::pack::{Pack, Picture};
use crate::water::Water;
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use eframe::epaint::{Mesh, TessellationOptions, Tessellator, Vertex};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Drop,
    Cat,
    Dog,
    Plant,
    Fish,
    Whale,
}

impl Style {
    pub const ALL: [Style; 6] = [Style::Drop, Style::Cat, Style::Dog, Style::Plant, Style::Fish, Style::Whale];

    pub fn name(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Style::Drop => tr("Sorbi"),
            Style::Cat => tr("Michi"),
            Style::Dog => tr("Guagua"),
            Style::Plant => tr("Planti"),
            Style::Fish => tr("Burbuja"),
            Style::Whale => tr("Varadita"),
        }
    }
}

/// Everything that moves. Event fields are a 0..1 progress, 0 while idle.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub mood: Mood,
    /// Progress towards the goal, shown as water.
    pub fill: f32,
    /// Seconds, for the wiggles of an event (a wagging tail).
    pub time: f32,
    /// Seconds of slow, endless motion (the sea's roll, swaying weeds, rising bubbles, twinkling
    /// stars). Its clock runs while something gives it a reason to move and slows down as that
    /// calms, so an idle buddy stays still instead of twitching at each blink.
    pub drift: f32,
    pub blink: f32,
    pub hop: f32,
    pub wiggle: f32,
    /// Drinking: a drop falls in during the first 30 %, then splashes.
    pub sip: f32,
    pub breath: f32,
    pub cheer: f32,
    /// Where the eyes look, length up to 1.
    pub look: Vec2,
}

/// The part of a sip during which the drop is still falling.
pub const FALL: f32 = 0.3;

impl Pose {
    pub fn still(mood: Mood, fill: f32) -> Self {
        Self { mood, fill, time: 0.0, drift: 0.0, blink: 0.0, hop: 0.0, wiggle: 0.0, sip: 0.0, breath: 0.0, cheer: 0.0, look: Vec2::ZERO }
    }
}

const fn rgb(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

fn rgba(x: u32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied((x >> 16) as u8, (x >> 8) as u8, x as u8, a)
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

const INK: Color32 = rgb(0x2B273C);
const IRIS_GLOW: u32 = 0x79C8FF;
const MOUTH: Color32 = rgb(0x742840);
const TONGUE: Color32 = rgb(0xFF93AC);
const BLUSH: u32 = 0xFF86A6;
const SPARK: Color32 = rgb(0xFFD65C);
const SHINE: u32 = 0xFFFFFF;

/// Maps art coordinates to the screen, with squash, stretch and shear for the animations.
struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    s: f32,
    sx: f32,
    sy: f32,
    shear: f32,
}

impl Pen<'_> {
    fn p(&self, v: Vec2) -> Pos2 {
        pos2(self.origin.x + (v.x * self.sx - v.y * self.shear) * self.s, self.origin.y + v.y * self.sy * self.s)
    }

    fn pts(&self, vs: &[Vec2]) -> Vec<Pos2> {
        vs.iter().map(|&v| self.p(v)).collect()
    }

    /// Screen points of a polygon, clockwise on screen as egui's fill expects.
    fn poly(&self, vs: &[Vec2]) -> Vec<Pos2> {
        let mut pts = self.pts(vs);
        let area: f32 = (0..pts.len()).map(|i| (pts[i].x * pts[(i + 1) % pts.len()].y) - (pts[(i + 1) % pts.len()].x * pts[i].y)).sum();
        if area < 0.0 {
            pts.reverse();
        }
        pts
    }

    fn fill(&self, vs: &[Vec2], c: Color32) {
        if vs.len() > 2 {
            self.painter.add(Shape::convex_polygon(self.poly(vs), c, Stroke::NONE));
        }
    }

    fn outline(&self, vs: &[Vec2], w: f32, c: Color32) {
        if vs.len() > 2 {
            self.painter.add(Shape::closed_line(self.pts(vs), Stroke::new(w * self.s, c)));
        }
    }

    /// Open polyline; opaque lines get round caps.
    fn line(&self, vs: &[Vec2], w: f32, c: Color32) {
        if vs.len() < 2 {
            return;
        }
        let pts = self.pts(vs);
        if c.a() == 255 {
            for end in [pts[0], pts[pts.len() - 1]] {
                self.painter.circle_filled(end, w * self.s * 0.5, c);
            }
        }
        self.painter.add(Shape::line(pts, Stroke::new(w * self.s, c)));
    }

    fn dot(&self, c: Vec2, r: f32, col: Color32) {
        if r < 1.2 {
            // too small for a squash to show: egui draws it far cheaper as a plain circle
            self.painter.circle_filled(self.p(c), r * self.s, col);
        } else {
            self.fill(&ellipse(c, vec2(r, r), 0.0), col);
        }
    }

    /// Convex polygon with a vertical gradient, anti-aliased by egui's tessellator.
    fn gradient(&self, vs: &[Vec2], top: Color32, bottom: Color32) {
        if vs.len() < 3 {
            return;
        }
        let pts = self.poly(vs);
        let (y0, y1) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
        let mut mesh = Mesh::default();
        let mut tess = Tessellator::new(self.painter.pixels_per_point(), TessellationOptions::default(), [1, 1], vec![]);
        tess.tessellate_shape(Shape::convex_polygon(pts, Color32::WHITE, Stroke::NONE), &mut mesh);
        for v in &mut mesh.vertices {
            let t = (v.pos.y - y0) / (y1 - y0).max(0.001);
            v.color = mix(top, bottom, t).gamma_multiply(v.color.a() as f32 / 255.0);
        }
        self.painter.add(Shape::mesh(mesh));
    }

    /// Soft contact shadow on the floor.
    fn shadow(&self, c: Vec2, r: Vec2, alpha: u8) {
        let rim: Vec<Vec2> = (0..48).map(|i| c + Vec2::angled(i as f32 / 48.0 * TAU) * r).collect();
        fan(self, c, &rim, Color32::from_black_alpha(alpha), Color32::TRANSPARENT);
    }

    fn text(&self, at: Vec2, text: &str, size: f32, c: Color32) {
        self.painter.text(self.p(at), Align2::CENTER_CENTER, text, FontId::new(size * self.s, crate::theme::heavy()), c);
    }
}

fn rotate(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Enough segments for a curve to look round at up to 2× scale without oversampling tiny shapes.
fn segments(radius: f32, span: f32) -> usize {
    ((radius * span.abs() / 1.8) as usize).clamp(8, 64)
}

fn ellipse(c: Vec2, r: Vec2, rot: f32) -> Vec<Vec2> {
    let n = segments(r.x.max(r.y), TAU).clamp(14, 56);
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * TAU;
            c + rotate(vec2(a.cos() * r.x, a.sin() * r.y), rot)
        })
        .collect()
}

/// Points along an elliptic arc, angles growing clockwise on screen (0 = right, PI/2 = down).
fn arc(c: Vec2, r: Vec2, a0: f32, a1: f32) -> Vec<Vec2> {
    let n = segments(r.x.max(r.y), a1 - a0);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos() * r.x, a.sin() * r.y)
        })
        .collect()
}

fn rounded_rect(min: Vec2, max: Vec2, r: f32) -> Vec<Vec2> {
    let r2 = vec2(r, r);
    let mut v = arc(vec2(max.x - r, min.y + r), r2, -PI / 2.0, 0.0);
    v.extend(arc(vec2(max.x - r, max.y - r), r2, 0.0, PI / 2.0));
    v.extend(arc(vec2(min.x + r, max.y - r), r2, PI / 2.0, PI));
    v.extend(arc(vec2(min.x + r, min.y + r), r2, PI, PI * 1.5));
    v
}

/// Convex hull of two circles at any angle: smooth drops, plush ears, flippers and flukes.
fn capsule_drop(a: Vec2, ra: f32, b: Vec2, rb: f32) -> Vec<Vec2> {
    let d = b - a;
    let dist = d.length().max((rb - ra).abs() + 0.01);
    let dir = d.y.atan2(d.x);
    let phi = ((rb - ra) / dist).clamp(-0.99, 0.99).asin();
    let mut v = arc(a, vec2(ra, ra), dir + PI * 0.5 + phi, dir + PI * 1.5 - phi);
    v.extend(arc(b, vec2(rb, rb), dir - PI * 0.5 - phi, dir + PI * 0.5 + phi));
    v
}

/// Convex hull of a small circle on top of a bigger one: a vertical drop.
fn drop_shape(top: Vec2, rt: f32, bottom: Vec2, rb: f32) -> Vec<Vec2> {
    capsule_drop(top, rt, bottom, rb)
}

fn scale_about(poly: &[Vec2], c: Vec2, k: f32) -> Vec<Vec2> {
    poly.iter().map(|&v| c + (v - c) * k).collect()
}

/// Keeps the part of a convex polygon below (or above) the line y = level + tilt * x.
fn clip(poly: &[Vec2], level: f32, tilt: f32, below: bool) -> Vec<Vec2> {
    let f = |v: Vec2| {
        let d = v.y - level - tilt * v.x;
        if below { d } else { -d }
    };
    let mut out = Vec::with_capacity(poly.len() + 2);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (fa, fb) = (f(a), f(b));
        if fa >= 0.0 {
            out.push(a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    out
}

/// Top and bottom of a convex polygon along the vertical line at `x`.
fn vertical_span(poly: &[Vec2], x: f32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if (a.x - x) * (b.x - x) <= 0.0 && a.x != b.x {
            let y = a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
            span = Some(span.map_or((y, y), |(t, d)| (t.min(y), d.max(y))));
        }
    }
    span
}

fn water_level(empty: f32, full: f32, p: &Pose) -> f32 {
    empty + (full - empty) * p.fill.clamp(0.0, 1.0)
}

/// Water inside a convex container up to `level`, with the simulated waves on top: a meniscus
/// against the glass, glints where the waves face the light, and the droplets in flight. Built
/// as vertical strips; the container outline drawn afterwards hides the strip edges.
/// `swell`: `Some(time)` adds the slow roll of the sea.
#[allow(clippy::too_many_arguments)]
fn wavy_water(pen: &Pen, container: &[Vec2], level: f32, water: &Water, top: Color32, bottom: Color32, swell: Option<f32>, droplets: bool) {
    let (x0, x1) = container.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.x), b.max(v.x)));
    let floor = container.iter().fold(f32::MIN, |a, v| a.max(v.y));
    let colour = |y: f32| mix(top, bottom, (y - level) / (floor - level).max(1.0));
    // the sea fades out at its sides instead of ending like a box
    let fade = |x: f32| if swell.is_some() { smoothstep(0.0, 9.0, (x - x0).min(x1 - x)) } else { 1.0 };
    let walls = horizontal_span(container, level);
    let cols = 56;
    // (x, surface, top and bottom of the container) for each column
    let columns: Vec<Option<(f32, f32, f32, f32)>> = (0..=cols)
        .map(|j| {
            let u = j as f32 / cols as f32;
            let x = x0 + (x1 - x0) * (0.003 + 0.994 * u);
            let (y_top, y_bottom) = vertical_span(container, x)?;
            let mut wave = level + water.height(u);
            match (swell, walls) {
                (Some(time), _) => wave += (x * 0.105 - time * 1.25).sin() * 1.35 + (x * 0.21 - time * 1.85 + 1.3).sin() * 0.45,
                (None, Some((l, r))) => wave -= (-(x - l).min(r - x).max(0.0) / 1.4).exp(), // it creeps up the glass
                _ => {}
            }
            Some((x, wave, y_top, y_bottom))
        })
        .collect();
    let (mut body, mut glow, mut crest) = (Mesh::default(), Mesh::default(), Mesh::default());
    let (mut joined, mut crest_joined) = (false, false);
    for (j, col) in columns.iter().enumerate() {
        let Some((x, wave, y_top, y_bottom)) = *col else {
            joined = false;
            crest_joined = false;
            continue;
        };
        let y = wave.clamp(y_top, y_bottom);
        let band = (y + 3.5).min(y_bottom);
        let i = body.vertices.len() as u32;
        let k = fade(x);
        body.colored_vertex(pen.p(vec2(x, y)), colour(y).gamma_multiply(k));
        body.colored_vertex(pen.p(vec2(x, y_bottom)), colour(y_bottom).gamma_multiply(k));
        glow.colored_vertex(pen.p(vec2(x, y)), rgba(SHINE, 70).gamma_multiply(k));
        glow.colored_vertex(pen.p(vec2(x, band)), Color32::TRANSPARENT);
        if joined {
            for m in [&mut body, &mut glow] {
                m.add_triangle(i - 2, i - 1, i);
                m.add_triangle(i - 1, i + 1, i);
            }
        }
        joined = true;
        if wave > y_top + 0.15 && wave < y_bottom - 0.15 {
            let slope = match (columns[j.saturating_sub(1)], columns[(j + 1).min(cols)]) {
                (Some(a), Some(c)) if c.0 > a.0 => -(c.1 - a.1) / (c.0 - a.0),
                _ => 0.0,
            };
            let alpha = (0.48 + 0.44 * smoothstep(-0.02, 0.32, slope)) * k;
            let ci = crest.vertices.len() as u32;
            crest.colored_vertex(pen.p(vec2(x, (wave - 0.55).max(y_top))), rgba(SHINE, (alpha * 225.0) as u8));
            crest.colored_vertex(pen.p(vec2(x, (wave + 1.15).min(y_bottom))), rgba(SHINE, (alpha * 85.0) as u8));
            if crest_joined {
                crest.add_triangle(ci - 2, ci - 1, ci);
                crest.add_triangle(ci - 1, ci + 1, ci);
            }
            crest_joined = true;
        } else {
            crest_joined = false;
        }
    }
    pen.painter.add(Shape::mesh(body));
    pen.painter.add(Shape::mesh(glow));
    pen.painter.add(Shape::mesh(crest));
    if droplets {
        for d in water.droplets() {
            let c = vec2(x0 + (x1 - x0) * d.u, level + d.y);
            if vertical_span(container, c.x).is_some_and(|(y_top, _)| c.y > y_top + d.r) {
                pen.fill(&ellipse(c, vec2(d.r, d.r * 1.15), 0.0), top);
                pen.dot(c + vec2(-0.35, -0.4) * d.r, d.r * 0.38, rgba(SHINE, 210));
            }
        }
    }
}

/// Left and right of a convex polygon along the horizontal line at `y`.
fn horizontal_span(poly: &[Vec2], y: f32) -> Option<(f32, f32)> {
    let mut span: Option<(f32, f32)> = None;
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        if (a.y - y) * (b.y - y) <= 0.0 && a.y != b.y {
            let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
            span = Some(span.map_or((x, x), |(l, r)| (l.min(x), r.max(x))));
        }
    }
    span
}

/// A shape that need not be convex, as vertical strips from x0 to x1: `span(x)` gives the top and
/// bottom of each column (`None` leaves a gap), `colour(x, y)` the colour at each end.
fn strips(pen: &Pen, x0: f32, x1: f32, n: usize, span: impl Fn(f32) -> Option<(f32, f32)>, colour: impl Fn(f32, f32) -> Color32) {
    let mut mesh = Mesh::default();
    let mut joined = false;
    for j in 0..=n {
        let x = x0 + (x1 - x0) * j as f32 / n as f32;
        match span(x) {
            Some((a, b)) if b > a => {
                let i = mesh.vertices.len() as u32;
                mesh.colored_vertex(pen.p(vec2(x, a)), colour(x, a));
                mesh.colored_vertex(pen.p(vec2(x, b)), colour(x, b));
                if joined {
                    mesh.add_triangle(i - 2, i - 1, i);
                    mesh.add_triangle(i - 1, i + 1, i);
                }
                joined = true;
            }
            _ => joined = false,
        }
    }
    pen.painter.add(Shape::mesh(mesh));
}

/// A shape that need not be convex but is seen whole from `hub` (a fin from its root), filled as
/// a fan from there, the colour going from `inner` at the hub to `outer` at the rim. Not
/// anti-aliased: draw its outline on top.
fn fan(pen: &Pen, hub: Vec2, rim: &[Vec2], inner: Color32, outer: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(pen.p(hub), inner);
    for &v in rim {
        mesh.colored_vertex(pen.p(v), outer);
    }
    for i in 1..rim.len() as u32 {
        mesh.add_triangle(0, i, i + 1);
    }
    mesh.add_triangle(0, rim.len() as u32, 1);
    pen.painter.add(Shape::mesh(mesh));
}

/// A smooth closed curve through `pts` (Catmull-Rom), `per` points per stretch.
fn spline(pts: &[Vec2], per: usize) -> Vec<Vec2> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * per);
    for i in 0..n {
        let (p0, p1, p2, p3) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        for k in 0..per {
            let t = k as f32 / per as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push((p1 * 2.0 + (p2 - p0) * t + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2 + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3) * 0.5);
        }
    }
    out
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Air bubbles: rise calmly with normalized vertical phase so changing the water level never jumps.
fn bubbles(pen: &Pen, container: &[Vec2], spots: &[(f32, f32, f32)], level: f32, floor: f32, p: &Pose) {
    let span = floor - level;
    if span < 6.0 {
        return;
    }
    for (i, &(ux, phase0, r)) in spots.iter().enumerate() {
        let travel = (span - r * 2.0 - 2.0).max(0.0);
        if travel <= 0.0 {
            continue;
        }
        let speed = 0.13 + (i % 3) as f32 * 0.035;
        let phase = (phase0 + p.drift * speed).rem_euclid(1.0);
        let y = (floor - r - 1.0) - phase * travel;
        let Some((left, right)) = horizontal_span(container, y) else { continue };
        if right - left < r * 2.8 + 4.0 {
            continue;
        }
        let wobble = (p.drift * 2.2 + i as f32 * 1.7).sin() * 1.1;
        let x = (((left + right) * 0.5 + ux * (right - left) * 0.46) + wobble).clamp(left + r + 2.5, right - r - 2.5);
        let fade = smoothstep(0.0, 0.14, phase) * (1.0 - smoothstep(0.84, 1.0, phase));
        if fade > 0.02 {
            bubble(pen, vec2(x, y), r, fade);
        }
    }
}

/// An air bubble: a faint disc with a bright rim and tiny glossy glint.
fn bubble(pen: &Pen, c: Vec2, r: f32, alpha: f32) {
    let shape = ellipse(c, vec2(r, r), 0.0);
    pen.fill(&shape, rgba(SHINE, (65.0 * alpha) as u8));
    pen.outline(&shape, 0.3 + r * 0.12, rgba(SHINE, (175.0 * alpha) as u8));
    pen.dot(c + vec2(-0.32 * r, -0.32 * r), r * 0.28, rgba(SHINE, (210.0 * alpha) as u8));
}

/// Where the shared extras go for each style. `pour` is where a drink lands; `dry` when that is
/// not water (the simulated water makes its own splash).
struct Anchors {
    sweat: Vec2,
    zzz: Vec2,
    top: f32,
    pour: Vec2,
    dry: bool,
}

/// Who is on screen: one of the built-in buddies, or one from a pack.
#[derive(Clone, Copy)]
pub enum Look<'a> {
    Builtin(Style),
    Pack(&'a Pack),
}

impl Look<'_> {
    pub fn name(&self) -> &str {
        match self {
            Look::Builtin(style) => style.name(),
            Look::Pack(pack) => &pack.name,
        }
    }
}

/// Whether it shows water where drinks land: the water only moves (and costs frames) where you
/// can see it.
pub fn wet(look: Look, fill: f32) -> bool {
    match look {
        Look::Builtin(Style::Drop | Style::Cat | Style::Dog) => fill > 0.0,
        Look::Builtin(Style::Plant) => false,
        Look::Builtin(Style::Fish) => true,
        Look::Builtin(Style::Whale) => sea_level(fill) < dune(-24.0),
        Look::Pack(pack) => pack.water().is_some() && fill > 0.0,
    }
}

/// Where a drink hits the water, across the container (0 = left, 1 = right).
pub fn splash_spot(look: Look) -> f32 {
    match look {
        Look::Builtin(Style::Whale) => 0.26,
        Look::Pack(pack) => match (pack.water(), pack.anchors().2) {
            (Some(w), Some(pour)) => {
                let (x0, x1) = w.container.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.x), b.max(v.x)));
                ((pour.x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0)
            }
            _ => 0.5,
        },
        _ => 0.5,
    }
}

/// Draws a buddy in `rect` and returns where the top of the drawing is on screen, for what goes
/// above it (bubbles, labels).
pub fn paint(painter: &Painter, rect: Rect, look: Look, p: &Pose, water: &Water, fish: &Fish) -> f32 {
    let s = rect.width().min(rect.height()) / 100.0;
    if s <= 0.0 {
        return rect.top();
    }
    let floor = pos2(rect.center().x, rect.bottom());
    let hop = (p.hop * PI).sin();
    let landing = if p.hop > 0.7 { ((p.hop - 0.7) / 0.3 * PI).sin() * 0.09 } else { 0.0 };
    let breath = (p.breath * PI).sin() * 0.035;
    let droop = if p.mood == Mood::Parched { 0.95 } else { 1.0 };
    let shear = (p.wiggle * TAU * 2.5).sin() * (1.0 - p.wiggle) * 0.16;

    let ground = Pen { painter, origin: floor, s, sx: 1.0, sy: 1.0, shear: 0.0 };
    ground.shadow(vec2(0.0, -1.5), vec2(34.0 * (1.0 - hop * 0.35), 5.0), 60);

    let pen = Pen { painter, origin: floor - vec2(0.0, hop * 12.0 * s), s, sx: 1.0 + landing + breath * 0.5, sy: (1.0 - landing + breath) * droop, shear };
    let anchors = match look {
        Look::Builtin(Style::Drop) => drop(&pen, p, water),
        Look::Builtin(Style::Cat) => cat(&pen, p, water),
        Look::Builtin(Style::Dog) => dog(&pen, p, water),
        Look::Builtin(Style::Plant) => plant(&pen, p),
        Look::Builtin(Style::Fish) => fishbowl(&pen, p, water, fish),
        Look::Builtin(Style::Whale) => whale(&pen, p, water),
        Look::Pack(pack) => pack_art(&pen, p, water, pack),
    };
    extras(&pen, p, &anchors);
    pen.p(vec2(0.0, anchors.top)).y
}

/// A buddy from a pack: its pictures in layers (back, progress stage, water, mood, front), with
/// the same hops, squashes and shakes as the built-in ones.
fn pack_art(pen: &Pen, p: &Pose, water: &Water, pack: &Pack) -> Anchors {
    let layers = pack.layers(p.mood, p.blink > 0.5, p.fill);
    let level = pack.water().map(|w| w.empty + (w.full - w.empty) * p.fill.clamp(0.0, 1.0));
    let sea = |over: bool| {
        if let (Some(w), Some(level)) = (pack.water(), level)
            && w.over == over
            && p.fill > 0.0
        {
            wavy_water(pen, &w.container, level, water, w.top, w.bottom, None, true);
        }
    };
    for layer in [layers.back, layers.stage].into_iter().flatten() {
        picture(pen, layer);
    }
    sea(false);
    picture(pen, layers.mood);
    sea(true);
    if let Some(front) = layers.front {
        picture(pen, front);
    }
    let (sweat, zzz, pour) = pack.anchors();
    let pour = match (pour, level) {
        (Some(at), Some(level)) => vec2(at.x, level),
        (Some(at), None) => at,
        (None, level) => vec2(0.0, level.unwrap_or(-40.0)),
    };
    Anchors { sweat, zzz, top: -100.0, pour, dry: pack.water().is_none() }
}

/// A pack picture filling the art box (bottom-centred when it is not square), through the pen.
fn picture(pen: &Pen, pic: &Picture) {
    let [w, h] = pic.size.map(|v| v.max(1) as f32);
    let (bw, bh) = if w >= h { (100.0, 100.0 * h / w) } else { (100.0 * w / h, 100.0) };
    let corners = [vec2(-bw / 2.0, -bh), vec2(bw / 2.0, -bh), vec2(bw / 2.0, 0.0), vec2(-bw / 2.0, 0.0)];
    let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut mesh = Mesh::with_texture(pic.texture.id());
    for (c, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(Vertex { pos: pen.p(c), uv, color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    pen.painter.add(Shape::mesh(mesh));
}

// ---------------------------------------------------------------- faces

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    /// Open, with the upper lid lowered by 0..1.
    Open(f32),
    Happy,
    Shut,
}

#[derive(Clone, Copy, PartialEq)]
enum Mouth {
    Smile,
    Cat,
    Grin,
    Wavy,
    Pant,
    O,
}

fn expression(p: &Pose) -> (Eyes, Mouth) {
    if p.sip > 0.0 {
        return (Eyes::Happy, Mouth::O);
    }
    match p.mood {
        Mood::Asleep => (Eyes::Shut, Mouth::O),
        Mood::Done => (Eyes::Happy, Mouth::Grin),
        Mood::Happy => (Eyes::Open(0.0), Mouth::Grin),
        Mood::Fine => (Eyes::Open(0.0), Mouth::Smile),
        Mood::Thirsty => (Eyes::Open(0.35), Mouth::Wavy),
        Mood::Parched => (Eyes::Open(0.55), Mouth::Pant),
    }
}

/// `c`: point between the eyes; `gap`: half the distance between them; `k`: size;
/// `cat_mouth`: draws a `:3` smile when calm (`Mood::Fine`).
struct Face {
    c: Vec2,
    gap: f32,
    k: f32,
    cat_mouth: bool,
}

fn eye(pen: &Pen, c: Vec2, k: f32, eyes: Eyes, p: &Pose, side: f32) {
    match eyes {
        Eyes::Happy => pen.line(&arc(c + vec2(0.0, 2.2 * k), vec2(4.2 * k, 4.0 * k), PI * 1.1, PI * 1.9), 2.2 * k, INK),
        Eyes::Shut => pen.line(&arc(c + vec2(0.0, -k), vec2(4.1 * k, 3.0 * k), PI * 0.12, PI * 0.88), 2.1 * k, INK),
        Eyes::Open(lid) => {
            let c = c + p.look * 1.4 * k;
            let h = 5.9 * k * (1.0 - p.blink).max(0.1);
            let mut shape = ellipse(c, vec2(4.6 * k, h), 0.0);
            if lid > 0.0 {
                // sad lids: lower towards the outer corner
                let m = side * 0.3;
                shape = clip(&shape, c.y - h + 2.0 * h * lid - m * c.x, m, true);
            }
            pen.fill(&shape, INK);
            if h > 2.4 * k {
                // soft lower-iris glow for lively kawaii eyes
                pen.painter.circle_filled(pen.p(c + vec2(0.0, 2.5 * k * h / (5.9 * k))), 1.9 * k * pen.s, rgba(IRIS_GLOW, 95));
                if lid == 0.0 {
                    pen.dot(c + vec2(-1.6 * k, -2.0 * k * h / (5.9 * k)), 1.95 * k, Color32::WHITE);
                }
                pen.dot(c + vec2(1.6 * k, 1.7 * k), 0.9 * k, rgba(SHINE, 225));
            }
            if lid > 0.0 {
                let inner = c + vec2(-side * 2.5 * k, -8.8 * k);
                let outer = c + vec2(side * 3.6 * k, -6.8 * k + lid * 1.5 * k);
                pen.line(&[inner, outer], 1.7 * k, INK);
            }
        }
    }
}

fn mouth(pen: &Pen, c: Vec2, k: f32, m: Mouth) {
    match m {
        Mouth::Smile => pen.line(&arc(c + vec2(0.0, -2.4 * k), vec2(3.5 * k, 3.2 * k), 0.18 * PI, 0.82 * PI), 1.8 * k, INK),
        Mouth::Cat => {
            for side in [-1.0f32, 1.0] {
                pen.line(&arc(c + vec2(side * 2.4 * k, -1.6 * k), vec2(2.4 * k, 2.3 * k), 0.12 * PI, 0.88 * PI), 1.7 * k, INK);
            }
        }
        Mouth::Grin => {
            pen.fill(&arc(c + vec2(0.0, -1.2 * k), vec2(4.8 * k, 4.5 * k), 0.0, PI), MOUTH);
            pen.fill(&ellipse(c + vec2(0.0, 1.8 * k), vec2(2.7 * k, 1.5 * k), 0.0), TONGUE);
        }
        Mouth::Wavy => {
            let pts: Vec<Vec2> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    c + vec2((t - 0.5) * 8.5 * k, (t * TAU * 1.5).sin() * 0.9 * k)
                })
                .collect();
            pen.line(&pts, 1.7 * k, INK);
        }
        Mouth::Pant => {
            pen.fill(&ellipse(c + vec2(0.0, 0.4 * k), vec2(3.1 * k, 3.4 * k), 0.0), MOUTH);
            pen.fill(&ellipse(c + vec2(0.0, 3.3 * k), vec2(2.3 * k, 2.6 * k), 0.0), TONGUE);
            pen.line(&[c + vec2(0.0, 1.8 * k), c + vec2(0.0, 4.3 * k)], 0.6 * k, rgba(0xD9607C, 150));
        }
        Mouth::O => pen.fill(&ellipse(c + vec2(0.0, 0.4 * k), vec2(2.1 * k, 2.5 * k), 0.0), MOUTH),
    }
}

fn face(pen: &Pen, f: Face, p: &Pose) {
    let (eyes, mut m) = expression(p);
    if f.cat_mouth && m == Mouth::Smile {
        m = Mouth::Cat;
    }
    let blush = match p.mood {
        Mood::Happy | Mood::Done => 135,
        Mood::Thirsty | Mood::Parched => 55,
        _ => 95,
    } + if p.sip > 0.0 { 65 } else { 0 };
    for side in [-1.0, 1.0] {
        let c = f.c + vec2(side * f.gap, 0.0);
        pen.fill(&ellipse(c + vec2(side * 2.8 * f.k, 6.8 * f.k), vec2(4.2 * f.k, 2.5 * f.k), 0.0), rgba(BLUSH, blush));
        eye(pen, c, f.k, eyes, p, side);
    }
    mouth(pen, f.c + vec2(0.0, 7.6 * f.k), f.k, m);
}

// ---------------------------------------------------------------- shared extras

fn small_drop(pen: &Pen, at: Vec2, r: f32, fill: Color32) {
    let d = drop_shape(at + vec2(0.0, -1.6 * r), 0.25 * r, at, r);
    pen.fill(&d, fill);
    pen.outline(&d, 0.35 * r, rgb(0x3E9BD6));
    pen.dot(at + vec2(-0.35 * r, -0.2 * r), 0.28 * r, Color32::WHITE);
}

fn sparkle(pen: &Pen, at: Vec2, r: f32, c: Color32) {
    let w = r * 0.28;
    pen.fill(&[at + vec2(0.0, -r), at + vec2(w, 0.0), at + vec2(0.0, r), at + vec2(-w, 0.0)], c);
    pen.fill(&[at + vec2(-r, 0.0), at + vec2(0.0, -w), at + vec2(r, 0.0), at + vec2(0.0, w)], c);
}

fn extras(pen: &Pen, p: &Pose, a: &Anchors) {
    match p.mood {
        Mood::Thirsty => small_drop(pen, a.sweat, 3.4, rgb(0xBFE8FF)),
        Mood::Parched => {
            small_drop(pen, a.sweat, 3.6, rgb(0xBFE8FF));
            small_drop(pen, a.sweat + vec2(7.0, 9.0), 2.6, rgb(0xBFE8FF));
        }
        Mood::Asleep => {
            let lift = (p.breath * PI).sin() * 2.5;
            for (i, (dx, dy, size)) in [(0.0, 0.0, 7.5), (6.5, -8.0, 9.5), (14.0, -17.0, 12.0)].into_iter().enumerate() {
                let at = a.zzz + vec2(dx, dy - lift * (i as f32 + 1.0) * 0.5);
                for o in [vec2(-0.7, 0.0), vec2(0.7, 0.0), vec2(0.0, -0.7), vec2(0.0, 0.7)] {
                    pen.text(at + o, "z", size, INK);
                }
                pen.text(at, "z", size, rgb(0xE6F6FF));
            }
        }
        Mood::Done => {
            // the stars of a goal met twinkle, each on its own beat
            for (i, (x, y, r)) in [(-40.0, -66.0, 5.0), (38.0, -86.0, 6.5), (42.0, -40.0, 4.0)].into_iter().enumerate() {
                let beat = 0.78 + 0.22 * (p.drift * 2.6 + i as f32 * 2.1).sin();
                sparkle(pen, vec2(x, y), r * beat, SPARK.gamma_multiply(beat));
            }
        }
        _ => {}
    }
    if p.sip > 0.0 {
        if p.sip < FALL {
            // the drink falls in…
            let k = p.sip / FALL;
            let y = (a.top - 14.0) + (a.pour.y - a.top + 12.0) * k * k;
            small_drop(pen, vec2(a.pour.x, y), 3.6, rgb(0x8FD8FA));
        } else if a.dry {
            // …and splashes
            let k = (p.sip - FALL) / (1.0 - FALL);
            for i in 0..6 {
                let angle = -PI / 2.0 + (i as f32 - 2.5) * 0.45;
                let c = a.pour + vec2(angle.cos(), angle.sin()) * (3.0 + k * 16.0) + vec2(0.0, k * k * 18.0);
                pen.dot(c, 1.9 * (1.0 - k * 0.5), rgba(0x5EC4F5, ((1.0 - k) * 255.0) as u8));
            }
        }
    }
    if p.cheer > 0.0 {
        const COLORS: [u32; 5] = [0xFFD45C, 0xFF8FB1, 0x7FD6FF, 0x8EE07F, 0xC5A3FF];
        let k = p.cheer;
        for i in 0..18 {
            let f = i as f32;
            let c = vec2((f * 37.0) % 100.0 - 50.0 + (k * 8.0 + f).sin() * 4.0, -108.0 + k * (70.0 + (f * 13.0) % 30.0));
            let quad: Vec<Vec2> = [vec2(-2.4, -1.3), vec2(2.4, -1.3), vec2(2.4, 1.3), vec2(-2.4, 1.3)].iter().map(|&v| c + rotate(v, k * 9.0 + f)).collect();
            pen.fill(&quad, rgba(COLORS[i % 5], ((1.0 - k * k) * 255.0) as u8));
        }
    }
}

// ---------------------------------------------------------------- styles

fn drop(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let body = drop_shape(vec2(0.0, -89.5), 7.5, vec2(0.0, -38.5), 37.5);
    pen.gradient(&body, rgb(0xF2FBFF), rgb(0xCDEEFF));
    let level = water_level(-4.0, -94.0, p);
    if p.fill > 0.0 {
        wavy_water(pen, &body, level, water, rgb(0x7CE4FF), rgb(0x1D8FE5), None, true);
        bubbles(pen, &body, &[(-0.46, 0.16, 2.2), (0.34, 0.44, 1.6), (0.50, 0.08, 2.4), (-0.14, 0.72, 1.45)], level, -3.5, p);
    }
    // glass: a soft inner rim, subtle bottom sheen and crisp harmonious outline
    pen.outline(&scale_about(&body, vec2(0.0, -42.0), 0.92), 1.8, rgba(SHINE, 130));
    pen.outline(&body, 2.6, rgb(0x287FC2));
    // glossy kawaii specular arc on the upper left
    pen.line(&arc(vec2(0.0, -38.5), vec2(29.0, 29.0), PI * 1.1, PI * 1.38), 4.2, rgba(SHINE, 215));
    pen.dot(vec2(-24.8, -32.0), 2.1, rgba(SHINE, 215));
    pen.line(&[vec2(-6.0, -76.0), vec2(-9.5, -70.5)], 2.8, rgba(SHINE, 185));
    face(pen, Face { c: vec2(0.0, -37.0), gap: 13.0, k: 1.05, cat_mouth: false }, p);
    Anchors { sweat: vec2(28.0, -67.0), zzz: vec2(25.0, -74.0), top: -98.0, pour: vec2(0.0, level), dry: false }
}

fn cat(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let cx = -10.0;
    let (fur, fur_low, line, cream, tabby) = (rgb(0xFFE2B5), rgb(0xF4AB60), rgb(0xA65E2E), rgb(0xFFF7EA), rgb(0xDC873E));
    let level = glass_of_water(pen, p, water);
    // smooth S-curved cat tail behind the body, wagging in joy
    let done = p.mood == Mood::Done;
    let joy = if done { 1.0 } else { (p.hop + p.wiggle + p.sip).min(1.0) };
    let wag = ((if done { p.drift } else { p.time }) * 11.0).sin() * joy;
    let (p0, p1, p2, p3) = (vec2(-19.5, -10.5), vec2(-37.0, -8.5), vec2(-42.5 + wag * 3.0, -25.5), vec2(-34.0 + wag * 4.5, -37.5 + wag.abs() * 1.2));
    let tail: Vec<Vec2> = (0..=20)
        .map(|i| {
            let t = i as f32 / 20.0;
            let u = 1.0 - t;
            p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
        })
        .collect();
    pen.dot(p3, 4.4, line);
    pen.line(&tail, 8.8, line);
    pen.line(&tail, 5.0, fur_low);
    for &idx in &[7usize, 11, 14] {
        pen.line(&tail[idx..=idx + 1], 4.8, tabby);
    }
    pen.line(&tail[16..], 5.0, cream);
    pen.dot(p3, 2.5, cream);
    // cozy tucked hind haunches behind the sitting body
    for side in [-1.0f32, 1.0] {
        let haunch = ellipse(vec2(cx + side * 14.0, -11.5), vec2(6.6, 7.6), side * 0.15);
        pen.fill(&haunch, mix(fur, fur_low, 0.55));
        pen.outline(&haunch, 2.2, line);
        let hind = ellipse(vec2(cx + side * 16.5, -4.6), vec2(4.4, 2.8), 0.0);
        pen.fill(&hind, cream);
        pen.outline(&hind, 1.8, line);
    }
    // compact sitting body with fluffy cream chest
    let body = drop_shape(vec2(cx, -33.5), 11.8, vec2(cx, -16.8), 15.8);
    pen.gradient(&body, fur, fur_low);
    pen.outline(&body, 2.5, line);
    pen.fill(&ellipse(vec2(cx, -21.0), vec2(9.2, 11.2), 0.0), cream);
    // front sitting legs and cream paws with kitty toe lines
    for x in [cx - 6.2, cx + 6.2] {
        let leg = rounded_rect(vec2(x - 3.8, -23.5), vec2(x + 3.8, -4.0), 3.8);
        pen.fill(&leg, mix(fur, fur_low, 0.35));
        pen.outline(&leg, 2.0, line);
        let paw = ellipse(vec2(x, -4.4), vec2(5.8, 3.6), 0.0);
        pen.fill(&paw, cream);
        pen.outline(&paw, 2.0, line);
        pen.line(&[vec2(x - 1.5, -2.0), vec2(x - 1.5, -4.0)], 1.0, rgba(0xA65E2E, 140));
        pen.line(&[vec2(x + 1.5, -2.0), vec2(x + 1.5, -4.0)], 1.0, rgba(0xA65E2E, 140));
    }
    // pastel mint collar with shiny golden bell
    let collar = arc(vec2(cx, -37.2), vec2(12.2, 6.4), PI * 0.12, PI * 0.88);
    pen.line(&collar, 4.6, rgb(0x3D9E8A));
    pen.line(&collar.iter().map(|&v| v - vec2(0.0, 0.5)).collect::<Vec<_>>(), 3.0, rgb(0x63D2B9));
    let bell = vec2(cx, -29.2);
    pen.fill(&ellipse(bell, vec2(2.8, 2.8), 0.0), rgb(0xFFD34E));
    pen.outline(&ellipse(bell, vec2(2.8, 2.8), 0.0), 1.1, rgb(0xB57E1A));
    pen.dot(bell + vec2(-0.8, -0.8), 0.75, rgba(SHINE, 215));
    // cute angled rounded cat ears behind the chibi head
    for side in [-1.0f32, 1.0] {
        let tip = vec2(cx + side * 19.0, -78.5);
        let base = vec2(cx + side * 11.0, -59.5);
        let ear = capsule_drop(tip, 3.0, base, 9.8);
        pen.gradient(&ear, fur, fur_low);
        pen.outline(&ear, 2.4, line);
        let inner = capsule_drop(vec2(cx + side * 17.4, -75.0), 1.4, vec2(cx + side * 11.5, -61.8), 5.4);
        pen.fill(&inner, rgb(0xFFB0C0));
    }
    // big round chibi kitty head with tabby markings
    let head = ellipse(vec2(cx, -53.2), vec2(23.2, 18.8), 0.0);
    pen.gradient(&head, fur, fur_low);
    pen.line(&arc(vec2(cx, -53.2), vec2(17.5, 14.0), PI * 1.15, PI * 1.42), 2.6, rgba(SHINE, 95));
    for (dx, len) in [(-5.2f32, 4.2f32), (0.0, 5.6), (5.2, 4.2)] {
        pen.line(&[vec2(cx + dx, -71.5), vec2(cx + dx * 0.85, -71.5 + len)], 2.2, tabby);
    }
    for side in [-1.0f32, 1.0] {
        for dy in [-2.2f32, 1.8] {
            pen.line(&[vec2(cx + side * 22.2, -52.5 + dy), vec2(cx + side * 17.2, -52.0 + dy)], 1.8, rgba(0xDC873E, 185));
        }
    }
    pen.outline(&head, 2.5, line);
    // soft cream muzzle, gently curved whiskers, kawaii face and pink nose
    pen.fill(&ellipse(vec2(cx, -45.8), vec2(10.0, 6.2), 0.0), cream);
    for side in [-1.0f32, 1.0] {
        for (y0, y1, y2) in [(-49.2f32, -50.2f32, -50.5f32), (-46.5, -46.8, -45.8)] {
            pen.line(&[vec2(cx + side * 12.0, y0), vec2(cx + side * 19.5, y1), vec2(cx + side * 26.0, y2)], 1.3, rgba(0x8F5127, 170));
        }
    }
    face(pen, Face { c: vec2(cx, -54.2), gap: 10.2, k: 0.90, cat_mouth: true }, p);
    pen.fill(&ellipse(vec2(cx, -49.8), vec2(2.4, 1.7), 0.0), rgb(0xF27D98));
    pen.dot(vec2(cx - 0.7, -50.3), 0.55, rgba(SHINE, 200));
    Anchors { sweat: vec2(15.0, -70.0), zzz: vec2(21.0, -76.0), top: -82.0, pour: vec2(37.5, level), dry: false }
}

/// The cozy rounded glass of water next to Michi and Guagua: the progress. Returns the water's level.
fn glass_of_water(pen: &Pen, p: &Pose, water: &Water) -> f32 {
    let mut glass = vec![vec2(27.5, -45.5), vec2(47.5, -45.5)];
    glass.extend(arc(vec2(42.0, -5.5), vec2(3.5, 3.5), 0.0, PI * 0.5));
    glass.extend(arc(vec2(33.0, -5.5), vec2(3.5, 3.5), PI * 0.5, PI));
    pen.fill(&glass, rgba(0xEAF8FF, 115));
    let level = water_level(-4.5, -41.0, p);
    if p.fill > 0.0 {
        wavy_water(pen, &glass, level, water, rgba(0x82E3FF, 225), rgba(0x2894E4, 240), None, true);
    }
    pen.outline(&glass, 2.2, rgb(0x5FAAD4));
    let rim = ellipse(vec2(37.5, -45.5), vec2(10.0, 2.1), 0.0);
    pen.fill(&rim, rgba(0xEFFAFF, 160));
    pen.outline(&rim, 1.8, rgb(0x5FAAD4));
    pen.line(&[vec2(31.8, -39.0), vec2(32.8, -10.5)], 2.0, rgba(SHINE, 195));
    pen.dot(vec2(31.5, -41.8), 1.0, rgba(SHINE, 200));
    level
}

/// Guagua, a chubby chibi puppy sitting by its glass: big round head, plush floppy ears, an eye
/// patch, a red collar with a golden bell, and a wagging tail.
fn dog(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let cx = -10.0;
    let (fur, fur_low, line, cream) = (rgb(0xF8D7A8), rgb(0xDF9E5E), rgb(0x8E552B), rgb(0xFFF8EC));
    let (ear, ear_low) = (rgb(0xB47442), rgb(0x834D27));
    let level = glass_of_water(pen, p, water);
    // fluffy wagging tail behind the body
    let done = p.mood == Mood::Done;
    let joy = if done { 1.0 } else { (p.hop + p.wiggle + p.sip).min(1.0) };
    let wag = ((if done { p.drift } else { p.time }) * 13.0).sin() * joy;
    let (root, bend, tip) = (vec2(-21.0, -11.0), vec2(-37.0, -14.0), vec2(-35.5 + wag * 4.5, -33.0 + wag.abs()));
    let tail: Vec<Vec2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            root * (1.0 - t) * (1.0 - t) + bend * 2.0 * t * (1.0 - t) + tip * t * t
        })
        .collect();
    pen.line(&tail, 8.6, line);
    pen.line(&tail, 4.8, fur_low);
    pen.line(&tail[9..], 4.8, cream);
    // cozy compact sitting body with fluffy cream chest
    let body = drop_shape(vec2(cx, -33.5), 12.5, vec2(cx, -17.5), 16.5);
    pen.gradient(&body, fur, fur_low);
    pen.outline(&body, 2.5, line);
    pen.fill(&ellipse(vec2(cx, -22.0), vec2(9.5, 11.5), 0.0), cream);
    for x in [cx - 6.5, cx + 6.5] {
        let leg = rounded_rect(vec2(x - 4.0, -24.0), vec2(x + 4.0, -4.0), 4.0);
        pen.fill(&leg, mix(fur, fur_low, 0.45));
        pen.outline(&leg, 2.0, line);
        let paw = ellipse(vec2(x, -4.4), vec2(6.0, 3.8), 0.0);
        pen.fill(&paw, cream);
        pen.outline(&paw, 2.0, line);
    }
    // red collar with shiny golden bell
    let collar = arc(vec2(cx, -37.5), vec2(13.0, 6.8), PI * 0.12, PI * 0.88);
    pen.line(&collar, 4.8, rgb(0xB8322B));
    pen.line(&collar.iter().map(|&v| v - vec2(0.0, 0.5)).collect::<Vec<_>>(), 3.2, rgb(0xEA5346));
    let bell = vec2(cx, -29.0);
    pen.fill(&ellipse(bell, vec2(3.0, 3.0), 0.0), rgb(0xFFD34E));
    pen.outline(&ellipse(bell, vec2(3.0, 3.0), 0.0), 1.1, rgb(0xB57E1A));
    pen.dot(bell + vec2(-0.9, -0.9), 0.8, rgba(SHINE, 215));
    // plush floppy ears hanging from the big chibi head (drawn beside/over the head contour)
    let flap = (p.hop * PI).sin() * 0.32;
    let head = ellipse(vec2(cx, -53.5), vec2(23.5, 19.5), 0.0);
    pen.gradient(&head, fur, fur_low);
    pen.line(&arc(vec2(cx, -53.5), vec2(17.5, 14.5), PI * 1.15, PI * 1.42), 2.6, rgba(SHINE, 95));
    pen.outline(&head, 2.5, line);
    for side in [-1.0f32, 1.0] {
        let top = vec2(cx + side * 19.5, -61.5);
        let drop_v = rotate(vec2(side * 6.5, 16.5), -side * flap);
        let ear_shape = capsule_drop(top, 5.0, top + drop_v, 7.2);
        pen.gradient(&ear_shape, ear, ear_low);
        pen.outline(&ear_shape, 2.4, line);
    }
    // caramel eye patch and soft cream muzzle
    pen.fill(&ellipse(vec2(cx + 10.2, -54.8), vec2(8.0, 7.2), -0.25), rgba(0xB4713E, 195));
    pen.fill(&ellipse(vec2(cx, -46.5), vec2(11.5, 7.0), 0.0), cream);
    face(pen, Face { c: vec2(cx, -54.8), gap: 10.5, k: 0.92, cat_mouth: true }, p);
    // glossy chocolate button nose
    pen.fill(&ellipse(vec2(cx, -50.2), vec2(3.6, 2.5), 0.0), rgb(0x422C24));
    pen.dot(vec2(cx - 1.1, -51.1), 0.9, rgba(SHINE, 215));
    Anchors { sweat: vec2(15.0, -70.0), zzz: vec2(21.0, -73.0), top: -74.0, pour: vec2(37.5, level), dry: false }
}

fn plant(pen: &Pen, p: &Pose) -> Anchors {
    let grow = p.fill.clamp(0.0, 1.0);
    let wilt = match p.mood {
        Mood::Happy | Mood::Done => 0.0,
        Mood::Fine => 0.12,
        Mood::Asleep => 0.3,
        Mood::Thirsty => 0.62,
        Mood::Parched => 1.0,
    };
    let dry = match p.mood {
        Mood::Thirsty => 0.3,
        Mood::Parched => 0.7,
        _ => 0.0,
    };
    let sway = (p.time * 6.5).sin() * (p.hop + p.wiggle + p.sip).min(1.0) * 3.0;
    let leaf = mix(rgb(0x82DE6E), rgb(0xD8C367), dry);
    let leaf_dark = mix(rgb(0x45A855), rgb(0xA68F44), dry);
    let vein = mix(rgb(0x2B7340), rgb(0x826E38), dry);

    // rich soil, darker as it gets watered
    let soil = ellipse(vec2(0.0, -46.2), vec2(23.5, 4.6), 0.0);
    pen.fill(&soil, mix(rgb(0xB38B67), rgb(0x573A2B), grow));
    pen.outline(&soil, 1.4, mix(rgb(0x8A6748), rgb(0x3D281D), grow));
    for (x, r) in [(-12.0, 1.2), (9.0, 1.0), (15.0, 0.8)] {
        pen.dot(vec2(x, -46.8), r, rgba(0xE2CCB0, 165));
    }

    // the stem grows with every glass, and bends over when thirsty
    let base = vec2(0.0, -45.5);
    let len = 5.5 + 46.0 * grow.powf(0.85);
    let tip = base + vec2(sway * len / 50.0 + wilt * len * 0.42, -len * (1.0 - 0.3 * wilt));
    let ctrl = base + vec2(sway * 0.3, -len * 0.62);
    let at = |s: f32| base * ((1.0 - s) * (1.0 - s)) + ctrl * (2.0 * (1.0 - s) * s) + tip * (s * s);
    let along = |s: f32| ((ctrl - base) * (1.0 - s) + (tip - ctrl) * s).normalized();
    let n = 14;
    for i in 0..n {
        let (s0, s1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        pen.line(&[at(s0), at(s1)], 3.8 - 1.6 * s0, vein);
    }
    // seed leaves wither once the plant has grown up
    let seedling = 1.0 - smoothstep(0.55, 0.9, grow);
    if seedling > 0.0 {
        for side in [-1.0f32, 1.0] {
            let a = 0.48 - 0.9 * wilt;
            let dir = vec2(side * a.cos(), -a.sin());
            let size = 6.8 * seedling;
            let shape = ellipse(at((3.2 / len).min(1.0)) + dir * size * 0.55, vec2(size * 0.58, size * 0.38), dir.y.atan2(dir.x));
            pen.fill(&shape, mix(rgb(0xA4E887), rgb(0xDCC770), dry));
            pen.outline(&shape, 1.4, vein);
        }
    }
    // plump kawaii leaves unfold up the stem
    for (i, (d, size)) in [(10.0f32, 16.0f32), (18.0, 15.5), (26.0, 14.5), (34.0, 13.0), (42.0, 11.5)].into_iter().enumerate() {
        if len < d + 0.5 {
            break;
        }
        let age = ((len - d) / 11.0).clamp(0.0, 1.0);
        let s = (d / len).min(1.0);
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let dir = rotate(along(s), side * ((0.25 + 0.75 * age) * 1.05 + 0.9 * wilt));
        leaf_shape(pen, at(s), dir, size * (0.25 + 0.75 * (1.0 - (1.0 - age) * (1.0 - age))), leaf, leaf_dark, vein);
    }
    // a plump bud swells near the goal and opens into a kawaii sakura blossom
    let bud = smoothstep(0.52, 0.8, grow);
    let open = if p.mood == Mood::Done { 1.0 } else { smoothstep(0.82, 1.0, grow) };
    let up = along(1.0);
    if open > 0.05 {
        flower(pen, tip + up * 2.5, open, dry);
    } else if bud > 0.0 {
        let shape = ellipse(tip + up * (1.2 + 3.2 * bud), vec2(1.4 + 4.0 * bud, 1.2 + 2.8 * bud), up.y.atan2(up.x));
        pen.fill(&shape, mix(rgb(0x8EDB7E), rgb(0xFFA2C4), bud * bud));
        pen.outline(&shape, 1.5, vein);
        for side in [-1.0f32, 1.0] {
            pen.fill(&[tip + rotate(up, side * 1.2) * 1.4, tip + rotate(up, side * 0.45) * (2.6 + 3.2 * bud), tip + up * 0.6], leaf_dark);
        }
    }

    // plump rounded ceramic pot
    let (clay, clay_low, edge) = (rgb(0xFFF5EA), rgb(0xEED0B4), rgb(0xB07855));
    let mut pot = vec![vec2(-23.5, -38.0), vec2(23.5, -38.0)];
    pot.extend(arc(vec2(14.5, -5.0), vec2(4.0, 4.0), 0.0, PI * 0.5));
    pot.extend(arc(vec2(-14.5, -5.0), vec2(4.0, 4.0), PI * 0.5, PI));
    pen.gradient(&pot, clay, clay_low);
    // glazed pastel-blue stripe and vertical ceramic highlight
    pen.fill(&[vec2(-22.5, -31.8), vec2(22.5, -31.8), vec2(21.8, -26.8), vec2(-21.8, -26.8)], rgb(0x88D0F4));
    pen.line(&[vec2(-17.8, -34.5), vec2(-15.0, -7.5)], 2.6, rgba(SHINE, 130));
    pen.outline(&pot, 2.5, edge);
    let rim = rounded_rect(vec2(-27.5, -46.0), vec2(27.5, -36.5), 4.5);
    pen.fill(&rim, rgb(0xFFF6EC));
    pen.line(&[vec2(-22.5, -43.0), vec2(-10.0, -43.0)], 2.0, rgba(SHINE, 175));
    pen.outline(&rim, 2.5, edge);
    face(pen, Face { c: vec2(0.0, -17.0), gap: 9.0, k: 0.86, cat_mouth: false }, p);
    Anchors { sweat: vec2(23.0, -52.0), zzz: vec2(24.0, -70.0), top: (tip.y - 10.0).min(-62.0), pour: vec2(0.0, -46.0), dry: true }
}

/// A plump kawaii leaf from `base` along `dir`, two-toned with glossy sheen and clear outline.
fn leaf_shape(pen: &Pen, base: Vec2, dir: Vec2, len: f32, light: Color32, dark: Color32, vein: Color32) {
    let n = vec2(-dir.y, dir.x);
    let k = 12;
    let edge = |s: f32, side: f32| base + dir * (len * s) + n * (side * len * 0.36 * (PI * s).sin().max(0.0).powf(0.72) * (1.0 - 0.2 * s));
    let one: Vec<Vec2> = (0..=k).map(|i| edge(i as f32 / k as f32, 1.0)).collect();
    let mut shape = one.clone();
    shape.extend((1..k).rev().map(|i| edge(i as f32 / k as f32, -1.0)));
    pen.fill(&shape, light);
    let mut half = one;
    half.extend((1..k).rev().map(|i| base + dir * (len * i as f32 / k as f32)));
    pen.fill(&half, dark.gamma_multiply(0.45));
    pen.line(&[base + dir * len * 0.22 - n * len * 0.14, base + dir * len * 0.56 - n * len * 0.14], 1.3, rgba(SHINE, 130));
    pen.outline(&shape, 1.5, vein);
    pen.line(&[base, base + dir * len * 0.85], 1.1, vein);
}

/// A long leaf of a water plant from `base`, leaning `lean` from upright and arching by `curl`
/// as it grows: a two-toned ribbon with its midrib (it need not be convex).
fn arched_leaf(pen: &Pen, base: Vec2, lean: f32, curl: f32, len: f32) {
    let (width, light, dark) = (2.3, rgb(0x6BC46F), rgb(0x2F7F3C));
    let n = 16;
    let mut spine = vec![base];
    let mut a = lean;
    for _ in 0..n {
        a += curl / n as f32;
        spine.push(spine[spine.len() - 1] + vec2(a.sin(), -a.cos()) * (len / n as f32));
    }
    let mut mesh = Mesh::default();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (i, &c) in spine.iter().enumerate() {
        let s = i as f32 / n as f32;
        let dir = (spine[(i + 1).min(n)] - spine[i.saturating_sub(1)]).normalized();
        let side = vec2(-dir.y, dir.x) * width * (PI * s).sin().max(0.0).powf(0.6) * (1.0 - 0.3 * s);
        let k = mesh.vertices.len() as u32;
        for (v, col) in [(c + side, light), (c, mix(light, dark, 0.5)), (c - side, dark)] {
            mesh.colored_vertex(pen.p(v), col);
        }
        if i > 0 {
            for j in 0..2 {
                mesh.add_triangle(k - 3 + j, k - 2 + j, k + j);
                mesh.add_triangle(k - 2 + j, k + 1 + j, k + j);
            }
        }
        left.push(c + side);
        right.push(c - side);
    }
    pen.painter.add(Shape::mesh(mesh));
    left.extend(right.into_iter().rev());
    pen.outline(&left, 1.0, dark);
    pen.line(&spine[..n - 1], 0.6, mix(light, dark, 0.7));
}

/// A plump kawaii 5-petal blossom, from a tight bud (`open` = 0) to full bloom (1).
fn flower(pen: &Pen, c: Vec2, open: f32, dry: f32) {
    let (petal, deep, edge) = (mix(rgb(0xFFBED4), rgb(0xE8C9A0), dry), mix(rgb(0xFF84B0), rgb(0xC9A27A), dry), mix(rgb(0xC8507A), rgb(0x9E7A56), dry));
    let len = 8.4 * (0.35 + 0.65 * open);
    for j in 0..5 {
        let a = j as f32 / 5.0 * TAU - PI / 2.0;
        let dir = vec2(a.cos(), a.sin());
        let shape = ellipse(c + dir * len * 0.56, vec2(len * 0.56, len * 0.36 * (0.65 + 0.35 * open)), a);
        pen.fill(&shape, petal);
        pen.fill(&ellipse(c + dir * len * 0.32, vec2(len * 0.28, len * 0.17), a), deep.gamma_multiply(0.55));
        pen.outline(&shape, 1.2, edge);
    }
    let cr = 3.2 * (0.6 + 0.4 * open);
    pen.fill(&ellipse(c, vec2(cr, cr), 0.0), SPARK);
    pen.outline(&ellipse(c, vec2(cr, cr), 0.0), 1.0, rgb(0xD98B26));
    pen.dot(c + vec2(-0.9, -0.9), cr * 0.3, rgba(SHINE, 210));
}

// ---------------------------------------------------------------- fishbowl

const BOWL_C: Vec2 = vec2(0.0, -44.0);
const BOWL_R: f32 = 42.0;
const SAND: f32 = -12.0;

/// The top of the sand: low ripples, never above `SAND`, where the goldfish stops.
fn sand_top(x: f32) -> f32 {
    SAND + 0.8 + 0.5 * (x * 0.23 + 0.8).sin() + 0.25 * (x * 0.61 + 2.0).sin()
}

/// The inside bottom of the bowl at `x`.
fn bowl_bottom(x: f32) -> f32 {
    BOWL_C.y + (BOWL_R * BOWL_R - x * x).max(0.0).sqrt()
}

/// Water in the bowl: always deep enough to swim in, up to the rim when the goal is met.
fn bowl_level(fill: f32) -> f32 {
    -35.0 - 39.0 * fill.clamp(0.0, 1.0)
}

/// The water the goldfish can swim in, for a given progress.
pub fn fish_tank(fill: f32) -> Tank {
    Tank { center: BOWL_C, radius: BOWL_R, floor: SAND, surface: bowl_level(fill) }
}

fn fishbowl(pen: &Pen, p: &Pose, water: &Water, f: &Fish) -> Anchors {
    let a = (36.0f32 / BOWL_R).asin();
    let bowl = arc(BOWL_C, vec2(BOWL_R, BOWL_R), -a, PI + a);
    pen.gradient(&bowl, rgba(0xF1FAFF, 85), rgba(0xDDF3FF, 110));
    let level = bowl_level(p.fill);
    wavy_water(pen, &bowl, level, water, rgba(0xB4EEFF, 220), rgba(0x56BAEE, 240), None, true);
    // sand: lighter on top, darker where the glass curves away, with grains in it
    let (light, low, side) = (rgb(0xF6E1B4), rgb(0xD9B47A), rgb(0xBF9A63));
    strips(
        pen,
        -BOWL_R,
        BOWL_R,
        56,
        |x| (sand_top(x) < bowl_bottom(x)).then_some((sand_top(x), bowl_bottom(x))),
        |x, y| mix(mix(light, low, (y - sand_top(x)) / 10.0), side, 0.4 * smoothstep(14.0, 30.0, x.abs())),
    );
    let crest: Vec<Vec2> = (0..=56).map(|i| -28.0 + i as f32).filter(|&x| sand_top(x) < bowl_bottom(x) - 0.6).map(|x| vec2(x, sand_top(x) + 0.3)).collect();
    pen.line(&crest, 0.7, rgba(0xFFF3D6, 200));
    for i in 0..48 {
        let x = -26.0 + ((i * 37) % 53) as f32 + (i % 3) as f32 * 0.3;
        let y = sand_top(x) + 1.0 + ((i * 17) % 10) as f32 * 0.9;
        if y < bowl_bottom(x) - 0.8 {
            pen.dot(vec2(x, y), 0.24 + (i % 3) as f32 * 0.1, if i % 3 == 0 { rgba(SHINE, 150) } else { rgba(0xA87D45, 120) });
        }
    }
    // gravel along the top, and two glass marbles
    for (x, rx, ry, c) in [
        (-24.0f32, 1.5f32, 1.0f32, 0xB9A68E),
        (-21.6, 1.0, 0.75, 0x8E8378),
        (-18.4, 1.8, 1.2, 0xD6C6A6),
        (-12.5, 1.2, 0.8, 0x9C8C7A),
        (-9.8, 0.9, 0.65, 0xC9B79A),
        (-4.2, 1.4, 0.95, 0x8A7F74),
        (-1.4, 1.0, 0.7, 0xD9CCB4),
        (4.2, 1.1, 0.8, 0xA79784),
        (17.2, 1.3, 0.9, 0xBDB0A0),
        (19.8, 0.9, 0.6, 0x8D8276),
        (23.6, 1.4, 0.9, 0xCDBEA4),
    ] {
        let at = vec2(x, sand_top(x) - ry * 0.4);
        pen.fill(&ellipse(at + vec2(0.4, ry * 0.7), vec2(rx, ry * 0.32), 0.0), rgba(0x7A5A30, 60));
        let stone = ellipse(at, vec2(rx, ry), 0.0);
        pen.fill(&stone, rgb(c));
        pen.fill(&clip(&stone, at.y + ry * 0.15, 0.0, true), rgba(0x3A2A18, 45));
        pen.dot(at + vec2(-rx * 0.35, -ry * 0.42), ry * 0.32, rgba(SHINE, 140));
    }
    for (x, r, c) in [(-15.5f32, 1.5f32, 0x7FCB8C), (13.8, 1.3, 0xA897F0)] {
        let at = vec2(x, sand_top(x) - r * 0.7);
        pen.fill(&ellipse(at + vec2(0.3, r * 0.75), vec2(r * 0.9, r * 0.28), 0.0), rgba(0x7A5A30, 50));
        pen.dot(at, r, rgba(c, 215));
        pen.dot(at + vec2(r * 0.2, r * 0.25), r * 0.55, rgba(SHINE, 60));
        pen.dot(at + vec2(-r * 0.38, -r * 0.4), r * 0.28, rgba(SHINE, 220));
    }
    // a stone half sunk in the sand, with a little moss
    let stone = vec2(9.0, sand_top(9.0) - 1.0);
    pen.fill(&ellipse(stone + vec2(0.8, 2.3), vec2(5.4, 0.8), 0.0), rgba(0x6B4E2A, 55));
    rock(pen, stone, vec2(5.2, 3.3));
    // the goldfish's shadow when it swims low
    let low = 1.0 - ((sand_top(f.pos.x) - f.pos.y - 6.0) / 22.0).clamp(0.0, 1.0);
    if low > 0.0 {
        pen.shadow(vec2(f.pos.x, sand_top(f.pos.x) + 0.6), vec2(7.0 + 5.0 * (1.0 - low), 1.3), (60.0 * low) as u8);
    }
    // plants that sway with the water and stay under it
    let stir = water.height(0.25) * 0.5;
    let room = |y: f32| (y - level - 4.0).max(0.0);
    let root = vec2(-19.5, sand_top(-19.5) + 0.4);
    for (i, (lean, len)) in [(-0.75f32, 15.0f32), (-0.4, 22.0), (-0.08, 26.0), (0.22, 23.0), (0.5, 18.0), (0.85, 13.0)].into_iter().enumerate() {
        let a = lean + ((p.drift * 1.3 + i as f32 * 1.1).sin() * 0.06 + stir * 0.02) * (0.6 + len / 20.0);
        let len = len.min(room(root.y) / a.cos().max(0.4));
        if len > 3.0 {
            arched_leaf(pen, root, a, lean * 0.9, len);
        }
    }
    let x0 = 21.0;
    let h = room(sand_top(x0)).min(26.0);
    let stem: Vec<Vec2> = (0..=14)
        .map(|i| {
            let t = i as f32 / 14.0;
            vec2(x0 + ((t * 5.0 + p.drift * 1.4 + 0.8).sin() * 2.0 + stir) * t, sand_top(x0) + 0.6 - t * h)
        })
        .collect();
    pen.line(&stem, 1.0, rgb(0x3F8F48));
    for (i, w) in stem.windows(2).enumerate().skip(1) {
        let dir = (w[1] - w[0]).normalized();
        let k = 1.0 - i as f32 / 16.0; // smaller leaves towards the top
        for side in [-1.0f32, 1.0] {
            let tip = w[0] + (vec2(-dir.y, dir.x) * side * 2.8 + dir * 2.2) * k;
            pen.line(&[w[0], (w[0] + tip) * 0.5 + dir * 0.4 * k, tip], 0.7, rgba(0x7CCB6E, 235));
        }
    }
    seagrass(pen, vec2(-5.0, sand_top(-5.0) + 0.5), 5, 6.5, level, p.drift);
    for (at, age) in f.bubbles() {
        let r = (0.8 + age * 0.12).min(1.6);
        let c = vec2(at.x + (age * 4.5).sin() * 0.9, at.y - BUBBLE_SPEED * age);
        if c.y > level + r + 0.6 {
            bubble(pen, c, r, 1.0);
        }
    }
    goldfish(pen, f, p);
    // glass with some thickness, juicy sheen and cohesive kawaii outline
    let r = BOWL_R;
    pen.line(&arc(BOWL_C, vec2(r - 2.4, r - 2.4), -a + 0.06, PI + a - 0.06), 1.6, rgba(SHINE, 165));
    pen.line(&bowl, 2.5, rgb(0x5AA9D6));
    pen.line(&arc(BOWL_C, vec2(r - 7.0, r - 7.0), PI * 0.6, PI * 0.92), 4.2, rgba(SHINE, 185));
    pen.line(&arc(BOWL_C, vec2(r - 7.0, r - 7.0), PI * 1.65, PI * 1.77), 3.2, rgba(SHINE, 155));
    let lip = (r * r - 36.0 * 36.0).sqrt();
    let rim = ellipse(vec2(0.0, -80.0), vec2(lip + 2.2, 4.4), 0.0);
    pen.fill(&rim, rgba(0xEFFAFF, 150));
    pen.fill(&ellipse(vec2(0.0, -80.3), vec2(lip - 1.5, 2.5), 0.0), rgba(0x98D8F5, 160));
    pen.outline(&rim, 2.4, rgb(0x5AA9D6));
    Anchors { sweat: vec2(33.0, -72.0), zzz: vec2(30.0, -78.0), top: -84.0, pour: vec2(0.0, level), dry: false }
}

/// A chubby kawaii goldfish matching the rest of the buddy family: round tangerine body, flowy
/// peach veil tail, rosy cheek and big expressive eyes that follow every mood.
fn goldfish(pen: &Pen, f: &Fish, p: &Pose) {
    let facing = f.facing();
    let sx = if facing.abs() < 0.22 { 0.22f32.copysign(facing) } else { facing };
    let tilt = f.pitch() * sx.signum();
    let tf = |v: Vec2| f.pos + rotate(vec2(v.x * sx, v.y), tilt);
    let m = |vs: &[Vec2]| -> Vec<Vec2> { vs.iter().map(|&v| tf(v)).collect() };
    let (body_top, body_low, belly, line) = (rgb(0xFFB85C), rgb(0xF46B24), rgba(0xFFF3DA, 200), rgb(0xB84A1A));
    let (fin_root, fin_tip, fin_edge) = (rgba(0xFF9442, 230), rgba(0xFFD5A6, 155), rgb(0xC95922));

    // flowy kawaii veil tail, beating smoothly behind the body
    let sweep = f.beat * f.tail.sin();
    let trail = f.beat * (f.tail - 1.0).sin();
    let len = 11.8 * (1.0 - 0.18 * sweep.abs());
    let root = -7.2;
    let bend = |x: f32, y: f32| {
        let s = (root - x) / len;
        vec2(x, y + 2.4 * trail * s.max(0.0).powf(1.5) + 0.8 * sweep * s)
    };
    let hub = vec2(root + 0.6, 0.0);
    let mut keys = vec![hub];
    for (s, y) in [(0.0f32, -2.2f32), (0.38, -4.8), (0.76, -6.9), (0.98, -7.2), (0.92, -5.2), (0.72, -2.4), (0.6, 0.0)] {
        keys.push(bend(root - len * s, y));
    }
    for (s, y) in [(0.72f32, 2.4f32), (0.92, 5.2), (0.98, 7.2), (0.76, 6.9), (0.38, 4.8), (0.0, 2.2)] {
        keys.push(bend(root - len * s, y));
    }
    let tail_shape = m(&spline(&keys, 3));
    fan(pen, tf(hub), &tail_shape, fin_root, fin_tip);
    pen.outline(&tail_shape, 1.2, fin_edge);

    // plump rounded dorsal and belly fins
    let ripple = 0.45 * trail;
    let dorsal = m(&capsule_drop(vec2(-3.2, -9.8 + ripple), 2.2, vec2(1.5, -5.2), 3.6));
    pen.fill(&dorsal, rgb(0xFFA354));
    pen.outline(&dorsal, 1.2, fin_edge);
    let pelvic = m(&ellipse(vec2(-1.8, 6.6 + ripple * 0.4), vec2(3.2, 1.9), -0.35));
    pen.fill(&pelvic, rgb(0xFFA75B));
    pen.outline(&pelvic, 1.1, fin_edge);

    // chubby round kawaii body
    let body = m(&ellipse(vec2(1.5, 0.0), vec2(9.6, 6.9), 0.0));
    pen.gradient(&body, body_top, body_low);
    pen.fill(&m(&ellipse(vec2(2.0, 3.6), vec2(7.2, 2.6), 0.04)), belly);
    // soft glossy top highlight along the rounded back
    pen.line(&m(&arc(vec2(1.5, 0.0), vec2(7.0, 4.8), PI * 1.16, PI * 1.66)), 1.5, rgba(SHINE, 155));
    pen.outline(&body, 1.7, line);

    // paddling cute little pectoral fin
    let a = 0.55 + 0.5 * f.fin.sin();
    let dir = vec2(-a.cos(), a.sin());
    let pectoral = m(&ellipse(vec2(3.4, 3.0) + dir * 2.1, vec2(2.8, 1.6), dir.y.atan2(dir.x)));
    pen.fill(&pectoral, rgb(0xFFB368));
    pen.outline(&pectoral, 1.1, fin_edge);

    // rosy cheek blush and big expressive kawaii eye
    let blush = match p.mood {
        Mood::Happy | Mood::Done => 145,
        Mood::Thirsty | Mood::Parched => 55,
        _ => 100,
    };
    pen.fill(&m(&ellipse(vec2(5.0, 2.2), vec2(2.1, 1.2), 0.0)), rgba(BLUSH, blush));
    let eye_at = tf(vec2(6.0, -1.2));
    let (eyes, _) = expression(p);
    eye(pen, eye_at, 0.48, eyes, p, -sx.signum());

    // cute expressive mouth (gulps round when feeding or gasping)
    let open = f.mouth();
    let mouth_at = tf(vec2(10.0, 1.3));
    if open > 0.05 {
        pen.fill(&ellipse(mouth_at, vec2(0.7 + 0.65 * open, 0.6 + 1.2 * open), 0.0), MOUTH);
    } else if matches!(p.mood, Mood::Thirsty | Mood::Parched) {
        pen.line(&m(&[vec2(10.6, 1.8), vec2(9.6, 1.3), vec2(8.8, 1.8)]), 0.85, line);
    } else {
        pen.line(&m(&[vec2(10.7, 1.0), vec2(9.8, 1.6), vec2(8.8, 1.3)]), 0.9, line);
    }
}

// ---------------------------------------------------------------- whale

/// The sea comes in from the shore and ends up well over the dune as you drink.
fn sea_level(fill: f32) -> f32 {
    -2.0 - 40.0 * fill.clamp(0.0, 1.0).powf(1.3)
}

/// The beach: a low dune with the whale on top.
fn dune(x: f32) -> f32 {
    -4.0 - 12.5 * (-(x / 28.0).powi(2)).exp()
}

/// Bottom of the beach, rounded at both ends.
fn beach_bottom(x: f32) -> f32 {
    let d = x.abs() - 42.0;
    if d > 0.0 { -(6.0 - (36.0 - d * d).max(0.0).sqrt()) } else { 0.0 }
}

fn whale(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let level = sea_level(p.fill);
    let basin = rounded_rect(vec2(-48.5, -56.0), vec2(48.5, 0.0), 6.0);
    let (sea, deep) = (rgb(0x8BE0FA), rgb(0x2884CE));
    // the open sea behind the beach: the water in front is see-through, so the sand shows under it
    wavy_water(pen, &basin, level, water, sea, deep, Some(p.drift + 2.2), false);
    let (sand, sand_low) = (rgb(0xFCE7B4), rgb(0xE2BA78));
    strips(
        pen,
        -48.0,
        48.0,
        64,
        |x| Some((dune(x), beach_bottom(x))),
        |x, y| mix(sand, sand_low, (y + 16.0) / 16.0).gamma_multiply(smoothstep(48.0, 41.0, x.abs())),
    );
    let crest: Vec<Vec2> = (0..=40)
        .map(|i| {
            let x = -47.5 + 95.0 * i as f32 / 40.0;
            vec2(x, dune(x))
        })
        .collect();
    pen.line(&crest, 1.1, rgb(0xFFF1CF));
    // the wet line the sea leaves on the sand
    strips(
        pen,
        -48.0,
        48.0,
        64,
        |x| (dune(x) < level).then(|| (dune(x).max(level - 2.8), level)),
        |_, y| rgba(0xB98D52, ((1.0 - (level - y) / 2.8) * 115.0) as u8),
    );
    for i in 0..32 {
        let x = -44.0 + ((i * 37) % 88) as f32 + (i % 3) as f32 * 0.3;
        let y = dune(x) + 1.2 + (-dune(x) - 1.8) * ((i * 13) % 10) as f32 / 10.0;
        pen.dot(vec2(x, y), 0.36 + (i % 3) as f32 * 0.14, if i % 4 == 0 { rgba(SHINE, 160) } else { rgba(0xBA8E52, 115) });
    }
    // what lives on the sea floor: smooth rocks, shells, a starfish and seagrass
    rock(pen, vec2(-22.0, dune(-22.0) - 1.0), vec2(4.0, 2.6));
    rock(pen, vec2(41.5, dune(41.5) - 0.6), vec2(2.6, 1.7));
    for (x, r) in [(-39.5f32, 0.9f32), (-38.2, 0.6), (-27.0, 1.1), (26.0, 1.0), (33.0, 0.7)] {
        pen.fill(&ellipse(vec2(x, dune(x) + 0.2), vec2(r * 1.4, r), 0.0), rgb(0xC2B9AC));
        pen.dot(vec2(x - r * 0.4, dune(x) - r * 0.3), r * 0.35, rgba(SHINE, 160));
    }
    shell(pen, vec2(-35.0, dune(-35.0) + 0.3), 1.05);
    shell(pen, vec2(-30.5, dune(-30.5) + 0.3), 0.65);
    shell(pen, vec2(45.0, dune(45.0) + 0.3), 0.6);
    snail(pen, vec2(29.5, dune(29.5) - 0.9), 1.65);
    starfish(pen, vec2(37.0, dune(37.0) + 0.6), 3.3);
    for (x, blades, tall) in [(-44.0f32, 4, 8.0f32), (-17.0, 3, 6.0), (34.5, 4, 7.5)] {
        seagrass(pen, vec2(x, dune(x) + 0.4), blades, tall, level, p.drift);
    }
    // light from the waves dancing on the sand under the sea
    for i in 0..14 {
        let x = -43.0 + i as f32 * 6.6 + (p.drift * 0.7 + i as f32 * 1.9).sin() * 1.6;
        let depth = dune(x) - level;
        if depth > 1.5 {
            let glint: Vec<Vec2> = (0..=5).map(|j| x - 2.0 + j as f32 * 0.8).map(|u| vec2(u, dune(u) + 1.1 + 0.45 * (u * 2.3 + p.drift * 2.0).sin())).collect();
            pen.line(&glint, 0.6, rgba(SHINE, (170.0 * (1.0 - smoothstep(4.0, 30.0, depth))) as u8));
        }
    }

    // stranded on the sand until the sea is deep enough to float it
    let rest = -15.6;
    let afloat = level + 10.5 + water.height(0.56) * 0.8;
    let bottom = afloat.min(rest);
    let lift = ((rest - afloat) / 5.0).clamp(0.0, 1.0);
    if lift < 1.0 {
        pen.shadow(vec2(3.0, -15.5), vec2(30.0, 3.4), (70.0 * (1.0 - lift)) as u8);
    }
    let roll = (water.height(0.75) - water.height(0.35)) * 0.012 * lift;
    let dry = (1.0 - lift)
        * match p.mood {
            Mood::Parched => 0.45,
            Mood::Thirsty => 0.25,
            _ => 0.0,
        };
    let pivot = vec2(4.0, -13.0);
    let tf = |v: Vec2| pivot + rotate(v - pivot, roll) + vec2(0.0, bottom);
    baby_whale(pen, p, &tf, lift, dry);
    // the sea in front, see-through: clear near the surface, bluer as it gets deep
    wavy_water(pen, &basin, level, water, sea.gamma_multiply(0.42), deep.gamma_multiply(0.82), Some(p.drift), true);
    let head = tf(vec2(24.0, -25.0));
    let shore = dune(-24.0);
    Anchors { sweat: head + vec2(7.0, -5.0), zzz: head + vec2(4.0, -12.0), top: bottom - 34.0, pour: vec2(-24.0, level.min(shore)), dry: shore < level }
}

/// Varadita, a chubby kawaii baby whale facing right, belly at y = 0, placed by `tf`.
fn baby_whale(pen: &Pen, p: &Pose, tf: &dyn Fn(Vec2) -> Vec2, lift: f32, dry: f32) {
    let m = |vs: &[Vec2]| -> Vec<Vec2> { vs.iter().map(|&v| tf(v)).collect() };
    let grey = rgb(0x9BB0C2);
    let (back, flank) = (mix(rgb(0x76BCEF), grey, dry), mix(rgb(0x4A8BC8), grey, dry));
    let pale = mix(rgb(0xF5FBFF), grey, dry * 0.5);
    let line = rgb(0x275482);
    let wag = (p.time * 9.0).sin() * (p.hop + p.wiggle + p.sip).min(1.0) * 0.26;
    let swim = lift * (p.drift * 2.1).sin() * 0.14;
    let fin_a = 0.16 + 0.45 * lift + wag * 0.45;

    // far-side pectoral flipper peeking under the chest for 3D depth
    let far_base = vec2(15.0, -3.4);
    let far_dir = vec2(-(fin_a + 0.14).cos(), (fin_a + 0.14).sin());
    let far_perp = vec2(-far_dir.y, far_dir.x);
    let far_flipper = spline(
        &[
            far_base - far_perp * 1.6,
            far_base + far_dir * 4.8 - far_perp * 2.4,
            far_base + far_dir * 9.4 + far_perp * 0.4,
            far_base + far_dir * 5.2 + far_perp * 2.1,
            far_base + far_perp * 1.5,
        ],
        3,
    );
    fan(pen, tf(far_base + far_dir * 4.4), &m(&far_flipper), mix(back, flank, 0.5), flank);
    pen.outline(&m(&far_flipper), 1.9, line);

    // sculpted sweeping tail flukes (using fan from each lobe's interior hub for clean concave curves)
    let pivot = vec2(-25.5, -12.0);
    let angle = swim + wag - (1.0 - lift) * 0.06;
    let rot_fluke = |v: Vec2| tf(pivot + rotate(v - pivot, angle));
    let upper_fluke = spline(
        &[pivot + vec2(0.0, -1.6), vec2(-29.5, -14.8), vec2(-35.5, -20.5), vec2(-41.2, -23.0), vec2(-40.2, -19.2), vec2(-35.0, -14.6), vec2(-31.2, -12.2)],
        3,
    );
    let upper_pts: Vec<Vec2> = upper_fluke.iter().map(|&v| rot_fluke(v)).collect();
    fan(pen, rot_fluke(vec2(-34.2, -16.5)), &upper_pts, back, mix(back, flank, 0.45));
    let upper_shine: Vec<Vec2> = [vec2(-29.5, -14.3), vec2(-34.8, -19.2), vec2(-39.6, -21.4)].into_iter().map(rot_fluke).collect();
    pen.line(&upper_shine, 1.5, rgba(SHINE, 130));
    pen.outline(&upper_pts, 2.1, line);

    let lower_fluke =
        spline(&[pivot + vec2(0.0, 1.4), vec2(-31.2, -11.8), vec2(-35.2, -8.5), vec2(-39.8, -3.8), vec2(-39.0, -1.2), vec2(-33.5, -4.6), vec2(-28.8, -9.2)], 3);
    let lower_pts: Vec<Vec2> = lower_fluke.iter().map(|&v| rot_fluke(v)).collect();
    fan(pen, rot_fluke(vec2(-33.8, -7.2)), &lower_pts, mix(back, flank, 0.25), flank);
    let lower_crease: Vec<Vec2> = [vec2(-30.5, -10.8), vec2(-35.0, -7.8), vec2(-38.0, -3.5)].into_iter().map(rot_fluke).collect();
    pen.line(&lower_crease, 1.1, rgba(0x275482, 85));
    pen.outline(&lower_pts, 2.1, line);

    // sculpted curved kawaii dorsal fin
    let dorsal = spline(&[vec2(-11.5, -23.2), vec2(-11.8, -28.6), vec2(-10.2, -33.2), vec2(-6.5, -31.5), vec2(-2.2, -26.8), vec2(-6.8, -24.8)], 3);
    fan(pen, tf(vec2(-8.2, -27.8)), &m(&dorsal), back, mix(back, flank, 0.4));
    pen.line(&m(&[vec2(-10.8, -25.2), vec2(-10.6, -29.8), vec2(-9.2, -31.8)]), 1.4, rgba(SHINE, 140));
    pen.outline(&m(&dorsal), 2.1, line);

    // chubby convex kawaii whale silhouette
    let shape = [
        vec2(34.0, -10.5),
        vec2(32.5, -18.0),
        vec2(26.0, -24.5),
        vec2(14.0, -27.8),
        vec2(0.0, -27.2),
        vec2(-13.0, -23.0),
        vec2(-23.0, -16.5),
        vec2(-26.5, -11.5),
        vec2(-22.0, -7.2),
        vec2(-10.0, -2.5),
        vec2(8.0, 0.0),
        vec2(24.5, -1.2),
        vec2(31.5, -5.0),
    ];
    let local = spline(&shape, 4);
    let body = m(&local);
    pen.gradient(&body, back, flank);

    // creamy sky belly and gentle grooves
    pen.fill(&m(&clip(&local, -5.5, -0.10, true)), pale);
    for k in 0..4 {
        let kf = k as f32;
        let groove: Vec<Vec2> = local[32..]
            .iter()
            .filter(|v| v.x > -2.0 + 2.5 * kf && v.x < 29.0 - 2.0 * kf)
            .map(|&v| v - vec2(0.0, 1.5 + 1.5 * kf))
            .filter(|v| v.y > -5.5 - v.x * 0.10 + 0.8)
            .collect();
        pen.line(&m(&groove), 0.75, rgba(0x8DC2E4, 155));
    }

    // juicy glossy highlight along the round forehead and back
    pen.line(&m(&[vec2(6.0, -24.4), vec2(15.5, -24.6), vec2(23.5, -21.8)]), 2.8, rgba(SHINE, 130));
    pen.dot(tf(vec2(27.5, -18.5)), 1.4, rgba(SHINE, 135));
    pen.outline(&body, 2.4, line);

    // rosy cheek blush, big sparkling kawaii eye and expressive smile
    let blush = match p.mood {
        Mood::Happy | Mood::Done => 145,
        Mood::Thirsty | Mood::Parched => 55,
        _ => 100,
    } + if p.sip > 0.0 { 55 } else { 0 };
    pen.fill(&m(&ellipse(vec2(16.2, -8.3), vec2(3.5, 2.1), 0.0)), rgba(BLUSH, blush));
    let (eyes, m_kind) = expression(p);
    eye(pen, tf(vec2(21.2, -12.8)), 0.68, eyes, p, -1.0);
    match m_kind {
        Mouth::O => pen.fill(&ellipse(tf(vec2(30.0, -8.8)), vec2(1.8, 2.2), 0.0), MOUTH),
        Mouth::Wavy | Mouth::Pant => {
            pen.line(&m(&[vec2(33.2, -8.6), vec2(29.8, -7.8), vec2(27.0, -8.8), vec2(24.6, -7.8)]), 1.4, line);
        }
        _ => {
            pen.line(&m(&[vec2(33.4, -9.2), vec2(29.2, -7.5), vec2(24.8, -8.5)]), 1.5, line);
        }
    }

    // sculpted near-side pectoral flipper: hanging in the water, resting on the sand
    let dir = vec2(-fin_a.cos(), fin_a.sin());
    let perp = vec2(-dir.y, dir.x);
    let shoulder = vec2(9.2, -6.5);
    pen.line(&m(&[shoulder - perp * 2.2, shoulder + perp * 2.5]), 1.6, rgba(0x275482, 65));
    let flipper = spline(
        &[
            shoulder - perp * 2.2,
            shoulder + dir * 5.2 - perp * 3.8,
            shoulder + dir * 11.4 - perp * 2.0,
            shoulder + dir * 12.6 + perp * 1.2,
            shoulder + dir * 7.6 + perp * 3.2,
            shoulder + perp * 2.2,
        ],
        3,
    );
    fan(pen, tf(shoulder + dir * 6.2), &m(&flipper), back, mix(back, flank, 0.35));
    pen.line(&m(&[shoulder + dir * 3.2 + perp * 1.9, shoulder + dir * 7.8 + perp * 2.1, shoulder + dir * 10.6 + perp * 0.9]), 1.5, mix(back, pale, 0.45));
    pen.line(&m(&[shoulder + dir * 3.0 - perp * 2.1, shoulder + dir * 8.4 - perp * 2.2]), 1.5, rgba(SHINE, 135));
    pen.outline(&m(&flipper), 2.0, line);
}

/// A scallop shell, `k` times the usual size.
fn shell(pen: &Pen, at: Vec2, k: f32) {
    let r = vec2(3.0, 2.6) * k;
    let mut fan = arc(at, r, PI, TAU);
    fan.push(at);
    pen.fill(&fan, rgb(0xF6C1B4));
    for j in 1..5 {
        let a = PI + j as f32 / 5.0 * PI;
        pen.line(&[at, at + vec2(a.cos() * r.x, a.sin() * r.y)], 0.35 * k.max(0.7), rgba(0xC98474, 200));
    }
    pen.outline(&fan, 0.4, rgb(0xC98474));
}

/// A sea snail's shell lying on its side: its whorls get smaller up to the tip, by the opening.
fn snail(pen: &Pen, at: Vec2, r: f32) {
    let (pale, band, edge) = (rgb(0xF4DDC6), rgb(0xD9A27C), rgb(0xA8714E));
    for k in (0..4).rev() {
        let kf = k as f32;
        let c = at + vec2(-0.62 * r * kf, -0.34 * r * kf);
        let rr = r * (1.0 - 0.21 * kf);
        let whorl = ellipse(c, vec2(rr, rr * 0.8), -0.45);
        pen.fill(&whorl, mix(pale, band, 0.15 + 0.12 * kf));
        pen.line(&arc(c + vec2(0.1 * rr, 0.0), vec2(rr * 0.75, rr * 0.55), PI * 0.15, PI * 0.85), 0.35, band);
        pen.outline(&whorl, 0.35, edge);
    }
    let mouth = ellipse(at + vec2(0.45 * r, 0.2 * r), vec2(0.5 * r, 0.4 * r), -0.3);
    pen.fill(&mouth, rgb(0xFFEDE2));
    pen.outline(&mouth, 0.35, edge);
}

/// A rock bedded in the sand, with weed growing on its top.
fn rock(pen: &Pen, at: Vec2, r: Vec2) {
    pen.fill(&clip(&ellipse(at, r, -0.1), at.y + r.y * 0.55, 0.0, false), rgb(0x928B80));
    for (dx, dy, k) in [(-0.4f32, -0.1f32, 0.16f32), (0.3, 0.2, 0.12), (0.5, -0.35, 0.1)] {
        pen.dot(at + vec2(dx * r.x, dy * r.y), k * r.y, rgba(0x4F4A43, 120));
    }
    pen.line(&arc(at, r * 0.7, PI * 1.12, PI * 1.5), 0.6, rgba(SHINE, 110));
    for i in 0..7 {
        let u = -0.7 + i as f32 * 0.22;
        let top = at + vec2(u * r.x, -r.y * (1.0 - u * u).sqrt() * 0.95);
        pen.dot(top, 0.5 + (i % 3) as f32 * 0.16, if i % 2 == 0 { rgb(0x5C8F45) } else { rgb(0x79AE57) });
    }
}

/// A tuft of seagrass: limp on dry sand, upright and swaying under the sea.
fn seagrass(pen: &Pen, base: Vec2, blades: usize, tall: f32, level: f32, time: f32) {
    let wet = smoothstep(0.0, 4.0, base.y - level);
    let side = base.x.signum(); // limp blades fall downhill
    let green = mix(rgb(0x8A8048), rgb(0x4E9A4C), wet);
    for j in 0..blades {
        let jf = j as f32;
        let spread = (jf - (blades - 1) as f32 / 2.0) * 0.34;
        let (dry_lean, wet_lean) = (spread * 0.5 + 1.0 * side, spread + 0.2 * (time * 1.3 + jf * 0.9 + base.x).sin());
        let (dry_curl, wet_curl) = (0.06 * side, 0.1 * (time * 1.1 + jf).sin());
        let mut a = dry_lean + (wet_lean - dry_lean) * wet;
        let curl = dry_curl + (wet_curl - dry_curl) * wet;
        let step = tall * (0.75 + 0.25 * ((j * 7) % 4) as f32 / 3.0) / 7.0;
        let mut blade = vec![base];
        for _ in 0..7 {
            a += curl;
            blade.push(blade[blade.len() - 1] + vec2(a.sin(), -a.cos()) * step);
        }
        pen.line(&blade, 1.2, green);
        pen.line(&blade, 0.4, rgba(0xB9E59B, (30.0 + 90.0 * wet) as u8));
    }
}

fn starfish(pen: &Pen, at: Vec2, r: f32) {
    for k in 0..5 {
        let a = -PI / 2.0 + k as f32 / 5.0 * TAU;
        let dir = vec2(a.cos(), a.sin() * 0.55);
        let side = vec2(-dir.y, dir.x).normalized() * 0.38 * r;
        pen.fill(&[at + side, at + dir * r, at - side], rgb(0xF2944F));
    }
    pen.dot(at, r * 0.42, rgb(0xF69C5E));
    pen.dot(at, r * 0.18, rgb(0xFFD09C));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_buddy_paints_for_every_mood_and_fill() {
        let ctx = eframe::egui::Context::default();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 200.0));
        let water = Water::default();
        let fish = Fish::default();
        let moods = [Mood::Asleep, Mood::Done, Mood::Happy, Mood::Fine, Mood::Thirsty, Mood::Parched];
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let painter = ui.painter();
            for style in Style::ALL {
                for mood in moods {
                    for fill in [0.0f32, 0.5, 1.0] {
                        let pose = Pose { sip: if fill == 0.5 { 0.2 } else { 0.0 }, ..Pose::still(mood, fill) };
                        let top = paint(painter, rect, Look::Builtin(style), &pose, &water, &fish);
                        assert!(top.is_finite(), "{style:?} {mood:?} {fill}");
                    }
                }
            }
        });
        out.textures_delta.clear();
    }
}
