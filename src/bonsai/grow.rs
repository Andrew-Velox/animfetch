//! A bonsai in single pixels: a trunk drawn along a designed curve (each
//! classic style has its own), branches that carry flat pads of foliage, and a
//! mossy rock on grassy ground.
//!
//! A port of `bonsai.ts` from Nozomi (github.com/Andrew-Velox/nozomi, MIT),
//! kept close to it on purpose: the random numbers are drawn in the same order,
//! so a seed grows the same tree in both, and a change made there can be
//! carried over line for line.

pub mod maple;

use std::f64::consts::PI;

use super::{Form, Leaves};
use super::grid::{Grid, Kind, Tone, hex, mix};
use super::noise::{Rng, noise2};

type Point = [f64; 2];

const BARK: [Tone; 4] = [hex(0x271a13), hex(0x46321f), hex(0x6d4d36), hex(0x977655)];
/// Bleached deadwood.
const DEAD: [Tone; 3] = [hex(0x8d7e6d), hex(0xb5a791), hex(0xd9cdb7)];

/// Stone for the rock the tree grows from, darkest to lightest.
type Stone = [Tone; 5];
const GREY: Stone = [hex(0x2f2f36), hex(0x4a4a53), hex(0x6c6c76), hex(0x92929c), hex(0xb9b9c1)];
const SAND: Stone = [hex(0x3f352c), hex(0x64533f), hex(0x8a7458), hex(0xb09a78), hex(0xd3bf9e)];
const DARK: Stone = [hex(0x1b1d23), hex(0x2f323b), hex(0x474b58), hex(0x626877), hex(0x848b9b)];

pub const GRASS: [Tone; 5] = [hex(0x244a2e), hex(0x33653a), hex(0x4a8a45), hex(0x6fae56), hex(0x9ad06f)];
const EARTH: Tone = hex(0x1f1712);
const FLOWERS: [Tone; 4] = [hex(0xffffff), hex(0xffe27a), hex(0xffb7d5), hex(0xc9b8ff)];

/// Eight leaf tones, 0 lightest to 7 deepest.
pub type Ramp = [Tone; 8];

/// The tones of these leaves, as Nozomi mixes them.
pub fn leaf_ramp(leaves: Leaves) -> Ramp {
    let [light, mid, deep] = leaves.anchors().map(hex);
    std::array::from_fn(|i| {
        let t = i as f64 / 7.0;
        if t < 0.5 {
            mix(light, mid, t / 0.5)
        } else {
            mix(mid, deep, (t - 0.5) / 0.5)
        }
    })
}

