//! A maple grown in the open: a short, thick trunk that divides low down into
//! limbs which climb, arch outward and fork again and again, under a broad,
//! rounded crown of ragged leaf clumps.
//!
//! Unlike the bonsai it stands in the ground, with no rock, among its own
//! fallen leaves.

use std::f64::consts::PI;

use super::{
    ACROSS, Brush, Crown, Form, GRASS, Girth, Grower, Pad, Point, Ramp, Rope, Roots, Tree,
    UPRIGHT, Wobble, along, clamp, lerp, pick, quad, round, spline,
};
use crate::bonsai::grid::{Grid, Kind};
use crate::bonsai::noise::Rng;

/// A limb narrower than this much of the picture gets no twigs: there are not
/// the pixels to tell them from the leaves.
const TWIGS_FROM: f64 = 100.0;

/// The ellipse the crown fills.
#[derive(Clone, Copy)]
struct Dome {
    x: f64,
    y: f64,
    rx: f64,
    ry: f64,
}

impl Dome {
    /// A point at these shares of the way from the middle to the rim.
    fn at(self, across: f64, down: f64) -> Point {
        [self.x + across * self.rx, self.y + down * self.ry]
    }

    /// `p`, drawn back toward the middle if it is further out than `limit`.
    fn hold(self, p: Point, limit: f64) -> Point {
        let (u, v) = ((p[0] - self.x) / self.rx, (p[1] - self.y) / self.ry);
        let out = u.hypot(v);
        if out <= limit {
            p
        } else {
            self.at(u * limit / out, v * limit / out)
        }
    }
}

