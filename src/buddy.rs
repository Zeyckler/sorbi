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

const INK: Color32 = rgb(0x1B2F45);
const MOUTH: Color32 = rgb(0x6A2438);
const TONGUE: Color32 = rgb(0xFF8FA3);
const BLUSH: u32 = 0xFF7F9E;
const SPARK: Color32 = rgb(0xFFD45C);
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

/// Enough segments for a curve to look round at any size we draw (about one per 0.6 art units).
fn segments(radius: f32, span: f32) -> usize {
    ((radius * span.abs() / 0.6) as usize).clamp(8, 240)
}

fn ellipse(c: Vec2, r: Vec2, rot: f32) -> Vec<Vec2> {
    let n = segments(r.x.max(r.y), TAU).max(24);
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

/// Convex hull of a small circle on top of a bigger one: a drop.
fn drop_shape(top: Vec2, rt: f32, bottom: Vec2, rb: f32) -> Vec<Vec2> {
    let phi = ((rb - rt) / (bottom.y - top.y)).asin();
    let mut v = arc(top, vec2(rt, rt), phi - PI, -phi);
    v.extend(arc(bottom, vec2(rb, rb), -phi, PI + phi));
    v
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
fn wavy_water(pen: &Pen, container: &[Vec2], level: f32, water: &Water, top: Color32, bottom: Color32, swell: Option<f32>) {
    let (x0, x1) = container.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v.x), b.max(v.x)));
    let floor = container.iter().fold(f32::MIN, |a, v| a.max(v.y));
    let colour = |y: f32| mix(top, bottom, (y - level) / (floor - level).max(1.0));
    // the sea fades out at its sides instead of ending like a box
    let fade = |x: f32| if swell.is_some() { smoothstep(0.0, 9.0, (x - x0).min(x1 - x)) } else { 1.0 };
    let walls = horizontal_span(container, level);
    let cols = 96;
    // (x, surface, top and bottom of the container) for each column
    let columns: Vec<Option<(f32, f32, f32, f32)>> = (0..=cols)
        .map(|j| {
            let u = j as f32 / cols as f32;
            let x = x0 + (x1 - x0) * (0.003 + 0.994 * u);
            let (y_top, y_bottom) = vertical_span(container, x)?;
            let mut wave = level + water.height(u);
            match (swell, walls) {
                (Some(time), _) => wave += (x * 0.22 + time * 1.3).sin() * 0.9 + (x * 0.53 - time * 0.9).sin() * 0.4,
                (None, Some((l, r))) => wave -= (-(x - l).min(r - x).max(0.0) / 1.4).exp(), // it creeps up the glass
                _ => {}
            }
            Some((x, wave, y_top, y_bottom))
        })
        .collect();
    let (mut body, mut glow) = (Mesh::default(), Mesh::default());
    let mut lines: Vec<Vec<Pos2>> = vec![Vec::new()];
    let mut joined = false;
    for col in &columns {
        let Some((x, wave, y_top, y_bottom)) = *col else {
            joined = false;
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
        if wave > y_top && wave < y_bottom && k > 0.6 {
            if let Some(line) = lines.last_mut() {
                line.push(pen.p(vec2(x, wave)));
            }
        } else if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(Vec::new());
        }
    }
    pen.painter.add(Shape::mesh(body));
    pen.painter.add(Shape::mesh(glow));
    for line in lines.into_iter().filter(|l| l.len() > 1) {
        pen.painter.add(Shape::line(line, Stroke::new(1.5 * pen.s, rgba(SHINE, 165))));
    }
    // glints where the surface tilts towards the light, up on the left
    for w in columns.windows(3) {
        let (Some(a), Some(b), Some(c)) = (w[0], w[1], w[2]) else { continue };
        let shine = (-(c.1 - a.1) / (c.0 - a.0) * 2.5).clamp(0.0, 1.0);
        if shine > 0.15 && b.1 > b.2 && b.1 < b.3 {
            pen.line(&[vec2(a.0, a.1), vec2(c.0, c.1)], 1.7, rgba(SHINE, (shine * 230.0) as u8));
        }
    }
    for d in water.droplets() {
        let c = vec2(x0 + (x1 - x0) * d.u, level + d.y);
        if vertical_span(container, c.x).is_some_and(|(y_top, _)| c.y > y_top + d.r) {
            pen.fill(&ellipse(c, vec2(d.r, d.r * 1.15), 0.0), top);
            pen.dot(c + vec2(-0.35, -0.4) * d.r, d.r * 0.38, rgba(SHINE, 210));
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

/// Air bubbles: rise while the water moves, rest otherwise.
fn bubbles(pen: &Pen, spots: &[(f32, f32, f32)], level: f32, floor: f32, p: &Pose, water: &Water) {
    let rising = water.moving() || p.sip > 0.0;
    for (i, &(x, y, r)) in spots.iter().enumerate() {
        let y = if rising {
            let span = floor - level;
            floor - ((floor - y) + p.drift * (6.0 + i as f32 * 2.0)) % span.max(1.0)
        } else {
            y
        };
        if y > level + r + 1.0 && y < floor - r {
            let wobble = if rising { (p.drift * 5.0 + i as f32).sin() * 0.8 } else { 0.0 };
            bubble(pen, vec2(x + wobble, y), r);
        }
    }
}

/// An air bubble: a faint disc with a bright rim.
fn bubble(pen: &Pen, c: Vec2, r: f32) {
    let shape = ellipse(c, vec2(r, r), 0.0);
    pen.fill(&shape, rgba(SHINE, 65));
    pen.outline(&shape, 0.3 + r * 0.12, rgba(SHINE, 175));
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
            wavy_water(pen, &w.container, level, water, w.top, w.bottom, None);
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

/// `c`: point between the eyes; `gap`: half the distance between them; `k`: size.
struct Face {
    c: Vec2,
    gap: f32,
    k: f32,
}

fn eye(pen: &Pen, c: Vec2, k: f32, eyes: Eyes, p: &Pose, side: f32) {
    match eyes {
        Eyes::Happy => pen.line(&arc(c + vec2(0.0, 2.2 * k), vec2(4.0 * k, 3.8 * k), PI * 1.12, PI * 1.88), 2.1 * k, INK),
        Eyes::Shut => pen.line(&arc(c + vec2(0.0, -1.2 * k), vec2(4.0 * k, 3.0 * k), PI * 0.12, PI * 0.88), 2.1 * k, INK),
        Eyes::Open(lid) => {
            let c = c + p.look * 1.5 * k;
            let h = 5.8 * k * (1.0 - p.blink).max(0.1);
            let mut shape = ellipse(c, vec2(4.4 * k, h), 0.0);
            if lid > 0.0 {
                // sad lids: lower towards the outer corner
                let m = side * 0.3;
                shape = clip(&shape, c.y - h + 2.0 * h * lid - m * c.x, m, true);
            }
            pen.fill(&shape, INK);
            if h > 2.5 * k {
                if lid == 0.0 {
                    pen.dot(c + vec2(-1.5 * k, -2.0 * k * h / (5.8 * k)), 1.8 * k, Color32::WHITE);
                }
                pen.dot(c + vec2(1.5 * k, 1.8 * k), 0.9 * k, rgba(SHINE, 210));
            }
            if lid > 0.0 {
                let inner = c + vec2(-side * 2.6 * k, -9.0 * k);
                let outer = c + vec2(side * 3.6 * k, -7.0 * k + lid * 1.5 * k);
                pen.line(&[inner, outer], 1.6 * k, INK);
            }
        }
    }
}

fn mouth(pen: &Pen, c: Vec2, k: f32, m: Mouth) {
    match m {
        Mouth::Smile => pen.line(&arc(c + vec2(0.0, -2.4 * k), vec2(3.4 * k, 3.2 * k), 0.2 * PI, 0.8 * PI), 1.8 * k, INK),
        Mouth::Grin => {
            pen.fill(&arc(c + vec2(0.0, -1.2 * k), vec2(4.6 * k, 4.4 * k), 0.0, PI), MOUTH);
            pen.fill(&ellipse(c + vec2(0.0, 1.7 * k), vec2(2.5 * k, 1.4 * k), 0.0), TONGUE);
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
            pen.fill(&ellipse(c + vec2(0.0, 0.4 * k), vec2(3.0 * k, 3.3 * k), 0.0), MOUTH);
            pen.fill(&ellipse(c + vec2(0.0, 3.3 * k), vec2(2.2 * k, 2.6 * k), 0.0), TONGUE);
        }
        Mouth::O => pen.fill(&ellipse(c + vec2(0.0, 0.4 * k), vec2(2.0 * k, 2.4 * k), 0.0), MOUTH),
    }
}

fn face(pen: &Pen, f: Face, p: &Pose) {
    let (eyes, m) = expression(p);
    let blush = match p.mood {
        Mood::Happy | Mood::Done => 120,
        Mood::Thirsty | Mood::Parched => 45,
        _ => 85,
    } + if p.sip > 0.0 { 70 } else { 0 };
    for side in [-1.0, 1.0] {
        let c = f.c + vec2(side * f.gap, 0.0);
        pen.fill(&ellipse(c + vec2(side * 2.6 * f.k, 6.8 * f.k), vec2(3.8 * f.k, 2.3 * f.k), 0.0), rgba(BLUSH, blush));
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
    let body = drop_shape(vec2(0.0, -95.0), 5.5, vec2(0.0, -39.0), 36.0);
    pen.gradient(&body, rgb(0xF4FCFF), rgb(0xCFEFFC));
    let level = water_level(-5.0, -98.5, p);
    if p.fill > 0.0 {
        wavy_water(pen, &body, level, water, rgb(0x80D8FA), rgb(0x1B8BE0), None);
        bubbles(pen, &[(-14.0, -14.0, 2.0), (10.0, -22.0, 1.5), (16.0, -9.0, 2.4), (-4.0, -30.0, 1.3)], level, -4.0, p, water);
    }
    // glass: a soft inner rim and a crisp edge
    pen.outline(&scale_about(&body, vec2(0.0, -42.0), 0.93), 1.5, rgba(SHINE, 120));
    pen.outline(&body, 2.4, rgb(0x2A84CB));
    // shine along the upper left, and a glint
    pen.line(&arc(vec2(0.0, -39.0), vec2(28.5, 28.5), PI * 1.1, PI * 1.38), 3.8, rgba(SHINE, 205));
    pen.dot(vec2(-24.5, -33.0), 1.9, rgba(SHINE, 205));
    pen.line(&[vec2(-5.2, -80.0), vec2(-7.6, -76.0)], 2.4, rgba(SHINE, 170));
    face(pen, Face { c: vec2(0.0, -40.0), gap: 12.5, k: 1.0 }, p);
    Anchors { sweat: vec2(27.0, -68.0), zzz: vec2(24.0, -74.0), top: -100.0, pour: vec2(0.0, level), dry: false }
}

fn cat(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let (fur, fur_low, line, cream) = (rgb(0xFFD7A3), rgb(0xF5AC62), rgb(0xC77933), rgb(0xFFF4E4));
    let level = glass_of_water(pen, p, water);
    for side in [-1.0f32, 1.0] {
        let cx = -8.0 + side * 17.0;
        let ear = if side < 0.0 {
            [vec2(cx - 12.0, -47.0), vec2(cx - 6.0, -77.0), vec2(cx + 10.0, -59.0)]
        } else {
            [vec2(cx - 10.0, -59.0), vec2(cx + 6.0, -77.0), vec2(cx + 12.0, -47.0)]
        };
        pen.fill(&ear, fur);
        pen.outline(&ear, 2.2, line);
        let mid = (ear[0] + ear[1] + ear[2]) / 3.0;
        let inner: Vec<Vec2> = ear.iter().map(|&v| mid + (v - mid) * 0.5 + vec2(0.0, 2.0)).collect();
        pen.fill(&inner, rgb(0xFFB0B8));
    }
    let body = ellipse(vec2(-8.0, -31.0), vec2(33.0, 29.0), 0.0);
    pen.gradient(&body, fur, fur_low);
    pen.outline(&body, 2.2, line);
    for dx in [-6.0, 0.0, 6.0] {
        pen.line(&[vec2(-8.0 + dx, -59.0), vec2(-8.0 + dx * 0.8, -53.5)], 2.2, rgb(0xE59346));
    }
    pen.fill(&ellipse(vec2(-8.0, -22.0), vec2(19.0, 13.0), 0.0), cream);
    // tail curled around the front
    let wag = (p.time * 10.0).sin() * (p.hop + p.wiggle + p.sip).min(1.0) * 2.0;
    let tail = [vec2(18.0, -19.0), vec2(25.5 + wag, -12.0), vec2(23.0, -5.0), vec2(12.0, -3.0)];
    pen.line(&tail, 8.6, line);
    pen.line(&tail, 5.2, fur_low);
    for x in [-20.0, 4.0] {
        let paw = ellipse(vec2(x, -4.5), vec2(7.5, 4.5), 0.0);
        pen.fill(&paw, cream);
        pen.outline(&paw, 1.8, line);
    }
    for side in [-1.0, 1.0] {
        for dy in [-2.0, 2.0] {
            pen.line(&[vec2(-8.0 + side * 13.0, -28.0 + dy * 0.5), vec2(-8.0 + side * 27.0, -29.0 + dy * 1.6)], 1.1, rgba(0x1B2F45, 150));
        }
    }
    face(pen, Face { c: vec2(-8.0, -37.0), gap: 11.5, k: 0.95 }, p);
    pen.fill(&[vec2(-10.0, -32.6), vec2(-6.0, -32.6), vec2(-8.0, -30.4)], rgb(0xF07C93));
    Anchors { sweat: vec2(16.0, -62.0), zzz: vec2(26.0, -62.0), top: -76.0, pour: vec2(38.0, level), dry: false }
}

/// The glass of water next to Michi and Guagua: the progress. Returns the water's level.
fn glass_of_water(pen: &Pen, p: &Pose, water: &Water) -> f32 {
    let glass = [vec2(28.0, -44.0), vec2(48.0, -44.0), vec2(46.0, -2.0), vec2(30.0, -2.0)];
    pen.fill(&glass, rgba(0xEAF7FF, 80));
    let level = water_level(-4.0, -40.0, p);
    if p.fill > 0.0 {
        wavy_water(pen, &glass, level, water, rgba(0x86D9F9, 215), rgba(0x2E97E4, 235), None);
    }
    pen.outline(&glass, 1.8, rgb(0x76B8D8));
    pen.line(&[vec2(32.5, -38.0), vec2(33.5, -9.0)], 1.6, rgba(SHINE, 170));
    level
}

/// Guagua, a puppy sitting by its glass: a round head on a slim body, floppy ears, a patch over
/// one eye, a red collar with its tag, and a tail that wags when something happens and for as
/// long as the goal is met.
fn dog(pen: &Pen, p: &Pose, water: &Water) -> Anchors {
    let (fur, fur_low, line, cream) = (rgb(0xF3C995), rgb(0xDB9D5F), rgb(0x9A6233), rgb(0xFFF6E8));
    let (ear, ear_low) = (rgb(0xB0713F), rgb(0x83502A));
    let level = glass_of_water(pen, p, water);
    // the tail, behind the body: the stars of a goal met set it going too (they keep frames coming)
    let done = p.mood == Mood::Done;
    let joy = if done { 1.0 } else { (p.hop + p.wiggle + p.sip).min(1.0) };
    let wag = ((if done { p.drift } else { p.time }) * 13.0).sin() * joy;
    let (root, bend, tip) = (vec2(-20.0, -10.0), vec2(-38.0, -12.0), vec2(-35.0 + wag * 4.5, -34.0 + wag.abs()));
    let tail: Vec<Vec2> = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            root * (1.0 - t) * (1.0 - t) + bend * 2.0 * t * (1.0 - t) + tip * t * t
        })
        .collect();
    pen.line(&tail, 7.0, line);
    pen.line(&tail, 4.4, fur_low);
    pen.line(&tail[9..], 4.4, cream);
    // a slim body, narrow at the neck, with a pale chest and two front legs
    let body = drop_shape(vec2(-8.0, -36.0), 11.0, vec2(-8.0, -17.0), 16.0);
    pen.gradient(&body, fur, fur_low);
    pen.outline(&body, 2.2, line);
    pen.fill(&ellipse(vec2(-8.0, -24.0), vec2(8.5, 12.0), 0.0), cream);
    for x in [-13.0f32, -3.0] {
        let leg = rounded_rect(vec2(x - 3.6, -26.0), vec2(x + 3.6, -4.0), 3.6);
        pen.gradient(&leg, fur, fur_low);
        pen.outline(&leg, 1.8, line);
        let paw = ellipse(vec2(x, -4.2), vec2(5.6, 3.6), 0.0);
        pen.fill(&paw, cream);
        pen.outline(&paw, 1.8, line);
    }
    // the collar round the neck, half under the chin, and its tag
    let collar = arc(vec2(-8.0, -37.0), vec2(11.5, 6.5), PI * 0.1, PI * 0.9);
    pen.line(&collar, 4.0, rgb(0xB8322B));
    pen.line(&collar.iter().map(|&v| v - vec2(0.0, 0.5)).collect::<Vec<_>>(), 2.8, rgb(0xE04B3F));
    let tag = vec2(-8.0, -27.6);
    pen.fill(&ellipse(tag, vec2(2.4, 2.4), 0.0), rgb(0xFFC94A));
    pen.outline(&ellipse(tag, vec2(2.4, 2.4), 0.0), 0.6, rgb(0xB8851C));
    pen.dot(tag + vec2(-0.7, -0.7), 0.6, rgba(SHINE, 200));
    // the head: a patch over one eye and a pale muzzle
    let head = ellipse(vec2(-8.0, -50.0), vec2(20.0, 17.0), 0.0);
    pen.gradient(&head, fur, fur_low);
    pen.outline(&head, 2.2, line);
    pen.fill(&ellipse(vec2(3.0, -53.5), vec2(7.0, 6.2), -0.3), rgba(0xB0703E, 190));
    pen.fill(&ellipse(vec2(-8.0, -44.5), vec2(9.5, 6.5), 0.0), cream);
    // floppy ears: they fly up a little on a hop
    let flap = (p.hop * PI).sin() * 0.35;
    for side in [-1.0f32, 1.0] {
        let shape = ellipse(vec2(-8.0 + side * 20.5, -49.0), vec2(6.0, 12.0), -side * (0.45 + flap));
        pen.gradient(&shape, ear, ear_low);
        pen.outline(&shape, 2.0, line);
    }
    face(pen, Face { c: vec2(-8.0, -52.0), gap: 10.0, k: 0.85 }, p);
    // the nose, between the eyes and the mouth
    pen.fill(&ellipse(vec2(-8.0, -48.6), vec2(3.3, 2.3), 0.0), rgb(0x3B2A24));
    pen.dot(vec2(-9.0, -49.4), 0.8, rgba(SHINE, 200));
    Anchors { sweat: vec2(14.0, -68.0), zzz: vec2(20.0, -70.0), top: -70.0, pour: vec2(38.0, level), dry: false }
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
    let leaf = mix(rgb(0x79D466), rgb(0xD3BF62), dry);
    let leaf_dark = mix(rgb(0x3E9C4E), rgb(0xA28C42), dry);
    let vein = mix(rgb(0x2E7A3C), rgb(0x86733A), dry);

    // soil, darker as it gets watered
    let soil = ellipse(vec2(0.0, -45.2), vec2(23.0, 4.2), 0.0);
    pen.fill(&soil, mix(rgb(0xB08A68), rgb(0x553A2B), grow));
    for (x, r) in [(-12.0, 1.1), (9.0, 0.9), (15.0, 0.7)] {
        pen.dot(vec2(x, -46.0), r, rgba(0xD9C2A3, 160));
    }

    // the stem grows with every glass, and bends over when thirsty
    let base = vec2(0.0, -45.0);
    let len = 5.0 + 47.0 * grow.powf(0.85);
    let tip = base + vec2(sway * len / 50.0 + wilt * len * 0.42, -len * (1.0 - 0.3 * wilt));
    let ctrl = base + vec2(sway * 0.3, -len * 0.62);
    let at = |s: f32| base * ((1.0 - s) * (1.0 - s)) + ctrl * (2.0 * (1.0 - s) * s) + tip * (s * s);
    let along = |s: f32| ((ctrl - base) * (1.0 - s) + (tip - ctrl) * s).normalized();
    let n = 14;
    for i in 0..n {
        let (s0, s1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        pen.line(&[at(s0), at(s1)], 3.4 - 1.6 * s0, vein);
    }
    // the seed leaves wither once the plant has grown up
    let seedling = 1.0 - smoothstep(0.55, 0.9, grow);
    if seedling > 0.0 {
        for side in [-1.0f32, 1.0] {
            let a = 0.45 - 0.9 * wilt;
            let dir = vec2(side * a.cos(), -a.sin());
            let size = 6.0 * seedling;
            let shape = ellipse(at((3.0 / len).min(1.0)) + dir * size * 0.55, vec2(size * 0.55, size * 0.32), dir.y.atan2(dir.x));
            pen.fill(&shape, mix(rgb(0xA4E487), rgb(0xD8C46E), dry));
            pen.outline(&shape, 0.8, vein);
        }
    }
    // real leaves unfold one after another up the stem
    for (i, (d, size)) in [(10.0f32, 15.0f32), (18.0, 14.5), (26.0, 13.5), (34.0, 12.0), (42.0, 10.5)].into_iter().enumerate() {
        if len < d + 0.5 {
            break;
        }
        let age = ((len - d) / 11.0).clamp(0.0, 1.0);
        let s = (d / len).min(1.0);
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let dir = rotate(along(s), side * ((0.25 + 0.75 * age) * 1.05 + 0.9 * wilt));
        leaf_shape(pen, at(s), dir, size * (0.25 + 0.75 * (1.0 - (1.0 - age) * (1.0 - age))), leaf, leaf_dark, vein);
    }
    // a bud swells near the goal and opens into a flower when you get there
    let bud = smoothstep(0.52, 0.8, grow);
    let open = if p.mood == Mood::Done { 1.0 } else { smoothstep(0.82, 1.0, grow) };
    let up = along(1.0);
    if open > 0.05 {
        flower(pen, tip + up * 2.0, open, dry);
    } else if bud > 0.0 {
        let shape = ellipse(tip + up * (1.0 + 3.0 * bud), vec2(1.0 + 3.6 * bud, 0.8 + 2.3 * bud), up.y.atan2(up.x));
        pen.fill(&shape, mix(rgb(0x8EDB7E), rgb(0xFF9EC2), bud * bud));
        pen.outline(&shape, 1.0, vein);
        for side in [-1.0f32, 1.0] {
            pen.fill(&[tip + rotate(up, side * 1.2) * 1.2, tip + rotate(up, side * 0.45) * (2.5 + 3.0 * bud), tip + up * 0.6], leaf_dark);
        }
    }

    let (clay, clay_low, edge) = (rgb(0xFFF3E6), rgb(0xF1D8BF), rgb(0xC39876));
    let pot = [vec2(-23.0, -37.0), vec2(23.0, -37.0), vec2(18.0, -1.0), vec2(-18.0, -1.0)];
    pen.gradient(&pot, clay, clay_low);
    pen.outline(&pot, 2.0, edge);
    pen.fill(&[vec2(-22.2, -31.0), vec2(22.2, -31.0), vec2(21.6, -26.5), vec2(-21.6, -26.5)], rgb(0x8FCDEB));
    let rim = rounded_rect(vec2(-27.0, -44.5), vec2(27.0, -35.5), 3.0);
    pen.gradient(&rim, rgb(0xFFF8F0), rgb(0xF6E3CE));
    pen.outline(&rim, 2.0, edge);
    face(pen, Face { c: vec2(0.0, -16.5), gap: 8.5, k: 0.8 }, p);
    Anchors { sweat: vec2(22.0, -52.0), zzz: vec2(24.0, -70.0), top: (tip.y - 8.0).min(-60.0), pour: vec2(0.0, -46.0), dry: true }
}

/// A leaf from `base` along `dir`, two-toned, with its midrib.
fn leaf_shape(pen: &Pen, base: Vec2, dir: Vec2, len: f32, light: Color32, dark: Color32, vein: Color32) {
    let n = vec2(-dir.y, dir.x);
    let k = 12;
    let edge = |s: f32, side: f32| base + dir * (len * s) + n * (side * len * 0.3 * (PI * s).sin().max(0.0).powf(0.75) * (1.0 - 0.25 * s));
    let one: Vec<Vec2> = (0..=k).map(|i| edge(i as f32 / k as f32, 1.0)).collect();
    let mut shape = one.clone();
    shape.extend((1..k).rev().map(|i| edge(i as f32 / k as f32, -1.0)));
    pen.fill(&shape, light);
    let mut half = one;
    half.extend((1..k).rev().map(|i| base + dir * (len * i as f32 / k as f32)));
    pen.fill(&half, dark.gamma_multiply(0.5));
    pen.outline(&shape, 0.8, vein);
    pen.line(&[base, base + dir * len * 0.9], 0.8, vein);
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
    pen.outline(&left, 0.6, dark);
    pen.line(&spine[..n - 1], 0.5, mix(light, dark, 0.7));
}

/// A flower facing you, from a tight bud (`open` = 0) to full bloom (1).
fn flower(pen: &Pen, c: Vec2, open: f32, dry: f32) {
    let (petal, deep) = (mix(rgb(0xFFC0D6), rgb(0xE8C9A0), dry), mix(rgb(0xFF7FAE), rgb(0xC9A27A), dry));
    let len = 7.5 * (0.35 + 0.65 * open);
    for j in 0..6 {
        let a = j as f32 / 6.0 * TAU - PI / 2.0 + 0.26;
        let dir = vec2(a.cos(), a.sin());
        let shape = ellipse(c + dir * len * 0.55, vec2(len * 0.55, len * 0.26 * (0.6 + 0.4 * open)), a);
        pen.fill(&shape, petal);
        pen.fill(&ellipse(c + dir * len * 0.3, vec2(len * 0.28, len * 0.13), a), deep.gamma_multiply(0.6));
        pen.outline(&shape, 0.6, deep);
    }
    pen.dot(c, 2.8 * (0.6 + 0.4 * open), SPARK);
    for j in 0..5 {
        let a = j as f32 / 5.0 * TAU;
        pen.dot(c + vec2(a.cos(), a.sin()) * 1.4, 0.45, rgb(0xE8962E));
    }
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
    wavy_water(pen, &bowl, level, water, rgba(0xB4EBFC, 215), rgba(0x5FBDEE, 235), None);
    // sand: lighter on top, darker where the glass curves away, with grains in it
    let (light, low, side) = (rgb(0xF6E1B4), rgb(0xD9B47A), rgb(0xBF9A63));
    strips(
        pen,
        -BOWL_R,
        BOWL_R,
        96,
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
            bubble(pen, c, r);
        }
    }
    goldfish(pen, f, p);
    // glass with some thickness and two shines
    let r = BOWL_R;
    pen.line(&arc(BOWL_C, vec2(r - 2.3, r - 2.3), -a + 0.06, PI + a - 0.06), 1.3, rgba(SHINE, 150));
    pen.line(&bowl, 2.4, rgb(0x76B6DB));
    pen.line(&arc(BOWL_C, vec2(r - 7.0, r - 7.0), PI * 0.6, PI * 0.92), 4.0, rgba(SHINE, 170));
    pen.line(&arc(BOWL_C, vec2(r - 7.0, r - 7.0), PI * 1.66, PI * 1.76), 3.0, rgba(SHINE, 140));
    let lip = (r * r - 36.0 * 36.0).sqrt();
    let rim = ellipse(vec2(0.0, -80.0), vec2(lip + 2.2, 4.2), 0.0);
    pen.fill(&rim, rgba(0xEAF8FF, 130));
    pen.fill(&ellipse(vec2(0.0, -80.3), vec2(lip - 1.5, 2.4), 0.0), rgba(0x9ED6F0, 150));
    pen.outline(&rim, 2.2, rgb(0x76B6DB));
    Anchors { sweat: vec2(33.0, -72.0), zzz: vec2(30.0, -78.0), top: -84.0, pour: vec2(0.0, level), dry: false }
}

/// A goldfish seen from the side. It beats its veil tail (the tips trail behind each beat and look
/// shorter as they sweep), turns edge-on halfway through a turn, paddles with its little fins and
/// gulps.
fn goldfish(pen: &Pen, f: &Fish, p: &Pose) {
    let facing = f.facing();
    let sx = if facing.abs() < 0.22 { 0.22f32.copysign(facing) } else { facing };
    let tilt = f.pitch() * sx.signum();
    let tf = |v: Vec2| f.pos + rotate(vec2(v.x * sx, v.y), tilt);
    let m = |vs: &[Vec2]| -> Vec<Vec2> { vs.iter().map(|&v| tf(v)).collect() };
    let (fin_root, fin_tip, fin_edge, ray) = (rgba(0xF06A22, 215), rgba(0xFFB878, 95), rgba(0xFFE6CC, 190), rgba(0xD95A16, 120));

    // the tail: a forked veil, gauzy towards its edge; the tips trail behind each beat
    let sweep = f.beat * f.tail.sin();
    let trail = f.beat * (f.tail - 1.0).sin();
    let len = 12.5 * (1.0 - 0.2 * sweep.abs());
    let root = -10.4;
    let bend = |x: f32, y: f32| {
        let s = (root - x) / len;
        vec2(x, y + 2.6 * trail * s.max(0.0).powf(1.5) + 0.8 * sweep * s)
    };
    let hub = vec2(root + 0.4, 0.0);
    let mut keys = vec![hub];
    for (s, y) in [(0.0f32, -1.7f32), (0.35, -4.2), (0.72, -6.6), (0.98, -7.9), (0.93, -6.4), (0.74, -3.0), (0.62, 0.0)] {
        keys.push(bend(root - len * s, y));
    }
    for (s, y) in [(0.74f32, 3.0f32), (0.93, 6.4), (0.98, 7.9), (0.72, 6.6), (0.35, 4.2), (0.0, 1.7)] {
        keys.push(bend(root - len * s, y));
    }
    // a fin: a fan from its root through `keys`, with rays towards `rays` and a light edge
    let fin = |hub: Vec2, keys: &[Vec2], rays: &[Vec2]| {
        let shape = m(&spline(keys, 4));
        fan(pen, tf(hub), &shape, fin_root, fin_tip);
        for &e in rays {
            pen.line(&m(&[hub + (e - hub) * 0.15, hub + (e - hub) * 0.9]), 0.35, ray);
        }
        pen.outline(&shape, 0.5, fin_edge);
    };
    fin(hub, &keys, &keys[2..13]);
    // fins behind the body: dorsal, pelvic and anal
    let ripple = 0.5 * trail;
    for (root, edge) in [
        (vec2(0.0, -4.6), [vec2(5.2, -4.8), vec2(3.4, -9.0), vec2(-0.8, -11.4 + ripple), vec2(-4.4, -8.6 + ripple), vec2(-5.6, -4.6)]),
        (vec2(-1.2, 4.4), [vec2(1.4, 4.5), vec2(-0.6, 8.0), vec2(-3.8, 9.4 + ripple), vec2(-4.0, 7.0), vec2(-3.0, 4.2)]),
        (vec2(-7.0, 3.0), [vec2(-5.0, 3.2), vec2(-6.6, 6.0), vec2(-9.6, 7.4 + ripple), vec2(-9.8, 5.0), vec2(-8.8, 2.4)]),
    ] {
        fin(root, &[root, edge[0], edge[1], edge[2], edge[3], edge[4]], &edge[1..4]);
    }
    // the body: rounded head, tapering to the tail
    let profile = |s: f32| if s < 0.32 { (1.0 - ((0.32 - s) / 0.32).powi(2)).max(0.0).sqrt() } else { 1.0 - ((s - 0.32) / 0.68).powf(1.7) * 0.84 };
    let back = |x: f32| -6.3 * profile((12.0 - x) / 23.0);
    let belly = |x: f32| {
        let s = (12.0 - x) / 23.0;
        5.6 * profile(s) + 0.5 * (PI * s).sin()
    };
    let steps = 22;
    let mut body: Vec<Vec2> = (0..=steps).map(|i| 12.0 - 23.0 * i as f32 / steps as f32).map(|x| vec2(x, belly(x))).collect();
    body.extend((1..steps).rev().map(|i| 12.0 - 23.0 * i as f32 / steps as f32).map(|x| vec2(x, back(x))));
    let outline = m(&body);
    pen.gradient(&outline, rgb(0xE5531A), rgb(0xFFC67E));
    // a pale belly, a darker back, and a wet sheen along the top
    pen.fill(&m(&ellipse(vec2(0.5, 3.4), vec2(9.0, 1.9), 0.04)), rgba(0xFFF0D6, 130));
    pen.fill(&m(&ellipse(vec2(-1.0, -4.2), vec2(9.0, 1.4), -0.03)), rgba(0xC2410F, 75));
    // scales: staggered rows of little arcs, clear of the head and the edges
    for row in -3i32..=3 {
        for col in 0..9 {
            let x = 5.2 - col as f32 * 1.9 - if row % 2 == 0 { 0.0 } else { 0.95 };
            let y = row as f32 * 1.45;
            if y > back(x) + 1.3 && y < belly(x) - 1.2 {
                let scale = m(&arc(vec2(x, y), vec2(1.05, 1.2), PI * 0.62, PI * 1.38));
                pen.line(&scale, 0.4, rgba(0xFFE6B8, 95));
                pen.line(&scale.iter().map(|&v| v + vec2(0.25 * sx, 0.1)).collect::<Vec<_>>(), 0.3, rgba(0xB8430F, 45));
            }
        }
    }
    let lateral: Vec<Vec2> = (0..12).map(|i| 7.0 - i as f32 * 1.35).map(|x| vec2(x, -0.8 + 0.25 * (x * 0.4).sin())).collect();
    for &d in &lateral {
        pen.dot(tf(d), 0.17, rgba(0xB8481A, 110));
    }
    let sheen: Vec<Vec2> = (0..=10).map(|i| 9.0 - i as f32 * 1.3).map(|x| vec2(x, back(x) + 1.2)).collect();
    pen.line(&m(&sheen), 0.8, rgba(SHINE, 85));
    // the gill cover, with a soft shadow behind it
    pen.line(&m(&arc(vec2(9.0, 0.4), vec2(3.8, 4.6), PI * 0.64, PI * 1.36)), 1.2, rgba(0xC0400F, 55));
    pen.line(&m(&arc(vec2(9.6, 0.4), vec2(3.8, 4.6), PI * 0.62, PI * 1.38)), 0.7, rgba(0xB84A18, 150));
    pen.outline(&outline, 0.7, rgba(0xC0501E, 150));
    // pectoral fin, paddling
    let a = 0.55 + 0.5 * f.fin.sin();
    let dir = vec2(-a.cos(), a.sin());
    let pectoral = m(&ellipse(vec2(5.2, 2.8) + dir * 2.4, vec2(2.6, 1.15), dir.y.atan2(dir.x)));
    pen.fill(&pectoral, rgba(0xFFA052, 190));
    for k in [-0.5f32, 0.5] {
        pen.line(&m(&[vec2(5.2, 2.8) + dir * 0.6, vec2(5.2, 2.8) + dir * 4.4 + vec2(-dir.y, dir.x) * k]), 0.3, ray);
    }
    pen.outline(&pectoral, 0.5, fin_edge);
    // eye, nostril, mouth
    let eye = tf(vec2(8.4, -1.5));
    pen.dot(eye, 2.15, rgb(0xC9601E));
    pen.dot(eye, 1.9, rgb(0xF5D27F));
    pen.dot(eye, 1.3, rgb(0x1C110A));
    pen.dot(eye + vec2(-0.45, -0.5), 0.5, Color32::WHITE);
    pen.dot(eye + vec2(0.5, 0.45), 0.22, rgba(SHINE, 180));
    if p.mood == Mood::Asleep {
        let lid = clip(&ellipse(eye, vec2(2.2, 2.2), 0.0), eye.y + 0.2, 0.0, false);
        pen.fill(&lid, rgb(0xF07A2E));
        pen.line(&[eye + vec2(-2.1, 0.2), eye + vec2(2.1, 0.2)], 0.5, rgba(0x8C3A12, 200));
    }
    pen.dot(tf(vec2(10.7, -2.5)), 0.3, rgba(0x7A2E0C, 200));
    let open = f.mouth();
    if open > 0.05 {
        pen.fill(&ellipse(tf(vec2(11.6, 0.9)), vec2(0.45 + 0.5 * open, 0.35 + 1.1 * open), 0.0), rgb(0x5A1E0E));
    } else {
        pen.line(&m(&[vec2(12.0, 0.7), vec2(10.9, 1.2)]), 0.5, rgb(0x8C3A12));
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
    let (sea, deep) = (rgb(0x93DBF7), rgb(0x2B83CC));
    // the open sea behind the beach: the water in front is see-through, so the sand shows under it
    wavy_water(pen, &basin, level, water, sea, deep, Some(p.drift));
    let (sand, sand_low) = (rgb(0xF6E0AE), rgb(0xDDB574));
    strips(
        pen,
        -48.0,
        48.0,
        120,
        |x| Some((dune(x), beach_bottom(x))),
        |x, y| mix(sand, sand_low, (y + 16.0) / 16.0).gamma_multiply(smoothstep(48.0, 41.0, x.abs())),
    );
    let crest: Vec<Vec2> = (0..=64)
        .map(|i| {
            let x = -47.5 + 95.0 * i as f32 / 64.0;
            vec2(x, dune(x))
        })
        .collect();
    pen.line(&crest, 0.9, rgb(0xFBEBC4));
    // layers in the sand, following the slope
    for (x, d) in [(-41.0f32, 2.2f32), (-33.0, 3.6), (-24.0, 2.0), (-16.0, 4.4), (17.0, 3.0), (25.0, 4.6), (33.0, 2.4), (41.0, 3.4)] {
        let layer: Vec<Vec2> = (0..=10).map(|i| x - 3.5 + 0.7 * i as f32).map(|u| vec2(u, dune(u) + d + 0.25 * (u * 1.7).sin())).collect();
        pen.line(&layer, 0.5, rgba(0xC09A60, 90));
        pen.line(&layer.iter().map(|&v| v - vec2(0.0, 0.45)).collect::<Vec<_>>(), 0.35, rgba(0xFFF5DC, 110));
    }
    // the wet line the sea leaves on the sand
    strips(
        pen,
        -48.0,
        48.0,
        120,
        |x| (dune(x) < level).then(|| (dune(x).max(level - 2.8), level)),
        |_, y| rgba(0xB48A52, ((1.0 - (level - y) / 2.8) * 120.0) as u8),
    );
    for i in 0..44 {
        let x = -45.0 + ((i * 37) % 90) as f32 + (i % 3) as f32 * 0.3;
        let y = dune(x) + 1.0 + (-dune(x) - 1.5) * ((i * 13) % 10) as f32 / 10.0;
        pen.dot(vec2(x, y), 0.32 + (i % 3) as f32 * 0.12, if i % 4 == 0 { rgba(SHINE, 150) } else { rgba(0xB7894E, 130) });
    }
    // what lives on the sea floor: rocks, shells, a starfish and seagrass
    rock(pen, vec2(-22.0, dune(-22.0) - 1.0), vec2(4.0, 2.6));
    rock(pen, vec2(41.5, dune(41.5) - 0.6), vec2(2.6, 1.7));
    for (x, r) in [(-39.5f32, 0.9f32), (-38.2, 0.6), (-27.0, 1.1), (26.0, 1.0), (33.0, 0.7)] {
        pen.fill(&ellipse(vec2(x, dune(x) + 0.2), vec2(r * 1.4, r), 0.0), rgb(0xB9B2A6));
        pen.dot(vec2(x - r * 0.4, dune(x) - r * 0.3), r * 0.35, rgba(SHINE, 150));
    }
    shell(pen, vec2(-35.0, dune(-35.0) + 0.3), 1.0);
    shell(pen, vec2(-30.5, dune(-30.5) + 0.3), 0.6);
    shell(pen, vec2(45.0, dune(45.0) + 0.3), 0.55);
    snail(pen, vec2(29.5, dune(29.5) - 0.9), 1.6);
    starfish(pen, vec2(37.0, dune(37.0) + 0.6), 3.0);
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
    let rest = -15.9;
    let afloat = level + 9.5 + water.height(0.56) * 0.8;
    let bottom = afloat.min(rest);
    let lift = ((rest - afloat) / 5.0).clamp(0.0, 1.0);
    if lift < 1.0 {
        pen.shadow(vec2(3.0, -15.7), vec2(31.0, 3.2), (75.0 * (1.0 - lift)) as u8);
    }
    let roll = (water.height(0.75) - water.height(0.35)) * 0.012 * lift;
    let dry = (1.0 - lift)
        * match p.mood {
            Mood::Parched => 0.45,
            Mood::Thirsty => 0.25,
            _ => 0.0,
        };
    let pivot = vec2(4.0, -11.0);
    let tf = |v: Vec2| pivot + rotate(v - pivot, roll) + vec2(0.0, bottom);
    humpback(pen, p, &tf, lift, dry);
    // the sea in front, see-through: clear near the surface, bluer as it gets deep
    wavy_water(pen, &basin, level, water, sea.gamma_multiply(0.42), deep.gamma_multiply(0.82), Some(p.drift));
    let head = tf(vec2(24.0, -21.0));
    let shore = dune(-24.0);
    Anchors { sweat: head + vec2(6.0, -7.0), zzz: head + vec2(3.0, -13.0), top: bottom - 30.0, pour: vec2(-24.0, level.min(shore)), dry: shore < level }
}

/// A humpback whale facing right, belly at y = 0, placed by `tf`.
fn humpback(pen: &Pen, p: &Pose, tf: &dyn Fn(Vec2) -> Vec2, lift: f32, dry: f32) {
    let m = |vs: &[Vec2]| -> Vec<Vec2> { vs.iter().map(|&v| tf(v)).collect() };
    let grey = rgb(0x8E9AA4);
    let (back, flank) = (mix(rgb(0x3D5E7E), grey, dry), mix(rgb(0x8FAAC2), grey, dry));
    let (pale, pale_low) = (mix(rgb(0xE8EEF3), grey, dry * 0.6), mix(rgb(0xC2D2DF), grey, dry * 0.6));
    let line = rgb(0x22405B);
    let wag = (p.time * 9.0).sin() * (p.hop + p.wiggle + p.sip).min(1.0) * 0.25;
    let swim = lift * (p.drift * 2.1).sin() * 0.14;

    // flukes: they rock up and down as it swims and droop on the sand
    let pivot = vec2(-30.5, -11.0);
    let angle = swim + wag - (1.0 - lift) * 0.06;
    for lobe in [
        [vec2(-30.0, -12.6), vec2(-36.0, -15.8), vec2(-46.0, -19.6), vec2(-41.6, -13.0), vec2(-32.0, -11.2)],
        [vec2(-32.0, -11.0), vec2(-41.6, -10.6), vec2(-46.5, -5.0), vec2(-37.0, -7.4), vec2(-30.0, -9.6)],
    ] {
        let pts: Vec<Vec2> = lobe.iter().map(|&v| tf(pivot + rotate(v - pivot, angle))).collect();
        pen.gradient(&pts, back, flank);
        pen.outline(&pts, 1.2, line);
    }
    let dorsal = m(&[vec2(-15.5, -17.0), vec2(-11.8, -22.8), vec2(-4.5, -20.0)]);
    pen.fill(&dorsal, back);
    pen.outline(&dorsal, 1.2, line);

    let shape = [
        vec2(40.0, -9.0),
        vec2(34.0, -4.5),
        vec2(26.0, -1.2),
        vec2(16.0, 0.0),
        vec2(4.0, 0.3),
        vec2(-8.0, -0.8),
        vec2(-18.0, -4.0),
        vec2(-26.0, -7.2),
        vec2(-31.0, -9.6),
        vec2(-31.0, -12.4),
        vec2(-24.0, -15.0),
        vec2(-12.0, -19.0),
        vec2(0.0, -21.4),
        vec2(12.0, -22.2),
        vec2(22.0, -20.8),
        vec2(30.0, -17.2),
        vec2(36.0, -13.0),
    ];
    let local = spline(&shape, 8);
    let body = m(&local);
    pen.gradient(&body, back, flank);
    // the pale throat and its grooves
    pen.gradient(&m(&clip(&local, -2.0, -1.0 / 6.0, true)), pale, pale_low);
    for k in 0..5 {
        let kf = k as f32;
        let groove: Vec<Vec2> = local[..64]
            .iter()
            .filter(|v| v.x > -4.0 + 2.0 * kf && v.x < 33.0 - 1.5 * kf)
            .map(|&v| v - vec2(0.0, 1.3 + 1.25 * kf))
            .filter(|v| v.y > -2.0 - v.x / 6.0 + 0.4)
            .collect();
        pen.line(&m(&groove), 0.5, rgba(0x86A0B6, 150));
    }
    // weathered skin: darker blotches and the pale scars of a long life at sea
    for (x, y, rx, ry) in
        [(-6.0f32, -15.0f32, 2.4f32, 1.1f32), (3.5, -17.6, 1.7, 0.8), (-14.0, -12.0, 1.5, 0.7), (9.5, -15.4, 1.2, 0.6), (-19.5, -9.6, 1.0, 0.5)]
    {
        pen.fill(&m(&ellipse(vec2(x, y), vec2(rx, ry), -0.12)), mix(back, line, 0.45).gamma_multiply(0.35));
    }
    for scar in [
        [vec2(-2.5, -17.4), vec2(0.5, -18.4), vec2(3.0, -18.9)],
        [vec2(-11.0, -14.4), vec2(-8.6, -15.4), vec2(-6.4, -16.0)],
        [vec2(10.0, -19.4), vec2(12.4, -19.9), vec2(14.6, -19.8)],
    ] {
        pen.line(&m(&scar), 0.45, rgba(0xE4EDF3, 120).gamma_multiply(1.0 - dry * 0.5));
    }
    let ridge: Vec<Vec2> = local[72..].iter().filter(|v| v.x > -18.0 && v.x < 30.0).map(|&v| v + vec2(0.0, 1.8)).collect();
    pen.line(&m(&ridge), 1.6, rgba(SHINE, 55));
    // mouth, eye and brow
    let worried = matches!(p.mood, Mood::Thirsty | Mood::Parched);
    let corner = if worried { -6.0 } else { -7.8 };
    pen.line(&m(&[vec2(39.4, -8.5), vec2(33.0, -6.8), vec2(26.0, -6.0), vec2(21.0, -6.3), vec2(19.0, corner)]), 0.9, line);
    let eye = tf(vec2(17.4, -9.4));
    match expression(p).0 {
        Eyes::Open(lid) => {
            pen.fill(&ellipse(eye, vec2(1.9, 1.55), 0.0), rgb(0x16222E));
            pen.dot(eye + vec2(-0.55, -0.55), 0.55, Color32::WHITE);
            if lid > 0.02 {
                let cover = clip(&ellipse(eye, vec2(1.8, 1.5), 0.0), eye.y - 1.5 + 3.0 * lid, 0.0, false);
                pen.fill(&cover, mix(back, flank, 0.5));
            }
        }
        Eyes::Happy => pen.line(&arc(eye + vec2(0.0, 0.7), vec2(1.6, 1.3), PI * 1.1, PI * 1.9), 0.8, line),
        Eyes::Shut => pen.line(&arc(eye + vec2(0.0, -0.6), vec2(1.6, 1.1), PI * 0.15, PI * 0.85), 0.8, line),
    }
    let brow = if worried { [vec2(15.2, -10.9), vec2(19.6, -12.3)] } else { [vec2(15.4, -11.8), vec2(19.4, -12.0)] };
    pen.line(&m(&brow), 0.6, rgba(0x22405B, 140));
    // knobs on the head, barnacles on the chin, the blowhole
    for (x, y) in [(24.5, -19.4), (28.5, -17.6), (32.0, -15.4), (35.0, -12.8), (37.4, -10.4), (36.0, -6.6), (31.5, -4.3)] {
        pen.dot(tf(vec2(x, y)), 0.7, mix(back, line, 0.5));
        pen.dot(tf(vec2(x - 0.25, y - 0.25)), 0.28, rgba(SHINE, 90));
    }
    let barnacle = |at: Vec2, r: f32| {
        let blob = ellipse(at, vec2(r * 1.2, r), 0.3);
        pen.fill(&blob, rgb(0xD9E0E5));
        pen.outline(&blob, 0.35, rgba(0x7D8E9C, 170));
    };
    for (x, y, r) in [(29.0f32, -3.0f32, 1.0f32), (24.0, -1.6, 0.75), (33.5, -5.0, 0.6), (35.6, -7.4, 0.5), (21.4, -1.0, 0.5), (26.6, -2.4, 0.45)] {
        barnacle(tf(vec2(x, y)), r);
    }
    for dx in [0.0, 1.5] {
        pen.line(&m(&[vec2(12.6 + dx, -22.4), vec2(13.2 + dx, -21.6)]), 0.6, line);
    }
    pen.outline(&body, 1.4, line);
    // the long pectoral fin: hanging in the water, flat on the sand
    let a = 0.14 + 0.5 * lift + wag * 0.5;
    let dir = vec2(-a.cos(), a.sin());
    let normal = vec2(-dir.y, dir.x);
    let up = if normal.y < 0.0 { normal } else { -normal };
    let (shoulder, rot) = (vec2(13.5, -4.8), dir.y.atan2(dir.x));
    let fin = m(&ellipse(shoulder + dir * 12.5, vec2(12.8, 2.4), rot));
    pen.fill(&fin, pale);
    pen.fill(&m(&ellipse(shoulder + dir * 12.0 + up * 1.1, vec2(11.8, 1.1), rot)), back);
    for s in [-7.0f32, -2.0, 3.0, 8.0] {
        pen.dot(tf(shoulder + dir * (12.5 + s) - up * 2.0), 0.55, pale_low);
    }
    pen.outline(&fin, 1.0, line);
    for s in [9.0f32, 10.6] {
        barnacle(tf(shoulder + dir * (12.5 + s) + up * 0.6), 0.46);
    }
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
    pen.gradient(&clip(&ellipse(at, r, -0.1), at.y + r.y * 0.55, 0.0, false), rgb(0xA8A196), rgb(0x6F695F));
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
    pen.dot(at, r * 0.42, rgb(0xF2944F));
    pen.dot(at, r * 0.16, rgb(0xFFC48A));
}