/// Unlike `f64::clamp` this takes bounds that have crossed, which a very small
/// picture produces.
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    if v < a {
        a
    } else if v > b {
        b
    } else {
        v
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn smooth(t: f64) -> f64 {
    let c = clamp(t, 0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

/// Halves go up, as `Math.round` takes them.
fn round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// A tone picked from a table by a fractional index.
fn pick(table: &[Tone], i: f64) -> Tone {
    table[clamp(i, 0.0, (table.len() - 1) as f64) as usize]
}

/// The point of `pts` at the (rounded) index `i`.
fn nth(pts: &[Point], i: f64) -> Point {
    pts[clamp(round(i), 0.0, (pts.len() - 1) as f64) as usize]
}

/// The point a share `u` of the way along.
fn along(pts: &[Point], u: f64) -> Point {
    nth(pts, u * (pts.len() - 1) as f64)
}

/// A uniform Catmull-Rom curve through the points, sampled `n + 1` times.
fn spline(pts: &[Point], n: usize) -> Vec<Point> {
    let mut p = Vec::with_capacity(pts.len() + 2);
    p.push(pts[0]);
    p.extend_from_slice(pts);
    p.push(pts[pts.len() - 1]);
    let segs = pts.len() - 1;
    let cr = |a: f64, b: f64, c: f64, d: f64, t: f64| {
        0.5 * (2.0 * b
            + (-a + c) * t
            + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
            + (-a + 3.0 * b - 3.0 * c + d) * t * t * t)
    };
    (0..=n)
        .map(|i| {
            let f = (i as f64 / n as f64) * segs as f64;
            let s = (f.floor() as usize).min(segs - 1);
            let t = f - s as f64;
            let [p0, p1, p2, p3] = [p[s], p[s + 1], p[s + 2], p[s + 3]];
            [
                cr(p0[0], p1[0], p2[0], p3[0], t),
                cr(p0[1], p1[1], p2[1], p3[1], t),
            ]
        })
        .collect()
}

fn quad(a: Point, q: Point, b: Point, n: usize) -> Vec<Point> {
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let u = 1.0 - t;
            [
                u * u * a[0] + 2.0 * u * t * q[0] + t * t * b[0],
                u * u * a[1] + 2.0 * u * t * q[1] + t * t * b[1],
            ]
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Roots {
    n: usize,
    thick: f64,
    /// How far they arch up off the rock.
    lift: f64,
}

/// What the tree grows from: a rock on grassy ground.
struct Setting {
    rock: Stone,
    /// Height of the rock, as a share of the whole picture.
    h: f64,
    /// Width of the rock, in rock heights.
    w: f64,
    /// 2 is a dome, higher is flat on top with steep sides.
    round: f64,
    /// How much of the picture the tree itself may use (a cascade falls down
    /// the rock).
    height: f64,
    /// How far the rock moves the other way from a leaning tree.
    pull: f64,
    /// How far the trunk leaves the middle of the rock, in rock widths.
    root: f64,
    roots: Option<Roots>,
}

/// The trunk and its branches.
#[derive(Clone, Copy)]
struct Limb {
    /// The trunk's path as (sideways, up) in tree heights from the roots.
    path: &'static [Point],
    branches: usize,
    /// First and last branch, as a share of the trunk's length.
    t0: f64,
    t1: f64,
    /// The longest branch, in tree heights.
    reach: f64,
    /// Thickness at the base, in tree heights.
    trunk: f64,
    /// How much thinner the top is, 0 to 1.
    taper: f64,
    /// Size of the foliage pads.
    pad: f64,
    /// Size of the top pad.
    apex: f64,
    /// How far the low branches sag at the tip.
    droop: f64,
    /// A strip of bleached deadwood down the trunk.
    shari: bool,
    /// Plait this share of the trunk into rope.
    twist: Option<f64>,
    /// Extra pads packed in beside each branch's own.
    fill: bool,
    /// How high a branch tip rises, at the lowest and highest branch.
    elev: (f64, f64),
    /// Every branch goes the way the tree leans.
    one_side: bool,
    /// How fast the branches get shorter going up, 0 to 1.
    cone: f64,
    /// A narrow, upright top pad.
    pointed: bool,
}

const LIMB: Limb = Limb {
    path: &[],
    branches: 0,
    t0: 0.0,
    t1: 0.0,
    reach: 0.0,
    trunk: 0.0,
    taper: 0.0,
    pad: 1.0,
    apex: 1.0,
    droop: 0.0,
    shari: false,
    twist: None,
    fill: false,
    elev: (-0.12, 0.34),
    one_side: false,
    cone: 0.74,
    pointed: false,
};

const fn rock(rock: Stone, h: f64, w: f64, round: f64) -> Setting {
    Setting {
        rock,
        h,
        w,
        round,
        height: 1.0,
        pull: 0.0,
        root: 0.0,
        roots: None,
    }
}

fn setting(form: Form) -> Setting {
    match form {
        Form::Moyogi => rock(GREY, 0.16, 3.4, 2.8),
        Form::Chokkan => rock(SAND, 0.17, 3.0, 2.6),
        Form::Shakan => Setting {
            pull: 0.13,
            root: 0.1,
            ..rock(DARK, 0.16, 3.2, 2.6)
        },
        Form::Fukinagashi => Setting {
            pull: 0.15,
            root: 0.12,
            ..rock(SAND, 0.15, 3.4, 2.4)
        },
        Form::Sokan => rock(GREY, 0.15, 4.0, 3.0),
        Form::Hokidachi => rock(DARK, 0.16, 2.9, 2.2),
        Form::Ishitsuki => Setting {
            pull: 0.06,
            root: 0.2,
            ..rock(GREY, 0.15, 4.6, 4.2)
        },
        Form::Nejikan => Setting {
            pull: 0.08,
            root: -0.12,
            roots: Some(Roots {
                n: 10,
                thick: 1.6,
                lift: 0.5,
            }),
            ..rock(DARK, 0.14, 3.8, 2.8)
        },
        Form::Hankengai => Setting {
            height: 0.82,
            pull: 0.28,
            root: -0.3,
            roots: Some(Roots {
                n: 9,
                thick: 1.5,
                lift: 0.7,
            }),
            ..rock(SAND, 0.2, 3.2, 2.8)
        },
        Form::Kengai => Setting {
            height: 0.78,
            pull: 0.2,
            root: -0.32,
            ..rock(DARK, 0.2, 2.3, 3.2)
        },
        Form::Bunjin => rock(GREY, 0.13, 3.0, 2.6),
    }
}

/// The styles built as a trunk with branches up it. The rest are shaped by
/// hand below.
fn limb(form: Form) -> Option<Limb> {
    Some(match form {
        // informal upright: the classic S-shaped trunk
        Form::Moyogi => Limb {
            path: &[[0.0, 0.0], [0.1, 0.18], [-0.07, 0.42], [0.08, 0.68], [-0.01, 0.98]],
            branches: 6,
            t0: 0.3,
            t1: 0.82,
            reach: 0.34,
            trunk: 0.036,
            taper: 0.8,
            droop: 0.14,
            shari: true,
            ..LIMB
        },
        // formal upright: straight, with branches in even tiers, like a pine
        Form::Chokkan => Limb {
            path: &[[0.0, 0.0], [0.004, 0.33], [-0.004, 0.66], [0.003, 0.99]],
            branches: 9,
            t0: 0.2,
            t1: 0.86,
            reach: 0.31,
            trunk: 0.048,
            taper: 0.86,
            pad: 1.08,
            apex: 0.9,
            droop: 0.1,
            fill: true,
            cone: 0.86,
            pointed: true,
            elev: (-0.1, 0.3),
            ..LIMB
        },
        // slanting: leans hard to one side
        Form::Shakan => Limb {
            path: &[[0.0, 0.0], [0.05, 0.27], [0.15, 0.53], [0.27, 0.77], [0.38, 0.95]],
            branches: 7,
            t0: 0.25,
            t1: 0.88,
            reach: 0.34,
            trunk: 0.042,
            taper: 0.8,
            pad: 1.1,
            apex: 1.05,
            droop: 0.13,
            shari: true,
            fill: true,
            ..LIMB
        },
        // windswept: every branch streams the same way, as if from a gale
        Form::Fukinagashi => Limb {
            path: &[
                [0.0, 0.0],
                [0.04, 0.2],
                [-0.02, 0.4],
                [0.06, 0.62],
                [0.16, 0.8],
                [0.27, 0.9],
            ],
            branches: 7,
            t0: 0.36,
            t1: 0.95,
            reach: 0.34,
            trunk: 0.044,
            taper: 0.8,
            pad: 0.82,
            apex: 0.85,
            shari: true,
            one_side: true,
            elev: (0.0, 0.12),
            cone: 0.15,
            ..LIMB
        },
        // twin trunk: this is the taller of the two
        Form::Sokan => Limb {
            path: &[[0.0, 0.0], [0.04, 0.22], [-0.02, 0.5], [0.05, 0.76], [0.01, 0.98]],
            branches: 6,
            t0: 0.32,
            t1: 0.84,
            reach: 0.3,
            trunk: 0.036,
            taper: 0.8,
            droop: 0.12,
            shari: true,
            fill: true,
            ..LIMB
        },
        // spiral: a thick trunk twisted like rope
        Form::Nejikan => Limb {
            path: &[
                [0.0, 0.0],
                [0.08, 0.13],
                [-0.05, 0.28],
                [0.15, 0.43],
                [0.04, 0.58],
                [0.2, 0.72],
                [0.15, 0.86],
                [0.24, 0.97],
            ],
            branches: 8,
            t0: 0.34,
            t1: 0.9,
            reach: 0.34,
            trunk: 0.07,
            taper: 0.62,
            pad: 1.05,
            apex: 1.05,
            droop: 0.12,
            fill: true,
            twist: Some(1.0),
            elev: (-0.06, 0.3),
            ..LIMB
        },
        // literati: tall, thin and bare
        Form::Bunjin => Limb {
            path: &[[0.0, 0.0], [-0.06, 0.22], [0.05, 0.46], [-0.07, 0.72], [0.02, 0.98]],
            branches: 5,
            t0: 0.46,
            t1: 0.9,
            reach: 0.25,
            trunk: 0.027,
            taper: 0.7,
            pad: 0.95,
            apex: 1.15,
            droop: 0.06,
            ..LIMB
        },
        Form::Hokidachi | Form::Ishitsuki | Form::Hankengai | Form::Kengai => return None,
    })
}

#[derive(Clone, Copy)]
struct Pad {
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
}

/// A strip of deadwood: where it starts and ends along the stroke, and its side.
#[derive(Clone, Copy)]
struct Shari {
    from: f64,
    to: f64,
    side: f64,
}

#[derive(Clone, Copy, Default)]
struct Brush {
    /// Bark runs along the limb: down a trunk, across a branch.
    vertical: bool,
    shari: Option<Shari>,
    /// 0 smooth, 1 deeply furrowed.
    rough: f64,
    /// The foot of a trunk stays on top of the rock.
    clip_base: bool,
    /// Moss on the upper, lit side of the wood.
    moss: f64,
    /// Only along the first part of the stroke.
    moss_until: Option<f64>,
}

const ACROSS: Brush = Brush {
    vertical: false,
    shari: None,
    rough: 0.0,
    clip_base: false,
    moss: 0.0,
    moss_until: None,
};

const UPRIGHT: Brush = Brush {
    vertical: true,
    ..ACROSS
};

/// The wild invention given to one trunk.
#[derive(Clone, Copy)]
struct Wobble {
    swing: f64,
    amp: f64,
    freq: f64,
    phase: f64,
}

/// A plait of strands.
#[derive(Clone, Copy)]
struct Rope {
    strands: usize,
    rate: f64,
    amp: f64,
}

/// One trunk with its branches.
struct Trunk {
    ctrl: Vec<Point>,
    limb: Limb,
    tree_h: f64,
    radius: f64,
    lean: f64,
    main: bool,
    skip_trunk: bool,
    twist: f64,
}

/// A trunk's thickness: `base` at the foot, flaring there, thinning upward.
#[derive(Clone, Copy)]
struct Girth {
    base: f64,
    taper: f64,
    power: f64,
    flare: f64,
    decay: f64,
    least: f64,
}

impl Girth {
    fn at(self, u: f64) -> f64 {
        let thin = 1.0 - self.taper * u.powf(self.power);
        let flare = 1.0 + self.flare * (-u * self.decay).exp();
        (self.base * thin * flare).max(self.least)
    }
}

/// What a tree leaves behind once grown.
pub struct Tree {
    /// The ground, the rock and the wood: what stands still.
    pub base: Grid,
    /// The pads of leaves, on their own layer so they can sway.
    pub foliage: Grid,
    /// Blades of grass and flowers, which sway too.
    pub grass: Grid,
    /// Where leaves can fall from.
    pub sources: Vec<(i32, i32)>,
    /// The row fallen leaves come to rest on.
    pub ground_row: i32,
}

struct Grower<'r> {
    rng: &'r mut Rng,
    base: Grid,
    foliage: Grid,
    grass: Grid,
    /// The thickest limb painted on each pixel, so a twig never crosses a trunk.
    radii: Vec<f32>,
    /// The top edge of the main rock, so roots can follow it.
    rock_top: Vec<Option<f64>>,
    pads: Vec<Pad>,
    /// Set for a tree whose crown is one dome rather than separate tiers.
    dome: Option<Crown>,
    seed: f64,
    /// Which way the tree leans, or the cascade falls.
    dir: f64,
    form: Form,
    wild: bool,
    ground_top: f64,
    foot_row: f64,
    /// Where the trunk leaves the rock.
    origin: Point,
    roots: Roots,
    wobble: Wobble,
    rope: Rope,
    /// The leaf colours.
    ramp: Ramp,
    /// Clumps with torn edges and loose leaves about them, as a maple's are.
    ragged: bool,
}

/// Grow a tree of this form on a `w` by `h` pixel picture. `wild` invents the
/// trunk's whole path afresh, with its own bends, coils and twist.
pub fn grow(
    w: usize,
    h: usize,
    form: Form,
    wild: bool,
    ramp: Ramp,
    rng: &mut Rng,
) -> Tree {
    let set = setting(form);
    let (wf, hf) = (w as f64, h as f64);
    let seed = rng.next() * 500.0;
    let dir = if rng.next() < 0.5 { -1.0 } else { 1.0 };

    // ---- the ground and the rock: sizes
    let ground_h = clamp(round(hf * 0.1), 7.0, 20.0);
    let ground_top = hf - ground_h; // the first row of the grass
    let foot_row = ground_top + 2.0; // the row the rock stands on, sunk a little
    let avail = foot_row - round(hf * 0.04).max(3.0);
    let total_h = avail.min(wf);
    let base_h = round(total_h * set.h).max(6.0);
    let base_w = round(base_h * set.w).min(round(wf * 0.7));
    let tree_h = if set.height < 1.0 {
        total_h * set.height
    } else {
        total_h - base_h
    };
    // A leaning tree or a cascade pulls the picture to one side: the rock moves
    // the other way, so the whole thing stays centred.
    let rock_x = wf / 2.0 - dir * tree_h * set.pull;
    let origin = [rock_x + dir * base_w * set.root, foot_row - base_h + 1.0];

    let mut g = Grower {
        rng,
        ramp,
        ragged: false,
        base: Grid::new(w, h),
        foliage: Grid::new(w, h),
        grass: Grid::new(w, h),
        radii: vec![0.0; w * h],
        rock_top: vec![None; w],
        pads: Vec::new(),
        dome: None,
        seed,
        dir,
        form,
        wild,
        ground_top,
        foot_row,
        origin,
        roots: Roots {
            n: 0,
            thick: 0.0,
            lift: 0.0,
        },
        wobble: Wobble {
            swing: 1.0,
            amp: 0.0,
            freq: 0.0,
            phase: 0.0,
        },
        rope: Rope {
            strands: 3,
            rate: 0.0,
            amp: 0.0,
        },
    };

    g.ground(ground_h);
    g.rocks(&set, rock_x, base_w, base_h);
    g.shape_roots(set.roots);
    g.shape_wobble();

    let limb = limb(form);
    match (form, limb) {
        (Form::Sokan, Some(limb)) => g.twin(limb, tree_h, base_w),
        (Form::Hokidachi, _) => g.broom(tree_h),
        (Form::Ishitsuki, _) => g.on_stone(tree_h, base_w, rock_x),
        (Form::Kengai, _) => g.cascade(tree_h),
        (Form::Hankengai, _) => g.semi_cascade(tree_h),
        (_, Some(limb)) => g.single(limb, tree_h),
        (_, None) => {}
    }

    // grass never grows over wood
    for (blade, under) in g.grass.cells.iter_mut().zip(&g.base.cells) {
        if under.is_some_and(|p| p.kind == Kind::Wood) {
            *blade = None;
        }
    }

    // A dome is drawn from the bottom up, tiers from the top down.
    let lower_first = matches!(form, Form::Hokidachi | Form::Ishitsuki);
    let mut sources = g.foliage_pads(lower_first);

    // Keep the shower of leaves modest and spread out.
    while sources.len() > 500 {
        let i = g.rng.below(sources.len());
        sources.remove(i);
    }

    Tree {
        base: g.base,
        foliage: g.foliage,
        grass: g.grass,
        sources,
        ground_row: (h as i32 - 1).min(ground_top as i32 + 1).max(0),
    }
}

/// A dome's centre and size, for light across the whole crown.
#[derive(Clone, Copy)]
struct Crown {
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
}

impl Grower<'_> {
    fn put(&mut self, x: f64, y: f64, color: Tone, kind: Kind) {
        self.base.set(x.floor() as i32, y.floor() as i32, color, kind);
    }

    fn blade(&mut self, x: f64, y: f64, color: Tone) {
        self.grass
            .set(x.floor() as i32, y.floor() as i32, color, Kind::Ground);
    }

    /// Grass over earth, right across.
    fn ground(&mut self, ground_h: f64) {
        let (seed, top) = (self.seed, self.ground_top);
        for x in 0..self.base.w {
            let x = f64::from(x);
            let clump = noise2(x * 0.09 + seed, 5.1) * 0.7 + noise2(x * 0.4 + seed, 9.7) * 0.3;
            // grass depth, taller in clumps
            let depth = round(2.0 + clump * (ground_h * 0.32) + self.rng.next() * 1.2).max(2.0);
            let mut y = top;
            while y < f64::from(self.base.h) {
                let k = y - top;
                let color = if k < depth {
                    // dark at the root, light at the tip
                    let jitter = (self.rng.next() - 0.5) * 1.4;
                    pick(&GRASS, round(4.0 - (k / (depth - 1.0).max(1.0)) * 3.2 + jitter))
                } else {
                    // below the grass it is still moss, darker toward the bottom
                    let e = noise2(x * 0.12 + seed, y * 0.6 + 3.0) * 0.7
                        + noise2(x * 0.5 + seed, y * 0.9) * 0.3;
                    let mut c = GRASS[if e > 0.62 {
                        2
                    } else if e > 0.36 {
                        1
                    } else {
                        0
                    }];
                    if self.rng.next() < 0.05 {
                        c = pick(&GRASS, round(e * 3.0) + 1.0);
                    }
                    mix(c, EARTH, 0.3 + 0.3 * ((k - depth) / (ground_h * 1.4)).min(1.0))
                };
                self.put(x, y, color, Kind::Ground);
                y += 1.0;
            }
            // blades standing above the line
            if self.rng.next() < 0.55 {
                let tall = 1.0 + (self.rng.next() * (1.0 + clump * 3.0)).floor();
                let mut k = 1.0;
                while k <= tall {
                    self.blade(x, top - k, pick(&GRASS, 2.0 + k));
                    k += 1.0;
                }
            }
        }
    }

    /// A body tall in the middle, grassy on top, layered and lit from the left.
    #[allow(clippy::too_many_arguments)]
    fn rock_body(
        &mut self,
        stone: &Stone,
        mx: f64,
        hw: f64,
        h: f64,
        curve: f64,
        mossy: f64,
        record: bool,
    ) {
        let seed = self.seed;
        let mut x = (mx - hw).floor() - 1.0;
        while x <= (mx + hw).ceil() + 1.0 {
            let u = (x - mx) / hw;
            let au = u.abs();
            if au > 1.0 {
                x += 1.0;
                continue;
            }
            let shape = (1.0 - au.powf(curve)).powf(0.55);
            let top = round(
                self.foot_row - h * shape + 1.0 - (noise2(x * 0.13 + seed, 2.2) - 0.5) * h * 0.14,
            );
            if record && x >= 0.0 && (x as usize) < self.rock_top.len() {
                self.rock_top[x as usize] = Some(top);
            }
            let bottom = self.foot_row + 1.0;
            let cap = 2.0
                + f64::from(u8::from(noise2(x * 0.2 + seed, 6.3) > 0.5))
                + f64::from(u8::from(au > 0.7));
            let mut y = top;
            while y <= bottom {
                let row = (y - top) / (bottom - top).max(1.0);
                let color = if y < top + cap {
                    let g = noise2(x * 0.3 + seed, y * 0.8 + 1.0);
                    let edge = if y == top { 1.0 } else { 0.0 };
                    let jitter = self.rng.next() - 0.5;
                    pick(&GRASS, round(1.0 + g * 3.0 + edge + jitter))
                } else {
                    let seam = (y * 0.9 + noise2(x * 0.05, y * 0.2) * 5.0).sin();
                    let strata = noise2(x * 0.06 + seed, y * 0.7 + 2.0) + seam * 0.12;
                    let mut c = pick(stone, (strata * 4.0 + -u * 0.9 + 0.5 - row * 1.1).floor());
                    if u > 0.8 {
                        c = mix(c, stone[0], 0.45); // the unlit right side
                    }
                    // moss over nearly all of it, with a little bare stone showing
                    let m = noise2(x * 0.11 + seed, y * 0.3 + 7.0) + (self.rng.next() - 0.5) * 0.3;
                    if m > 0.14 - mossy {
                        // the seams between layers sit in shade
                        let lines = if seam < -0.55 { 1.0 } else { 0.0 };
                        let jitter = (self.rng.next() - 0.5) * 0.9;
                        c = pick(
                            &GRASS,
                            round(1.7 - u * 0.9 + m * 1.6 - row * 1.3 - lines + jitter),
                        );
                    }
                    c
                };
                self.put(x, y, color, Kind::Ground);
                y += 1.0;
            }
            // grass blades over the top, and tufts drooping over the shoulders
            if self.rng.next() < 0.6 {
                let mut k = 1.0;
                // The limit is drawn again each time round, as in the original.
                while k <= 1.0 + (self.rng.next() * 3.0).floor() {
                    self.blade(x, top - k, pick(&GRASS, 2.0 + k));
                    k += 1.0;
                }
            }
            x += 1.0;
        }
    }

    /// The main rock, its shadow, boulders, grass at its foot and flowers.
    fn rocks(&mut self, set: &Setting, cx: f64, base_w: f64, base_h: f64) {
        let (top, foot) = (self.ground_top, self.foot_row);
        // a shadow on the grass either side of the rock
        let mut y = top;
        while y < top + 4.0 {
            let mut x = (cx - base_w * 0.65).floor();
            while x <= (cx + base_w * 0.65).ceil() {
                let dx = (x - cx) / (base_w * 0.65);
                let a = (1.0 - dx * dx) * (1.0 - (y - top) / 4.0);
                if a > 0.0
                    && let Some(cell) = self.base.at(x as i32, y.floor() as i32)
                {
                    let dark = mix(cell.color, [0.0; 3], a * 0.45);
                    self.put(x, y, dark, Kind::Ground);
                }
                x += 1.0;
            }
            y += 1.0;
        }
        // two small boulders keep it from looking planted
        for side in [-1.0, 1.0] {
            if self.rng.next() < 0.2 {
                continue;
            }
            let w = base_w * self.rng.range(0.09, 0.15);
            let h = base_h * self.rng.range(0.25, 0.4);
            let x = cx + side * base_w * self.rng.range(0.58, 0.8);
            self.rock_body(&set.rock, x, w, h, 2.2, 0.02, false);
        }
        self.rock_body(&set.rock, cx, base_w / 2.0, base_h, set.round, 0.04, true);

        // grass growing round the foot of the rock, in front of it
        let (left, right) = (cx - base_w / 2.0, cx + base_w / 2.0);
        let mut x = left.floor() - 4.0;
        while x <= right.ceil() + 4.0 {
            if self.rng.next() < 0.7 {
                let tall = 1.0 + (self.rng.next() * 4.0).floor();
                let mut k = 0.0;
                while k < tall {
                    self.blade(x, foot - k + 1.0, pick(&GRASS, 1.0 + k));
                    k += 1.0;
                }
            }
            x += 1.0;
        }
        // little flowers
        let wf = f64::from(self.base.w);
        for _ in 0..round(wf / 22.0) as usize {
            let x = round(self.rng.range(0.0, wf - 1.0));
            let y = top - 1.0 - (self.rng.next() * 2.0).floor();
            let color = FLOWERS[self.rng.below(FLOWERS.len())];
            self.blade(x, y, color);
        }
    }

    /// Some trees have thin roots, some thick, heaving ones.
    fn shape_roots(&mut self, own: Option<Roots>) {
        self.roots = match (own, self.wild) {
            (Some(own), false) => own,
            (own, true) => {
                let (lo, hi) = if own.is_some() { (6.0, 12.0) } else { (5.0, 11.0) };
                let n = round(self.rng.range(lo, hi)) as usize;
                let thick = self.rng.range(if own.is_some() { 0.9 } else { 0.8 }, 1.9);
                let lift = self.rng.range(0.0, 0.9);
                Roots { n, thick, lift }
            }
            (None, false) => {
                let n = 5 + (self.rng.next() * 3.0) as usize;
                let thick = self.rng.range(0.85, 1.3);
                let lift = if self.rng.next() < 0.25 {
                    self.rng.range(0.2, 0.6)
                } else {
                    0.0
                };
                Roots { n, thick, lift }
            }
        };
    }

    /// Every tree gets its own wobble on top of its style, so two of one style
    /// never twist alike, and its own way of plaiting.
    fn shape_wobble(&mut self) {
        let wild = self.wild;
        let swing = if wild {
            self.rng.range(0.6, 1.8)
        } else {
            self.rng.range(0.8, 1.3)
        };
        let amp = if wild {
            self.rng.range(0.04, 0.13)
        } else {
            self.rng.range(0.0, 0.055)
        };
        let freq = self.rng.range(1.3, 3.6);
        let phase = self.rng.range(0.0, PI * 2.0);
        self.wobble = Wobble {
            swing,
            amp,
            freq,
            phase,
        };

        let strands = 3 + (self.rng.next() * if wild { 3.0 } else { 2.0 }) as usize;
        let rate = self.rng.range(0.24, if wild { 0.6 } else { 0.46 });
        let amp = self.rng.range(0.45, if wild { 0.85 } else { 0.65 });
        self.rope = Rope { strands, rate, amp };
    }

    /// The row of the rock's surface at a column, or the grass beyond its edge.
    fn surface(&self, x: f64) -> f64 {
        let i = round(x);
        if i < 0.0 {
            return self.ground_top;
        }
        self.rock_top
            .get(i as usize)
            .copied()
            .flatten()
            .unwrap_or(self.ground_top)
    }

    /// One round dab of wood, lit from the upper left.
    fn stamp(&mut self, x: f64, y: f64, r: f64, u: f64, b: &Brush) {
        let seed = self.seed;
        let rr = r.max(0.55);
        // the foot of a trunk stops here: below it is the rock
        let soil = self.origin[1] + 2.0;
        let (w, h) = (f64::from(self.base.w), f64::from(self.base.h));
        let mut py = (y - rr).floor();
        while py <= (y + rr).ceil() {
            let mut px = (x - rr).floor();
            while px <= (x + rr).ceil() {
                let inside = px >= 0.0 && py >= 0.0 && px < w && py < h;
                let buried = b.clip_base && u < 0.14 && py > soil;
                if inside && !buried {
                    self.dab(px, py, x, y, rr, u, b, seed);
                }
                px += 1.0;
            }
            py += 1.0;
        }
    }

    /// One pixel of a dab.
    #[allow(clippy::too_many_arguments)]
    fn dab(&mut self, px: f64, py: f64, x: f64, y: f64, rr: f64, u: f64, b: &Brush, seed: f64) {
        let dx = px + 0.5 - x;
        let dy = py + 0.5 - y;
        if dx * dx + dy * dy > rr * rr {
            return;
        }
        let i = (py * f64::from(self.base.w) + px) as usize;
        let wood = self.base.cells[i].is_some_and(|p| p.kind == Kind::Wood);
        if wood && f64::from(self.radii[i]) > rr * 1.35 {
            return; // part of a thicker limb
        }
        self.radii[i] = f64::from(self.radii[i]).max(rr) as f32;

        let lit = (dx * -0.6 + dy * -0.8) / rr;
        let mut tone: usize = if rr < 1.0 {
            1
        } else if lit > 0.45 {
            3
        } else if lit > -0.05 {
            2
        } else if lit > -0.55 {
            1
        } else {
            0
        };
        if rr >= 1.8 {
            let n = if b.vertical {
                noise2(px * 0.8 + seed, py * 0.13 + seed)
            } else {
                noise2(px * 0.13 + seed, py * 0.8 + seed)
            };
            let low = 0.2 + 0.12 * b.rough;
            let high = 0.72 - 0.1 * b.rough;
            if n > high {
                tone = tone.saturating_sub(1);
            } else if n < low {
                tone = (tone + 1).min(3);
            }
            if b.rough > 0.5 && rr > 3.0 && noise2(px * 0.35 + seed, py * 0.35 + 11.0) > 0.8 {
                tone = tone.saturating_sub(1); // knots
            }
        }
        let mut color = BARK[tone];
        if let Some(sh) = b.shari
            && u > sh.from
            && u < sh.to
            && rr > 2.5
        {
            let taper = smooth(((u - sh.from) / 0.08).min((sh.to - u) / 0.08));
            let wob = (noise2(py * 0.09 + seed, 3.7) - 0.5) * 0.4;
            let centre = -0.28 * sh.side + wob;
            if (dx / rr - centre).abs() < 0.2 * taper && lit > -0.6 {
                color = DEAD[tone.saturating_sub(1).min(2)];
            }
        }
        if b.moss > 0.0 && b.moss_until.is_none_or(|until| u < until) && lit > -0.25 {
            let n = noise2(px * 0.3 + seed, py * 0.3 + 4.0) + (self.rng.next() - 0.5) * 0.25;
            if n > 0.64 - b.moss * 0.4 {
                color = pick(&GRASS, round(1.6 + lit * 1.3 + (n - 0.5) * 2.0));
            }
        }
        self.put(px, py, color, Kind::Wood);
    }

    /// Wood along a path, `radius` giving its thickness at each share of it.
    fn stroke(&mut self, pts: &[Point], radius: impl Fn(f64) -> f64, b: &Brush) {
        let mut cum = vec![0.0];
        for i in 1..pts.len() {
            let step = (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
            cum.push(cum[i - 1] + step);
        }
        let total = cum[cum.len() - 1];
        if total < 1e-3 {
            return;
        }
        let n = (total / 0.45).ceil().max(1.0) as usize;
        let mut seg = 0;
        for k in 0..=n {
            let d = (total * k as f64) / n as f64;
            while seg + 2 < pts.len() && cum[seg + 1] < d {
                seg += 1;
            }
            let f = (d - cum[seg]) / (cum[seg + 1] - cum[seg]).max(1e-6);
            let x = lerp(pts[seg][0], pts[seg + 1][0], f);
            let y = lerp(pts[seg][1], pts[seg + 1][1], f);
            let u = d / total;
            self.stamp(x, y, radius(u), u, b);
        }
    }

    /// A root running out from the trunk, following the rock's surface.
    #[allow(clippy::too_many_arguments)]
    fn hug(
        &self,
        x0: f64,
        side: f64,
        len: f64,
        r0: f64,
        r1: f64,
        wander: f64,
        lift: f64,
    ) -> Vec<Point> {
        let n = round(len / 3.0).max(6.0) as usize;
        let pts: Vec<Point> = (0..=n)
            .map(|i| {
                let f = i as f64 / n as f64;
                let x = x0 + side * len * f;
                let r = lerp(r0, r1, f);
                // it may arch up off the rock before it dives back in
                let arch = lift * (PI * (f * 1.15).min(1.0)).sin();
                let stray = if i == 0 {
                    0.0
                } else {
                    (noise2(x * 0.2 + self.seed, 12.0) - 0.5) * wander
                };
                [x, self.surface(x) - r * 0.35 - arch + stray]
            })
            .collect();
        spline(&pts, (n * 3).max(12))
    }

    fn surface_roots(&mut self, trunk_r: f64) {
        let roots = self.roots;
        let origin = self.origin;
        for i in 0..roots.n {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let len = trunk_r
                * self.rng.range(1.7, 3.4)
                * if i < 2 { 1.15 } else { 0.85 }
                * (0.8 + 0.2 * roots.thick);
            let sx = origin[0] + side * trunk_r * self.rng.range(0.15, 0.5);
            let r0 = trunk_r * 0.6 * roots.thick;
            let r1 = trunk_r * 0.2;
            let lift = roots.lift * trunk_r * self.rng.range(0.5, 1.2);
            let mut pts = self.hug(sx, side, len, r0, r1, 1.2 + roots.thick, lift);
            pts.insert(0, [sx, origin[1] - trunk_r * 0.5]);
            let bark = Brush {
                rough: 0.6,
                moss: 0.55,
                ..ACROSS
            };
            self.stroke(&pts, |u| r1 + (r0 - r1) * (1.0 - u).powf(0.65), &bark);
            if self.rng.next() < 0.55 {
                // a smaller root forks off partway along and goes its own way
                let at = nth(&pts, pts.len() as f64 * self.rng.range(0.3, 0.55));
                let child_len = len * self.rng.range(0.4, 0.65);
                let child_lift = lift * self.rng.range(0.0, 1.3);
                let mut child = self.hug(
                    at[0],
                    side,
                    child_len,
                    r0 * 0.5,
                    r1,
                    2.0 + roots.thick * 2.0,
                    child_lift,
                );
                child.insert(0, at);
                let bark = Brush { moss: 0.5, ..bark };
                self.stroke(&child, |u| r1 + (r0 * 0.5 - r1) * (1.0 - u).powf(0.7), &bark);
            }
        }
    }

    /// A trunk plaited from strands, each weaving in front of and behind the
    /// others, over the first `share` of its length.
    fn rope_stroke(
        &mut self,
        trunk: &[Point],
        girth: Girth,
        share: f64,
        rope_brush: &Brush,
        rest_brush: &Brush,
    ) {
        let rope = self.rope;
        let len = trunk.len();
        let end = clamp(round(len as f64 * share), 3.0, len as f64) as usize;
        for i in 0..end {
            let u = i as f64 / (len - 1) as f64;
            let r = girth.at(u);
            let [x, y] = trunk[i];
            let [xa, ya] = trunk[i.saturating_sub(1)];
            let [xb, yb] = trunk[(i + 1).min(len - 1)];
            let mut l = (xb - xa).hypot(yb - ya);
            if l == 0.0 {
                l = 1.0;
            }
            let (nx, ny) = (-(yb - ya) / l, (xb - xa) / l);
            let mut strands: Vec<(f64, f64)> = (0..rope.strands)
                .map(|k| {
                    let a = i as f64 * rope.rate + (k as f64 * PI * 2.0) / rope.strands as f64;
                    (a.sin() * r * rope.amp, a.cos())
                })
                .collect();
            strands.sort_by(|a, b| a.1.total_cmp(&b.1));
            let thin = (r * (0.62 - 0.04 * rope.strands as f64 + 0.08)).max(0.9);
            for (off, _) in strands {
                self.stamp(x + nx * off, y + ny * off, thin, u, rope_brush);
            }
        }
        if end + 3 < len {
            let from = (end - 2) as f64 / (len - 1) as f64;
            self.stroke(&trunk[end - 2..], |u| girth.at(lerp(from, 1.0, u)), rest_brush);
        }
    }

    /// The control points of a trunk, wobbled and set on the rock.
    fn ctrl(&mut self, path: &[Point], tree_h: f64, from: Point) -> Vec<Point> {
        let w = self.wobble;
        let mirror = self.dir;
        path.iter()
            .map(|&[dx, up]| {
                let wave = w.amp
                    * (w.phase + up * PI * w.freq).sin()
                    * (up * (1.0 - up) * 4.0).max(0.0);
                let x = from[0] + mirror * (dx * w.swing + wave) * tree_h;
                let jitter = if dx == 0.0 && up == 0.0 {
                    0.0
                } else {
                    self.rng.range(-0.004, 0.004) * tree_h
                };
                [x + jitter, from[1] - up * tree_h * 0.88]
            })
            .collect()
    }

    /// An invented trunk: bends, a lean, and now and then a low loop.
    fn random_path(&mut self) -> Vec<Point> {
        let n = 5 + (self.rng.next() * 4.0) as usize;
        let lean = self.rng.range(-0.28, 0.32);
        let amp = self.rng.range(0.04, 0.17);
        let f = self.rng.range(1.1, 3.4);
        let ph = self.rng.range(0.0, PI * 2.0);
        let mut pts = vec![[0.0, 0.0]];
        let coil = self.rng.next() < 0.4;
        let lift = if coil { 0.2 } else { 0.0 };
        if coil {
            let reach = self.rng.range(0.14, 0.3);
            pts.extend([
                [reach * 0.5, 0.03],
                [reach, 0.07],
                [reach * 1.2, 0.13],
                [reach * 0.8, 0.19],
                [reach * 0.4, 0.2],
            ]);
        }
        let x0 = if coil { pts[pts.len() - 1][0] } else { 0.0 };
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let up = lift + t * (0.98 - lift);
            let x = x0
                + lean * t * t
                + amp * ((ph + t * PI * f).sin() * (0.35 + 0.65 * t) - ph.sin() * 0.35);
            pts.push([x, up]);
        }
        pts
    }

    /// A trunk with its branches: the wood, and the pads of leaves it carries.
    fn trunk(&mut self, o: Trunk) {
        let Trunk {
            limb,
            tree_h,
            radius,
            lean,
            ..
        } = o;
        let trunk = spline(&o.ctrl, 90);
        let girth = Girth {
            base: radius,
            taper: limb.taper,
            power: 0.6,
            flare: 0.5,
            decay: 22.0,
            least: 0.8,
        };
        if o.main {
            self.surface_roots(radius);
        }
        let shari = (limb.shari && o.main).then(|| {
            let from = self.rng.range(0.06, 0.16);
            let to = self.rng.range(0.45, 0.6);
            Shari {
                from,
                to,
                side: -lean,
            }
        });
        if !o.skip_trunk {
            let foot = Brush {
                clip_base: true,
                ..UPRIGHT
            };
            if o.twist > 0.0 {
                let rope = Brush {
                    moss: 0.35,
                    moss_until: Some(0.08),
                    rough: 0.9,
                    ..foot
                };
                let rest = Brush {
                    rough: 0.5,
                    shari,
                    ..UPRIGHT
                };
                self.rope_stroke(&trunk, girth, o.twist, &rope, &rest);
            } else {
                let bark = Brush {
                    moss: 0.4,
                    moss_until: Some(0.07),
                    rough: 0.3,
                    shari,
                    ..foot
                };
                self.stroke(&trunk, |u| girth.at(u), &bark);
            }
        }

        let crown_r = tree_h * limb.reach;
        let mut side = if self.rng.next() < 0.5 { -1.0 } else { 1.0 };
        for i in 0..limb.branches {
            let f = if limb.branches == 1 {
                0.5
            } else {
                i as f64 / (limb.branches - 1) as f64
            };
            let t = lerp(limb.t0, limb.t1, f) + self.rng.range(-0.02, 0.02);
            let [tx, ty] = along(&trunk, t);
            side = if limb.one_side { lean } else { -side };
            // a conical outline: low branches reach far, high ones are short
            let mut len = crown_r
                * (1.0 - limb.cone * smooth((t - 0.2) / 0.8))
                * self.rng.range(0.88, 1.12);
            if self.form == Form::Shakan {
                // the long limbs hang on the downhill side
                len *= if side == lean { 1.22 } else { 0.72 };
            }
            if self.form == Form::Bunjin {
                len *= 0.8 + 0.4 * self.rng.next();
            }
            if limb.one_side {
                len *= self.rng.range(0.6, 1.4);
            }
            let (e0, e1) = limb.elev;
            let mut phi = lerp(e0, e1, t) + self.rng.range(-0.06, 0.06); // elevation of the tip
            if limb.one_side {
                phi += self.rng.range(-0.22, 0.2);
            }
            let r0 = (girth.at(t) * 0.6).max(1.0);
            let p0 = [tx + side * girth.at(t) * 0.5, ty];
            let p1 = [
                p0[0] + side * len * phi.cos(),
                p0[1] - len * phi.sin() + len * limb.droop * (1.0 - t),
            ];
            let q = [lerp(p0[0], p1[0], 0.5), p0[1].min(p1[1]) - len * 0.12];
            let path = quad(p0, q, p1, 28);
            self.stroke(&path, |u| lerp(r0, (r0 * 0.3).max(0.7), u), &ACROSS);

            // pads: one at the tip, a smaller one partway along (tied on by a
            // twig), and optionally one in close
            let widest = tree_h * 0.2 * if limb.fill { 1.15 } else { 1.0 };
            let rx = clamp(len * 0.58 * limb.pad, tree_h * 0.05, widest);
            let ry = rx * self.rng.range(0.38, 0.46);
            self.pads.push(Pad {
                x: p1[0],
                y: p1[1] - rx * 0.12,
                rx,
                ry,
            });
            if len > tree_h * 0.13 {
                let m = nth(&path, path.len() as f64 * 0.55);
                let mid = Pad {
                    x: m[0],
                    y: m[1] - rx * 0.3,
                    rx: rx * 0.72,
                    ry: rx * 0.3,
                };
                self.pads.push(mid);
                let from = nth(&path, path.len() as f64 * 0.4);
                self.stroke(&[from, [mid.x, mid.y + mid.ry * 0.6]], |_| 0.8, &UPRIGHT);
            }
            if limb.fill && len > tree_h * 0.1 {
                let m = nth(&path, path.len() as f64 * 0.28);
                self.pads.push(Pad {
                    x: m[0],
                    y: m[1] - rx * 0.22,
                    rx: rx * 0.62,
                    ry: rx * 0.3,
                });
            }
        }
        // the top of the tree
        let top = trunk[trunk.len() - 1];
        let apex = (tree_h * 0.11 * limb.apex).max(5.0);
        let tip = if matches!(self.form, Form::Shakan | Form::Fukinagashi) {
            lean * apex * 0.15
        } else {
            0.0
        };
        self.pads.push(Pad {
            x: top[0] + tip,
            y: top[1] - apex * 0.18,
            rx: apex * if limb.pointed { 0.72 } else { 1.0 },
            ry: apex * if limb.pointed { 0.7 } else { 0.52 },
        });
    }

    fn single(&mut self, limb: Limb, tree_h: f64) {
        // some trees are plaited into a rope along part or all of their trunk
        let twist = match limb.twist {
            Some(twist) if !self.wild => twist,
            _ => {
                if self.rng.next() < if self.wild { 0.65 } else { 0.22 } {
                    self.rng.range(0.3, if self.wild { 1.0 } else { 0.7 })
                } else {
                    0.0
                }
            }
        };
        let path = if self.wild {
            self.random_path()
        } else {
            limb.path.to_vec()
        };
        let ctrl = self.ctrl(&path, tree_h, self.origin);
        let thick = if twist > 0.0 { 1.2 } else { 1.0 };
        self.trunk(Trunk {
            ctrl,
            limb,
            tree_h,
            radius: (tree_h * limb.trunk * thick).max(1.6),
            lean: self.dir,
            main: true,
            skip_trunk: false,
            twist,
        });
    }

    /// Two trunks from one root: the second is shorter and leans the other way.
    fn twin(&mut self, limb: Limb, tree_h: f64, base_w: f64) {
        let radius = (tree_h * limb.trunk).max(1.6);
        let [x, y] = self.origin;
        let dir = self.dir;
        let ctrl = self.ctrl(limb.path, tree_h, [x - dir * base_w * 0.14, y]);
        self.trunk(Trunk {
            ctrl,
            limb,
            tree_h,
            radius,
            lean: dir,
            main: true,
            skip_trunk: false,
            twist: 0.0,
        });
        let second = Limb {
            path: &[[0.0, 0.0], [-0.06, 0.2], [-0.15, 0.42], [-0.2, 0.68], [-0.19, 0.92]],
            branches: 5,
            t0: 0.38,
            t1: 0.86,
            reach: 0.26,
            trunk: 0.034,
            taper: 0.78,
            pad: 0.95,
            droop: 0.1,
            fill: true,
            ..LIMB
        };
        let ctrl = self.ctrl(second.path, tree_h * 0.86, [x + dir * base_w * 0.14, y]);
        self.trunk(Trunk {
            ctrl,
            limb: second,
            tree_h: tree_h * 0.86,
            radius: radius * 0.85,
            lean: -dir,
            main: false,
            skip_trunk: false,
            twist: 0.0,
        });
    }

    /// A straight trunk that forks at about half height into a fan.
    fn broom(&mut self, tree_h: f64) {
        let radius = (tree_h * 0.05).max(2.0);
        let ctrl = self.ctrl(
            &[[0.0, 0.0], [0.008, 0.2], [-0.006, 0.4], [0.004, 0.52]],
            tree_h,
            self.origin,
        );
        let trunk = spline(&ctrl, 60);
        let girth = Girth {
            base: radius,
            taper: 0.35,
            power: 0.7,
            flare: 0.5,
            decay: 20.0,
            least: 1.4,
        };
        self.surface_roots(radius);
        let bark = Brush {
            clip_base: true,
            moss: 0.4,
            moss_until: Some(0.07),
            rough: 0.5,
            ..UPRIGHT
        };
        self.stroke(&trunk, |u| girth.at(u), &bark);
        let fork = trunk[trunk.len() - 1];
        let crown_rx = tree_h * 0.4;
        let crown_ry = tree_h * 0.3;
        let crown_y = fork[1] - crown_ry * 0.75;
        let n = 9;
        for i in 0..n {
            // radians from vertical
            let a = ((i as f64 / (n - 1) as f64) * 2.0 - 1.0) * 1.25 + self.rng.range(-0.06, 0.06);
            let share = lerp(0.7, 1.0, (i as f64 * 2.3).sin().abs() * 0.9);
            let start = along(&trunk, share);
            let reach = self.rng.range(0.78, 0.98);
            let tip = [
                fork[0] + a.sin() * crown_rx * reach,
                crown_y - a.cos() * crown_ry * reach + crown_ry * 0.12,
            ];
            // each limb leaves almost level, then curves up toward the rim
            let sign = if a == 0.0 { 0.0 } else { a.signum() };
            let mid = [
                lerp(start[0], tip[0], 0.7) + sign * self.rng.range(0.0, 5.0),
                lerp(start[1], tip[1], 0.25) - 2.0,
            ];
            let r0 = (girth.at(1.0) * 0.55).max(1.0);
            self.stroke(&quad(start, mid, tip, 24), |u| lerp(r0, 0.7, u), &ACROSS);
            let rx = crown_rx * self.rng.range(0.3, 0.38);
            self.pads.push(Pad {
                x: tip[0],
                y: tip[1],
                rx,
                ry: rx * 0.58,
            });
        }
        // fill the dome: pads in three rows, so the crown reads as one mass
        for row in 0..3 {
            let rowf = row as f64;
            let span = crown_rx * (1.0 - rowf * 0.28);
            let count = 3 + (2 - row);
            for k in 0..count {
                let u = (k as f64 / (count - 1) as f64) * 2.0 - 1.0;
                let rx = crown_rx * self.rng.range(0.28, 0.36);
                let x = fork[0] + u * span * 0.8 + self.rng.range(-3.0, 3.0);
                let y = crown_y - crown_ry * (0.05 + rowf * 0.38) * (1.0 - 0.25 * u * u)
                    + self.rng.range(-2.0, 2.0);
                self.pads.push(Pad {
                    x,
                    y,
                    rx,
                    ry: rx * 0.6,
                });
            }
        }
        self.dome = Some(Crown {
            x: fork[0],
            y: crown_y,
            rx: crown_rx,
            ry: crown_ry,
        });
    }

    /// On a stone: a short, thick, twisting trunk under a very broad dome.
    fn on_stone(&mut self, tree_h: f64, base_w: f64, rock_x: f64) {
        let radius = (tree_h * 0.05).max(3.0);
        let path = [
            [0.0, 0.0],
            [-0.03, 0.08],
            [0.05, 0.17],
            [0.0, 0.27],
            [0.09, 0.36],
            [0.13, 0.47],
        ];
        let ctrl = self.ctrl(&path, tree_h, self.origin);
        let trunk = spline(&ctrl, 70);
        let girth = Girth {
            base: radius,
            taper: 0.55,
            power: 0.7,
            flare: 0.45,
            decay: 24.0,
            least: 1.6,
        };
        // roots that grip the stone: out across the top, and down its sides
        let origin = self.origin;
        for i in 0..8 {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let reach = (base_w / 2.0) * self.rng.range(0.6, 1.05) * if i < 2 { 1.0 } else { 0.78 };
            let sx = origin[0] + side * radius * self.rng.range(0.1, 0.5);
            let r0 = radius * 0.62;
            let r1 = radius * 0.18;
            let mut pts = self.hug(sx, side, reach, r0, r1, 1.6, 0.0);
            pts.insert(0, [sx, origin[1] - radius * 0.7]);
            let bark = Brush {
                rough: 0.6,
                moss: 0.65,
                ..ACROSS
            };
            self.stroke(&pts, |u| r1 + (r0 - r1) * (1.0 - u).powf(0.65), &bark);
        }
        let bark = Brush {
            clip_base: true,
            moss: 0.4,
            moss_until: Some(0.1),
            rough: 1.0,
            shari: Some(Shari {
                from: 0.05,
                to: 0.6,
                side: -self.dir,
            }),
            ..UPRIGHT
        };
        self.stroke(&trunk, |u| girth.at(u), &bark);
        let top = trunk[trunk.len() - 1];
        let crown_rx = tree_h * 0.52;
        let crown_ry = tree_h * 0.25;
        let cx = lerp(top[0], rock_x, 0.25);
        let cy = top[1] - crown_ry * 0.25;
        self.dome = Some(Crown {
            x: cx,
            y: cy,
            rx: crown_rx,
            ry: crown_ry,
        });
        // a couple of heavy limbs into the underside of the crown
        for s in [-1.0, 1.0] {
            let start = along(&trunk, 0.8);
            let tip = [cx + s * crown_rx * 0.55, cy + crown_ry * 0.35];
            let bend = [lerp(start[0], tip[0], 0.5), start[1] - 8.0];
            let bark = Brush {
                rough: 0.5,
                ..ACROSS
            };
            self.stroke(
                &quad(start, bend, tip, 22),
                |u| lerp(radius * 0.42, 0.9, u),
                &bark,
            );
        }
        // pads packed into a broad dome, in loose rows with the edges drooping
        for row in 0..4 {
            let rowf = f64::from(row);
            let span = crown_rx * (1.0 - rowf * 0.16);
            let rx0 = crown_rx * (0.2 - rowf * 0.012);
            let count = round((span * 2.0) / (rx0 * 1.05)).max(3.0) as usize;
            for k in 0..count {
                let u = (k as f64 / (count - 1) as f64) * 2.0 - 1.0;
                let rx = rx0 * self.rng.range(0.85, 1.4);
                let droop = u.abs().powf(2.4) * crown_ry * 0.55;
                let x = cx + u * span * 0.94 + self.rng.range(-0.25, 0.25) * rx;
                let y = cy + crown_ry * (0.5 - rowf * 0.32) + droop + self.rng.range(-0.15, 0.15) * rx;
                let ry = rx * self.rng.range(0.62, 0.78);
                self.pads.push(Pad { x, y, rx, ry });
            }
        }
    }

    /// Pads hung along a fall.
    #[allow(clippy::too_many_arguments)]
    fn cascade_pads(&mut self, fall: &[Point], from: f64, to: f64, count: usize, size: f64, tree_h: f64) {
        for i in 0..count {
            let step = if count == 1 {
                0.0
            } else {
                i as f64 / (count - 1) as f64
            };
            let [tx, ty] = along(fall, lerp(from, to, step));
            // alternate sides of the falling trunk
            let out = if i % 2 == 1 { -self.dir } else { self.dir };
            let shrink = 1.0 - 0.55 * (i as f64 / (count.saturating_sub(1)).max(1) as f64);
            let rx = (tree_h * size * shrink).max(tree_h * 0.05);
            let cx = tx + out * rx * 0.75;
            self.stroke(&[[tx, ty], [cx, ty - rx * 0.15]], |_| 0.85, &ACROSS);
            self.pads.push(Pad {
                x: cx,
                y: ty - rx * 0.2,
                rx,
                ry: rx * 0.42,
            });
        }
    }

    /// A coiled trunk that climbs into a leaning crown, with one long branch
    /// falling past the edge of the rock.
    fn cascade(&mut self, tree_h: f64) {
        let radius = (tree_h * 0.062).max(3.0);
        let j = |rng: &mut Rng| rng.range(-0.035, 0.035);
        let back = self.rng.range(0.5, 1.25); // how far the loop curls back
        let path: Vec<Point> = [
            (0.0, 0.0, false),
            (0.1, 0.03, true),
            (0.22, 0.05, true),
            (0.34, 0.08, true),
            (0.43, 0.14, true),
            (0.37 * back, 0.21, true),
            (0.29 * back, 0.2, true),
            (0.35, 0.3, true),
            (0.47, 0.4, true),
            (0.43, 0.52, true),
            (0.51, 0.65, true),
            (0.48, 0.79, true),
            (0.53, 0.92, true),
        ]
        .into_iter()
        .map(|(x, y, stray)| [if stray { x + j(self.rng) } else { x }, y])
        .collect();
        let ctrl = self.ctrl(&path, tree_h, self.origin);
        let trunk = spline(&ctrl, 220);
        let girth = Girth {
            base: radius,
            taper: 0.6,
            power: 0.6,
            flare: 0.45,
            decay: 18.0,
            least: 1.1,
        };
        let rope = Brush {
            clip_base: true,
            moss: 0.35,
            moss_until: Some(0.08),
            rough: 0.9,
            ..UPRIGHT
        };
        // the lower trunk is plaited
        let share = self.rng.range(0.36, if self.wild { 0.9 } else { 0.55 });
        let rest = Brush {
            rough: 0.5,
            shari: Some(Shari {
                from: 0.1,
                to: 0.45,
                side: -self.dir,
            }),
            ..UPRIGHT
        };
        self.rope_stroke(&trunk, girth, share, &rope, &rest);
        self.surface_roots(radius);
        // the crown: tiers of pads up the S, leaning like the trunk
        let crown = Limb {
            branches: 8,
            t0: 0.54,
            t1: 0.95,
            reach: 0.38,
            taper: 0.6,
            pad: 1.25,
            apex: 1.25,
            droop: 0.12,
            fill: true,
            cone: 0.72,
            elev: (-0.06, 0.3),
            ..LIMB
        };
        let ctrl = self.ctrl(&path, tree_h, self.origin);
        self.trunk(Trunk {
            ctrl,
            limb: crown,
            tree_h,
            radius,
            lean: self.dir,
            main: false,
            skip_trunk: true,
            twist: 0.0,
        });
        // the long branch that cascades: out to the side, then down the rock
        let share = self.rng.range(0.5, 0.6);
        let from = along(&trunk, share);
        let end_y = (self.foot_row - 4.0).min(from[1] + tree_h * 0.5);
        let dir = self.dir;
        let fall = spline(
            &[
                from,
                [from[0] + dir * tree_h * 0.12, from[1] - tree_h * 0.02],
                [from[0] + dir * tree_h * 0.24, from[1] + tree_h * 0.06],
                [from[0] + dir * tree_h * 0.33, lerp(from[1], end_y, 0.55)],
                [from[0] + dir * tree_h * 0.35, end_y],
            ],
            60,
        );
        let bark = Brush {
            rough: 0.7,
            ..ACROSS
        };
        self.stroke(&fall, |u| lerp(radius * 0.55, 1.1, u.powf(0.8)), &bark);
        self.cascade_pads(&fall, 0.25, 0.98, 6, 0.17, tree_h);
    }

    /// A short, thick trunk that arches over and sweeps down as one long crown.
    fn semi_cascade(&mut self, tree_h: f64) {
        let radius = (tree_h * 0.062).max(3.0);
        let path: Vec<Point> = [
            (0.0, 0.0, false),
            (-0.03, 0.1, true),
            (0.02, 0.2, true),
            (0.1, 0.3, true),
            (0.24, 0.37, true),
            (0.42, 0.36, true),
            (0.6, 0.27, true),
            (0.74, 0.12, true),
            (0.84, -0.06, true),
        ]
        .into_iter()
        .map(|(x, y, stray)| {
            [
                if stray {
                    x + self.rng.range(-0.03, 0.03)
                } else {
                    x
                },
                y,
            ]
        })
        .collect();
        let ctrl = self.ctrl(&path, tree_h, self.origin);
        let trunk = spline(&ctrl, 200);
        let girth = Girth {
            base: radius,
            taper: 0.72,
            power: 0.55,
            flare: 0.5,
            decay: 20.0,
            least: 1.3,
        };
        let share = self.rng.range(0.2, if self.wild { 0.8 } else { 0.55 });
        let rope = Brush {
            clip_base: true,
            moss: 0.35,
            moss_until: Some(0.08),
            rough: 0.9,
            ..UPRIGHT
        };
        let rest = Brush {
            rough: 0.6,
            shari: Some(Shari {
                from: 0.05,
                to: 0.3,
                side: -self.dir,
            }),
            ..ACROSS
        };
        self.rope_stroke(&trunk, girth, share, &rope, &rest);
        self.surface_roots(radius);
        // the crown rides the arch: big pads near the roots, smaller to the tip
        let dense = self.rng.range(0.75, 1.3);
        let n = 6 + (self.rng.next() * 3.0) as usize;
        for i in 0..n {
            let f = i as f64 / (n - 1) as f64;
            let [tx, ty] = along(&trunk, lerp(0.3, 0.97, f));
            let size = tree_h * 0.2 * (1.0 - 0.5 * f) * dense;
            let pad = Pad {
                x: tx + self.rng.range(-0.2, 0.2) * size,
                y: ty - size * 0.35,
                rx: size,
                ry: size * 0.46,
            };
            self.stroke(&[[tx, ty], [pad.x, pad.y + pad.ry * 0.5]], |_| 0.9, &UPRIGHT);
            self.pads.push(pad);
            if self.rng.next() < 0.45 * dense {
                let x = tx + self.rng.range(-0.4, 0.4) * size;
                self.pads.push(Pad {
                    x,
                    y: ty - size * 0.95,
                    rx: size * 0.8,
                    ry: size * 0.38,
                });
            }
            if f > 0.4 && self.rng.next() < 0.4 {
                self.pads.push(Pad {
                    x: tx + self.dir * size * 0.2,
                    y: ty + size * 0.55,
                    rx: size * 0.6,
                    ry: size * 0.28,
                });
            }
        }
        let end = along(&trunk, 0.99);
        self.pads.push(Pad {
            x: end[0],
            y: end[1] - tree_h * 0.02,
            rx: tree_h * 0.12 * dense,
            ry: tree_h * 0.06 * dense,
        });
    }

    /// Paint every pad of leaves, and note where leaves can fall from.
    fn foliage_pads(&mut self, lower_first: bool) -> Vec<(i32, i32)> {
        // Upper pads first, so a lower one sits in front of the one above it; a
        // dome goes the other way.
        let mut pads = std::mem::take(&mut self.pads);
        pads.sort_by(|a, b| {
            if lower_first {
                b.y.total_cmp(&a.y)
            } else {
                a.y.total_cmp(&b.y)
            }
        });
        let mut sources = Vec::new();
        for pad in pads {
            self.pad(pad, &mut sources);
        }
        sources
    }

    /// A row of lobes: a scalloped top and a flatter underside.
    fn pad(&mut self, pad: Pad, sources: &mut Vec<(i32, i32)>) {
        let ramp = self.ramp;
        let hi = (ramp.len() - 1) as f64;
        let edge_seed = self.seed + 31.0;
        let Pad { x: cx, y: cy, .. } = pad;
        let rx = pad.rx.max(3.0);
        let ry = pad.ry.max(2.0);
        let n = clamp(round(rx / (ry * 0.95)), 3.0, 8.0) as usize;
        let lobes: Vec<Pad> = (0..n)
            .map(|i| {
                let u = (i as f64 / (n - 1) as f64) * 2.0 - 1.0;
                let x = cx + u * rx * 0.66 + self.rng.range(-0.04, 0.04) * rx;
                let y = cy - ry * (0.2 * (1.0 - u * u) + self.rng.range(-0.06, 0.16));
                let lrx = rx * self.rng.range(0.34, 0.44);
                let lry = ry * (0.62 + 0.3 * (1.0 - u * u) + self.rng.range(0.0, 0.14));
                Pad {
                    x,
                    y,
                    rx: lrx,
                    ry: lry,
                }
            })
            .collect();
        let x0 = (cx - rx * 1.15).floor() as i32;
        let x1 = (cx + rx * 1.15).ceil() as i32;
        let y0 = (cy - ry * 1.6).floor() as i32;
        let y1 = (cy + ry * 1.1).ceil() as i32;
        let bw = (x1 - x0 + 1) as usize;
        let mut mask = vec![false; bw * (y1 - y0 + 1) as usize];
        let spot = |x: i32, y: i32| (y - y0) as usize * bw + (x - x0) as usize;

        let torn = if self.ragged { 1.05 } else { 0.55 };
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (xf, yf) = (f64::from(x), f64::from(y));
                let edge = 1.0 + (noise2(xf * 0.5 + edge_seed, yf * 0.5) - 0.5) * torn;
                mask[spot(x, y)] = lobes.iter().any(|l| {
                    let dx = (xf + 0.5 - l.x) / l.rx;
                    let under = yf + 0.5 > l.y;
                    let dy = (yf + 0.5 - l.y) / if under { l.ry * 0.68 } else { l.ry };
                    dx * dx + dy * dy < edge
                });
            }
        }
        let inside = |x: i32, y: i32| x >= x0 && x <= x1 && y >= y0 && y <= y1 && mask[spot(x, y)];

        // where this pad sits over an earlier one, the one behind goes into
        // shadow just beneath its lower edge
        for y in y0..=y1 {
            for x in x0..=x1 {
                if !inside(x, y) || inside(x, y + 1) {
                    continue;
                }
                for k in 1..=3 {
                    if let Some(behind) = self.foliage.at(x, y + k)
                        && !inside(x, y + k)
                    {
                        let dim = mix(behind.color, ramp[ramp.len() - 1], 0.6 - f64::from(k) * 0.1);
                        self.foliage.set(x, y + k, dim, Kind::Leaf);
                    }
                }
            }
        }

        for y in y0..=y1 {
            for x in x0..=x1 {
                if !inside(x, y) {
                    continue;
                }
                let (xf, yf) = (f64::from(x), f64::from(y));
                let u = (xf + 0.5 - cx) / rx;
                let v = (yf + 0.5 - cy) / ry;
                let mut lit = -(u * 0.35 + v * 0.55); // 1 upper left, -1 lower right
                if let Some(c) = self.dome {
                    // light across the whole dome
                    lit = lit * 0.55
                        - (((xf + 0.5 - c.x) / c.rx) * 0.3 + ((yf + 0.5 - c.y) / c.ry) * 0.75) * 0.6;
                }
                let mut tone = 3.2 - lit * 2.3
                    + (noise2(xf * 0.38 + edge_seed, yf * 0.5) - 0.5) * 2.2
                    + (noise2(xf * 1.1 + edge_seed, yf * 1.1) - 0.5) * 0.7;
                let open = !inside(x, y - 1);
                let under = !inside(x, y + 1) || !inside(x, y + 2);
                if open {
                    tone -= 1.1; // the top edge catches the light
                }
                if under {
                    tone += 1.5; // the underside is in shade
                }
                let r = self.rng.next();
                if r < 0.04 {
                    tone -= 1.3; // single bright leaves
                } else if r < 0.065 {
                    tone += 1.1;
                } else if r < 0.072 && !open && !under {
                    tone = hi; // a dark gap
                }
                self.foliage.set(x, y, pick(&ramp, round(tone)), Kind::Leaf);
                if !inside(x, y + 1) && self.rng.next() < 0.05 {
                    sources.push((x, y + 1));
                }
                let rim = !inside(x - 1, y) || !inside(x + 1, y) || open || !inside(x, y + 1);
                if self.ragged && rim && self.rng.next() < 0.07 {
                    // a leaf standing proud of the clump, away from its middle
                    let out_x = if xf < cx { -2 } else { 2 };
                    let out_y = if yf < cy { -1 } else { 1 };
                    let color = pick(&ramp, round(tone));
                    let (lx, ly) = (x + out_x, y + out_y);
                    for (dx, dy) in [(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)] {
                        self.foliage.set(lx + dx, ly + dy, color, Kind::Leaf);
                    }
                }
            }
        }
    }
}