/// Grow a maple on a `w` by `h` pixel picture.
pub fn grow(w: usize, h: usize, ramp: Ramp, rng: &mut Rng) -> Tree {
    let (wf, hf) = (w as f64, h as f64);
    let seed = rng.next() * 500.0;
    let dir = if rng.next() < 0.5 { -1.0 } else { 1.0 };

    let ground_h = clamp(round(hf * 0.09), 5.0, 18.0);
    let ground_top = hf - ground_h;
    let foot_row = ground_top + 2.0;

    let mut g = Grower {
        rng,
        ramp,
        ragged: true,
        base: Grid::new(w, h),
        foliage: Grid::new(w, h),
        grass: Grid::new(w, h),
        radii: vec![0.0; w * h],
        rock_top: vec![None; w],
        pads: Vec::new(),
        dome: None,
        seed,
        dir,
        form: Form::Moyogi,
        wild: false,
        ground_top,
        foot_row,
        origin: [wf / 2.0, ground_top],
        roots: Roots {
            n: 0,
            thick: 1.0,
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
    let crown = g.maple_tree(wf, hf);
    g.litter(crown.x, crown.rx);

    // grass never grows over wood
    for (blade, under) in g.grass.cells.iter_mut().zip(&g.base.cells) {
        if under.is_some_and(|p| p.kind == Kind::Wood) {
            *blade = None;
        }
    }

    g.dome = Some(Crown {
        x: crown.x,
        y: crown.y,
        rx: crown.rx,
        ry: crown.ry,
    });
    // from the bottom up, so each clump sits in front of the one below
    let mut sources = g.foliage_pads(true);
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

impl Grower<'_> {
    /// The roots, the trunk, its limbs and every clump of leaves.
    fn maple_tree(&mut self, wf: f64, hf: f64) -> Dome {
        let ground = self.ground_top;
        // room above for the clumps that stand over the top of the crown
        let tree_h = (self.foot_row - (hf * 0.09).max(3.0)).min(wf);
        let x = wf / 2.0 + self.rng.range(-0.03, 0.03) * wf;
        let lean = self.rng.range(-0.05, 0.05) * tree_h;
        let fork_h = tree_h * self.rng.range(0.25, 0.32);
        let top = self.foot_row - tree_h;
        let ry = tree_h * self.rng.range(0.34, 0.39);
        let crown = Dome {
            x: x + lean,
            y: top + ry * 1.08,
            rx: (tree_h * self.rng.range(0.58, 0.68)).min(wf * 0.42),
            ry,
        };

        // ---- the trunk, flaring into roots along the ground
        let radius = (tree_h * 0.05).max(1.5);
        self.origin = [x, ground];
        self.roots = Roots {
            n: 5 + self.rng.below(3),
            thick: 1.0,
            lift: 0.1,
        };
        self.surface_roots(radius);
        let bend = self.rng.range(-0.025, 0.025) * tree_h;
        let trunk = spline(
            &[
                [x, self.foot_row],
                [x + lean * 0.15 + bend, self.foot_row - fork_h * 0.5],
                [x + lean * 0.5, self.foot_row - fork_h],
            ],
            40,
        );
        let girth = Girth {
            base: radius,
            taper: 0.22,
            power: 1.0,
            flare: 0.7,
            decay: 7.0,
            least: 1.4,
        };
        let bark = Brush {
            rough: 0.9,
            clip_base: true,
            ..UPRIGHT
        };
        self.stroke(&trunk, |u| girth.at(u), &bark);

        // ---- the limbs: they leave the trunk steeply, then arch outward
        let limbs = 4 + self.rng.below(3);
        for i in 0..limbs {
            let spread = (i as f64 / (limbs - 1) as f64) * 2.0 - 1.0;
            let angle = spread * 1.2 + self.rng.range(-0.14, 0.14); // from upright
            // the outer limbs leave lower down
            let from = 1.0 - spread.abs() * self.rng.range(0.05, 0.24);
            let start = along(&trunk, from);
            let reach = self.rng.range(0.66, 0.86);
            let tip = crown.at(angle.sin() * reach, -angle.cos() * reach + 0.1);
            let wander = tree_h * 0.035;
            let low = [
                lerp(start[0], tip[0], 0.2) + self.rng.range(-wander, wander),
                lerp(start[1], tip[1], 0.42),
            ];
            let high = [
                lerp(start[0], tip[0], 0.55) + self.rng.range(-wander, wander),
                lerp(start[1], tip[1], 0.8) + self.rng.range(-wander, wander),
            ];
            let path = spline(&[start, low, high, tip], 48);
            // the ones nearest upright carry on the trunk and are the stoutest
            let stout = self.rng.range(0.5, 0.6) + (1.0 - spread.abs()) * 0.14;
            let r0 = (girth.at(from) * stout).max(1.0);
            let wood = Brush {
                rough: 0.5,
                ..UPRIGHT
            };
            self.stroke(&path, |u| lerp(r0, (r0 * 0.22).max(0.6), u), &wood);
            self.clump(tip, crown, 0.2);
            self.boughs(&path, r0, crown, wf);
        }

        // ---- a few clumps to close the top, leaving gaps the wood shows through
        for _ in 0..9 {
            let across = self.rng.range(-0.85, 0.85);
            let down = self.rng.range(-0.88, 0.0);
            if across.hypot(down) < 0.92 {
                self.clump(crown.at(across, down), crown, 0.18);
            }
        }

        // ---- tufts round the foot, and a few flowers
        let mut gx = (x - radius * 5.0).floor();
        while gx <= x + radius * 5.0 {
            if self.rng.next() < 0.45 {
                let tall = 1.0 + (self.rng.next() * 3.0).floor();
                let mut k = 0.0;
                while k < tall {
                    self.blade(gx, ground - k, pick(&GRASS, 1.0 + k));
                    k += 1.0;
                }
            }
            gx += 1.0;
        }
        crown
    }

    /// The side branches of one limb, each ending in leaves.
    fn boughs(&mut self, limb: &[Point], r0: f64, crown: Dome, wf: f64) {
        let mut side = if self.rng.next() < 0.5 { -1.0 } else { 1.0 };
        for share in [0.36, 0.58, 0.78] {
            let t = share + self.rng.range(-0.06, 0.06);
            let from = along(limb, t);
            let ahead = along(limb, (t + 0.08).min(1.0));
            let heading = (ahead[1] - from[1]).atan2(ahead[0] - from[0]);
            side = -side;
            let angle = heading + side * self.rng.range(0.55, 1.05);
            let len = crown.rx * self.rng.range(0.24, 0.42) * (1.15 - t * 0.5);
            // they reach for the light, so each tip lifts a little
            let end = crown.hold(
                [
                    from[0] + angle.cos() * len,
                    from[1] + angle.sin() * len - len * 0.2,
                ],
                0.92,
            );
            let mid = [
                lerp(from[0], end[0], 0.5),
                lerp(from[1], end[1], 0.5) - len * 0.12,
            ];
            let thick = (lerp(r0, r0 * 0.22, t) * 0.65).max(0.6);
            let path = quad(from, mid, end, 24);
            self.stroke(&path, |u| lerp(thick, 0.55, u), &ACROSS);
            self.clump(end, crown, 0.16);

            if wf >= TWIGS_FROM {
                let at = along(&path, self.rng.range(0.35, 0.65));
                let turn = angle - side * self.rng.range(0.7, 1.3);
                let short = len * self.rng.range(0.35, 0.55);
                let tip = crown.hold(
                    [
                        at[0] + turn.cos() * short,
                        at[1] + turn.sin() * short - short * 0.25,
                    ],
                    0.95,
                );
                self.stroke(&[at, tip], |u| lerp(thick * 0.6, 0.55, u), &ACROSS);
                self.clump(tip, crown, 0.11);
            }
        }
    }

    /// A clump of leaves about `size` of the crown's half width across.
    fn clump(&mut self, at: Point, crown: Dome, size: f64) {
        let rx = crown.rx * size * self.rng.range(0.78, 1.2);
        let ry = rx * self.rng.range(0.55, 0.72);
        self.pads.push(Pad {
            x: at[0],
            y: at[1] - ry * 0.2,
            rx,
            ry,
        });
    }

    /// Fallen leaves lying in the grass under the crown.
    fn litter(&mut self, x: f64, rx: f64) {
        let top = self.ground_top;
        let mut gx = (x - rx * 1.15).floor();
        while gx <= x + rx * 1.15 {
            // thickest near the trunk
            let near = 1.0 - ((gx - x) / (rx * 1.15)).abs();
            if self.rng.next() < 0.1 + near * 0.4 {
                let y = top + (self.rng.next() * PI).floor();
                let color = self.ramp[2 + self.rng.below(4)];
                self.put(gx, y, color, Kind::Leaf);
                if self.rng.next() < 0.5 {
                    self.put(gx + 1.0, y, color, Kind::Leaf);
                }
                // no blade stands over a leaf that has just come to rest
                let (cx, cy) = (gx as i32, y as i32);
                if let Some(i) = self.grass.index(cx, cy) {
                    self.grass.cells[i] = None;
                }
            }
            gx += 1.0;
        }
    }
}
