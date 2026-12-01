//! A grown tree in the wind: leaves rippling, grass leaning, leaves falling,
//! and how all of it becomes lines of half blocks.

use super::grid::{Grid, Kind};
use super::grow::{Ramp, grow, leaf_ramp, maple};
use super::noise::{Rng, noise2};
use super::pictures::{MOST_LEAVES, Pictures};
use super::{FORMS, Species, Variety};
use crate::color::{RESET, Rgb};
use crate::config::Config;

/// Back to the terminal's own background, leaving the foreground alone.
const NO_BACKGROUND: &str = "\x1b[49m";

/// Seconds a ripple is felt before it has died away.
const RIPPLE_LIFE: f64 = 2.5;

/// Something that happened, for the tree to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A command finished well: a breeze.
    Success,
    /// A command failed: leaves are shaken loose.
    Failure,
    /// A command finished, how it went unknown: a breeze.
    Finished,
}

/// A breeze that wanders, with the occasional gust.
struct Wind {
    /// The steady part, positive blowing right.
    steady: f64,
    /// The gust on top, `0` when there is none.
    gust: f64,
    age: f64,
    duration: f64,
    peak: f64,
    /// Seconds until the next gust of its own.
    next: f64,
}

impl Wind {
    fn update(&mut self, clock: f64, dt: f64, rng: &mut Rng) {
        self.next -= dt;
        if self.next <= 0.0 {
            self.blow(rng.range(0.5, 0.9), rng);
            self.next = rng.range(12.0, 26.0);
        }
        self.gust = 0.0;
        if self.duration > 0.0 {
            self.age += dt;
            if self.age >= self.duration {
                self.duration = 0.0;
            } else {
                let phase = (std::f64::consts::PI * self.age / self.duration).sin();
                self.gust = phase * phase * self.peak;
            }
        }
        self.steady = (noise2(clock * 0.08, 3.1) * 1.2 - 0.35) * 0.5;
    }

    fn blow(&mut self, peak: f64, rng: &mut Rng) {
        self.age = 0.0;
        self.duration = rng.range(2.5, 4.0);
        self.peak = peak;
    }
}

/// A shudder spreading through the leaves from one spot.
struct Ripple {
    x: f64,
    y: f64,
    start: f64,
    amp: f64,
    dir: f64,
}

/// A pixel packed into a word: what it is in the top byte, its colour below,
/// and `0` for nothing there.
pub type Packed = u32;

const WOOD: u32 = 1;
const LEAF: u32 = 2;
const GROUND: u32 = 3;

pub fn kind_of(p: Packed) -> u32 {
    p >> 24
}

pub fn colour_of(p: Packed) -> Rgb {
    Rgb((p >> 16) as u8, (p >> 8) as u8, p as u8)
}

fn pack(color: [f64; 3], kind: Kind) -> Packed {
    let [r, g, b] = color.map(|v| v.round().clamp(0.0, 255.0) as u32);
    let kind = match kind {
        Kind::Wood => WOOD,
        Kind::Leaf => LEAF,
        Kind::Ground => GROUND,
    };
    kind << 24 | r << 16 | g << 8 | b
}

fn layer(grid: &Grid) -> Vec<Packed> {
    grid.cells
        .iter()
        .map(|c| c.map_or(0, |p| pack(p.color, p.kind)))
        .collect()
}

pub struct Leaf {
    pub x: f64,
    pub y: f64,
    vx: f64,
    fall: f64,
    sway: f64,
    phase: f64,
    /// Which of the four leaf colours.
    pub tone: usize,
    /// Which of the four shapes, on a picture fine enough to have shapes.
    pub shape: usize,
    /// Seconds left on the ground, or `None` while falling.
    pub rest: Option<f64>,
}

/// One blade-pixel of grass: where it is, and how far up its blade.
struct Blade {
    x: i32,
    y: i32,
    colour: Packed,
    /// `0` at the root to `1` at the tip.
    up: f64,
    /// Nothing of the blade is above it.
    tip: bool,
}

/// A tree and everything about it that moves. Sizes and places are in the
/// picture's own pixels: two to a cell as text, many more as a picture.
pub struct Garden {
    w: usize,
    h: usize,
    /// The rows of cells it takes.
    rows: usize,
    /// The ground, the rock and the wood.
    base: Vec<Packed>,
    foliage: Vec<Packed>,
    grass: Vec<Blade>,
    sources: Vec<(i32, i32)>,
    ground_row: i32,
    /// The box the foliage lives in, grown by how far it can be pushed.
    crown: [i32; 4],
    /// Where on the foliage layer there are leaves, to start ripples from.
    leafy: Vec<(i32, i32)>,
    /// How much finer than a text picture this one is, never below `1`.
    scale: f64,
    /// Randomness for the movement, apart from the tree's own.
    rng: Rng,
    pub clock: f64,
    /// The frame last moved to.
    phase: usize,
    wind: Wind,
    ripples: Vec<Ripple>,
    next_ripple: f64,
    pub leaves: Vec<Leaf>,
    /// Leaves owed to the air: a fraction builds up until it is a whole one.
    owed: f64,
    /// Set when it is shown as pictures and not as text.
    pub pictures: Option<Pictures>,
    /// The colours of its leaves.
    ramp: Ramp,
    species: Species,
}

impl Garden {
    /// Grow the tree `seed` names into `cols` by `rows` cells of text.
    pub fn new(variety: impl Into<Variety>, seed: u32, cols: usize, rows: usize) -> Self {
        let (cols, rows) = (cols.max(1), rows.max(1));
        Self::grown(variety.into(), seed, cols, rows * 2, rows)
    }

    /// The same as a picture, for cells of `cell` pixels.
    pub fn pictured(
        variety: impl Into<Variety>,
        seed: u32,
        cols: usize,
        rows: usize,
        cell: (usize, usize),
    ) -> Self {
        let pictures = Pictures::new(cols.max(1), rows.max(1), cell);
        let (w, h) = pictures.grid();
        let mut garden = Self::grown(variety.into(), seed, w, h, rows.max(1));
        garden.pictures = Some(pictures);
        garden
    }

    fn grown(variety: Variety, seed: u32, w: usize, h: usize, rows: usize) -> Self {
        let mut rng = Rng::new(seed);
        let ramp = leaf_ramp(variety.wears());
        let tree = match variety.species {
            Species::Bonsai => {
                let (style, wild) = match variety.form.0 {
                    Some(style) => (style, false),
                    None => (FORMS[rng.below(FORMS.len())], true),
                };
                grow(w, h, style, wild, ramp, &mut rng)
            }
            Species::Maple => maple::grow(w, h, ramp, &mut rng),
        };

        let leafy: Vec<(i32, i32)> = (0..tree.foliage.h)
            .flat_map(|y| (0..tree.foliage.w).map(move |x| (x, y)))
            .filter(|&(x, y)| tree.foliage.at(x, y).is_some())
            .collect();
        let scale = (h as f64 / 40.0).max(1.0);
        let margin = 4;
        let crown = leafy.iter().fold(
            [i32::MAX, i32::MAX, i32::MIN, i32::MIN],
            |[x0, y0, x1, y1], &(x, y)| {
                [
                    x0.min(x - margin),
                    y0.min(y),
                    x1.max(x + margin),
                    y1.max(y),
                ]
            },
        );

        let mut grass = Vec::new();
        for x in 0..tree.grass.w {
            let mut y = tree.grass.h - 1;
            while y >= 0 {
                let mut top = y;
                while tree.grass.at(x, top).is_some() {
                    top -= 1;
                }
                let tall = f64::from(y - top);
                for row in top + 1..=y {
                    if let Some(p) = tree.grass.at(x, row) {
                        grass.push(Blade {
                            x,
                            y: row,
                            colour: pack(p.color, p.kind),
                            up: (f64::from(y) + 0.5 - f64::from(row)) / tall,
                            tip: row == top + 1,
                        });
                    }
                }
                y = top - 1;
            }
        }

        let mut motion = Rng::new(seed ^ 0x9e37_79b9);
        let next = motion.range(4.0, 10.0);
        Self {
            w,
            h,
            rows,
            base: layer(&tree.base),
            foliage: layer(&tree.foliage),
            grass,
            sources: tree.sources,
            ground_row: tree.ground_row,
            crown,
            leafy,
            scale,
            rng: motion,
            clock: 0.0,
            phase: 0,
            wind: Wind {
                steady: 0.0,
                gust: 0.0,
                age: 0.0,
                duration: 0.0,
                peak: 0.0,
                next,
            },
            ripples: Vec::new(),
            next_ripple: 0.4,
            leaves: Vec::new(),
            owed: 0.0,
            pictures: None,
            ramp,
            species: variety.species,
        }
    }

    pub fn ramp(&self) -> Ramp {
        self.ramp
    }

    pub fn species(&self) -> Species {
        self.species
    }

    /// The rows of cells it takes.
    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn is_pictured(&self) -> bool {
        self.pictures.is_some()
    }

    /// The picture's size in its own pixels.
    #[cfg(test)]
    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// What never moves.
    pub fn base(&self) -> &[Packed] {
        &self.base
    }

    /// Whether leaves are big enough to have shapes.
    fn fine(&self) -> bool {
        self.scale > 1.5
    }

    /// Move on by `dt` seconds if `phase` is a new frame. Says whether it was,
    /// so a redraw prompted by a keypress costs nothing here.
    pub fn advance(&mut self, phase: usize, dt: f64) -> bool {
        if phase == self.phase {
            return false;
        }
        self.phase = phase;
        self.clock += dt;
        self.wind.update(self.clock, dt, &mut self.rng);
        self.stir(dt);
        self.drop_leaves(dt);
        true
    }

    /// Answer something that happened.
    pub fn react(&mut self, event: Event) {
        match event {
            Event::Success | Event::Finished => {
                self.wind.blow(1.0, &mut self.rng);
                for _ in 0..3 {
                    self.ripple(2.0);
                }
                self.shed(2);
            }
            Event::Failure => {
                for _ in 0..6 {
                    self.ripple(3.0);
                }
                self.shed(8 + self.w / 6);
            }
        }
    }

    /// Start a ripple somewhere in the leaves.
    fn ripple(&mut self, amp: f64) {
        if self.leafy.is_empty() {
            return;
        }
        if self.ripples.len() >= 6 {
            self.ripples.remove(0);
        }
        let (x, y) = self.leafy[self.rng.below(self.leafy.len())];
        let amp = amp * self.rng.range(0.8, 1.2);
        let dir = if self.rng.next() < 0.5 { -1.0 } else { 1.0 };
        self.ripples.push(Ripple {
            x: f64::from(x),
            y: f64::from(y),
            start: self.clock,
            amp,
            dir,
        });
    }

    /// Now and then a puff of air catches a bit of the crown, more often in a
    /// wind.
    fn stir(&mut self, dt: f64) {
        let clock = self.clock;
        self.ripples.retain(|r| clock - r.start < RIPPLE_LIFE);
        self.next_ripple -= dt;
        if self.next_ripple <= 0.0 {
            let strength = self.wind.steady.abs() + self.wind.gust;
            self.next_ripple = (0.5 + self.rng.next()) / (0.8 * (0.6 + 1.6 * strength));
            self.ripple(1.8);
        }
    }

    /// A leaf coming loose from somewhere under the crown.
    fn loose(&mut self) -> Option<Leaf> {
        if self.sources.is_empty() {
            return None;
        }
        let (x, y) = self.sources[self.rng.below(self.sources.len())];
        let scale = self.scale;
        Some(Leaf {
            x: f64::from(x),
            y: f64::from(y),
            vx: 0.0,
            fall: self.rng.range(3.0, 7.0) * scale,
            sway: self.rng.range(1.0, 4.0) * scale,
            phase: self.rng.range(0.0, std::f64::consts::TAU),
            tone: self.rng.below(4),
            shape: self.rng.below(4),
            rest: None,
        })
    }

    /// The most leaves in the air and on the ground after something shook them.
    fn most(&self) -> usize {
        (12 + self.w / 3).min(MOST_LEAVES)
    }

    /// Shake `count` leaves loose at once.
    fn shed(&mut self, count: usize) {
        for _ in 0..count {
            if self.leaves.len() >= self.most() {
                break;
            }
            if let Some(mut leaf) = self.loose() {
                leaf.vx = self.rng.range(-9.0, 9.0) * self.scale;
                self.leaves.push(leaf);
            }
        }
    }

    fn drop_leaves(&mut self, dt: f64) {
        // One every second or two on a small tree, more on a wide one.
        self.owed += (0.3 + self.w as f64 / 150.0) * dt;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            if self.leaves.len() < (4 + self.w / 8).min(MOST_LEAVES)
                && let Some(leaf) = self.loose()
            {
                self.leaves.push(leaf);
            }
        }

        let ground = f64::from(self.ground_row);
        let width = self.w as f64;
        let push = (self.wind.steady + self.wind.gust) * 10.0 * self.scale;
        let ease = 1.0 - (-dt * 1.7).exp();
        let rng = &mut self.rng;
        self.leaves.retain_mut(|leaf| {
            if let Some(left) = &mut leaf.rest {
                *left -= dt;
                return *left > 0.0;
            }
            leaf.phase += 2.5 * dt;
            let drift = push + leaf.phase.sin() * leaf.sway;
            leaf.vx += (drift - leaf.vx) * ease;
            leaf.x = (leaf.x + leaf.vx * dt).rem_euclid(width);
            leaf.y += leaf.fall * dt;
            if leaf.y >= ground {
                leaf.y = ground;
                leaf.rest = Some(rng.range(2.0, 6.0));
            }
            true
        });
    }

    /// How many pixels sideways the leaves shown at `(x, y)` have been pushed.
    fn leaf_shift(&self, x: i32, y: i32) -> i32 {
        let (x, y) = (f64::from(x), f64::from(y));
        let ground = f64::from(self.ground_row).max(1.0);
        // A gust leans the whole crown, the top more than the foot.
        let mut shift = 0.0;
        if self.wind.gust > 0.0 {
            let height = ((ground - y) / ground).max(0.0);
            let flutter = 0.9 + 0.6 * (self.clock * 6.0 - y / self.scale * 0.25).sin();
            shift += self.wind.gust * flutter * height;
        }

        let reach = (self.w as f64 / 9.0).max(5.0);
        for r in &self.ripples {
            let (dx, dy) = ((x - r.x).abs(), (y - r.y).abs());
            if dx > reach * 1.5 || dy > reach * 2.0 {
                continue;
            }
            // It arrives later the farther away it is.
            let u = self.clock - r.start - dx / (40.0 * self.scale) - dy / (30.0 * self.scale);
            if u > 0.0 {
                let near = (-(dx * dx) / (reach * reach) - dy / (reach * 1.8)).exp();
                shift += r.dir * r.amp * near * (-u * 1.7).exp() * (u * 9.0).sin();
            }
        }
        shift.round() as i32
    }

    /// The same for a pixel of grass: one slow swell rolls over the meadow.
    fn grass_shift(&self, blade: &Blade) -> i32 {
        let x = f64::from(blade.x);
        let strength = self.wind.steady.abs() + self.wind.gust;
        if !self.fine() {
            // Only a tip has room to move.
            if !blade.tip {
                return 0;
            }
            let swell = (self.clock * 1.6 + x * 0.2).sin();
            return (swell * (0.3 + strength * 0.7)).round() as i32;
        }
        // Every blade bends by its own height, so the whole meadow waves.
        let wave = (self.clock * 1.6 + x * 0.03).sin() * 0.85
            + (self.clock * 3.3 + x * 0.11).sin() * 0.25;
        let gust = 0.75 + 1.4 * strength.min(1.0);
        let lean = (self.wind.steady + self.wind.gust).clamp(-1.0, 1.0);
        (1.5 * blade.up.powf(1.1) * (wave * gust * 0.7 + lean * 0.9)).round() as i32
    }

    /// What moves, on its own: the grass, and the leaves of the tree over it.
    pub fn moving(&self) -> Vec<Packed> {
        let mut out = vec![0; self.w * self.h];
        let (w, h) = (self.w as i32, self.h as i32);
        let moving = self.clock > 0.0;

        for blade in &self.grass {
            let shift = if moving { self.grass_shift(blade) } else { 0 };
            let x = blade.x + shift;
            if x >= 0 && x < w {
                out[(blade.y * w + x) as usize] = blade.colour;
            }
        }

        // Pushed a block at a time on a fine picture: the same look, for a
        // fraction of the sums.
        let block = if self.fine() { 3 } else { 1 };
        let [x0, y0, x1, y1] = self.crown;
        let (x0, y0, x1, y1) = (x0.max(0), y0.max(0), x1.min(w - 1), y1.min(h - 1));
        for by in (y0..=y1).step_by(block) {
            for bx in (x0..=x1).step_by(block) {
                let half = block as i32 / 2;
                let shift = if moving {
                    self.leaf_shift(bx + half, by + half)
                } else {
                    0
                };
                for y in by..(by + block as i32).min(y1 + 1) {
                    for x in bx..(bx + block as i32).min(x1 + 1) {
                        // Looked up from where it is shown rather than pushed
                        // there, so a ripple never tears holes in the crown.
                        let from = x - shift;
                        if from >= 0 && from < w {
                            let leaf = self.foliage[(y * w + from) as usize];
                            if leaf != 0 {
                                out[(y * w + x) as usize] = leaf;
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Everything as one layer, falling leaves and all.
    fn flat(&self) -> Vec<Packed> {
        let mut out = self.base.clone();
        for (under, over) in out.iter_mut().zip(self.moving()) {
            if over != 0 {
                *under = over;
            }
        }
        let ramp = self.ramp;
        for leaf in &self.leaves {
            let (x, y) = (leaf.x.round() as usize, leaf.y.round() as usize);
            if x < self.w && y < self.h {
                out[y * self.w + x] = pack(ramp[1 + leaf.tone], Kind::Leaf);
            }
        }
        out
    }

    /// One string per row of cells. A pictured garden's rows are blank: they
    /// are the room the picture shows through.
    pub fn lines(&self, cfg: &Config) -> Vec<String> {
        if self.is_pictured() {
            return vec![String::new(); self.rows];
        }
        let picture = self.flat();
        let at = |x: usize, y: usize| Some(picture[y * self.w + x]).filter(|&p| p != 0);
        (0..self.rows)
            .map(|row| {
                let pair = |x: usize| (at(x, row * 2), at(x, row * 2 + 1));
                // Trailing blanks are left off, as the other animations do.
                let end = (0..self.w)
                    .rev()
                    .find(|&x| {
                        let (a, b) = pair(x);
                        a.is_some() || b.is_some()
                    })
                    .map_or(0, |x| x + 1);
                if cfg.color {
                    coloured((0..end).map(pair), cfg)
                } else {
                    (0..end).map(pair).map(plain).collect()
                }
            })
            .collect()
    }

    /// Add to `out` what has changed in the pictures, or `all` of them. `goto`
    /// writes the move to a cell of the art.
    pub fn send(
        &mut self,
        all: bool,
        cfg: &Config,
        out: &mut String,
        goto: impl Fn(&mut String, usize, usize),
    ) {
        let Some(mut pictures) = self.pictures.take() else {
            return;
        };
        pictures.send(self, all, cfg, out, goto);
        self.pictures = Some(pictures);
    }
}

/// Without colour a block would say nothing, so each cell is a character for
/// what is in it.
fn plain((top, bottom): (Option<Packed>, Option<Packed>)) -> char {
    let has = |kind| [top, bottom].iter().flatten().any(|&p| kind_of(p) == kind);
    if has(WOOD) {
        '#'
    } else if has(LEAF) {
        '&'
    } else {
        match (top, bottom) {
            (Some(_), Some(_)) => '.',
            (None, Some(_)) => '"',
            (Some(_), None) => '\'',
            (None, None) => ' ',
        }
    }
}

/// A row of half blocks, two pixels to a cell, naming a colour only where it
/// differs from the one already set.
fn coloured(cells: impl Iterator<Item = (Option<Packed>, Option<Packed>)>, cfg: &Config) -> String {
    let rgb = |p: Packed| cfg.tone(colour_of(p));
    let mut line = String::new();
    let (mut fg, mut bg): (Option<Rgb>, Option<Rgb>) = (None, None);

    for (top, bottom) in cells {
        let (glyph, front, back) = match (top.map(rgb), bottom.map(rgb)) {
            (None, None) => (' ', None, None),
            (Some(a), None) => ('▀', Some(a), None),
            (None, Some(b)) => ('▄', Some(b), None),
            (Some(a), Some(b)) if a == b => ('█', Some(a), None),
            (Some(a), Some(b)) => ('▀', Some(a), Some(b)),
        };
        match back {
            Some(colour) if bg != Some(colour) => colour.bg(&mut line),
            None if bg.is_some() => line.push_str(NO_BACKGROUND),
            _ => {}
        }
        bg = back;
        if let Some(colour) = front
            && fg != Some(colour)
        {
            colour.fg(&mut line);
            fg = Some(colour);
        }
        line.push(glyph);
    }
    if fg.is_some() || bg.is_some() {
        line.push_str(RESET);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bonsai::{FORMS, FormChoice, Leaves, LeavesChoice};
    use crate::color::strip_sgr;
    use crate::config::Choice;

    fn cfg(color: bool) -> Config {
        Config {
            color,
            ..Config::default()
        }
    }

    fn garden(seed: u32) -> Garden {
        Garden::new(FormChoice::default(), seed, 56, 20)
    }

    fn run(garden: &mut Garden, frames: usize) {
        let from = garden.phase;
        for phase in from + 1..=from + frames {
            garden.advance(phase, 1.0 / 12.0);
        }
    }

    #[test]
    fn every_form_grows_at_every_size_without_panicking() {
        // Bounds cross and curves collapse at the small end.
        let choices = FormChoice::WORDS.iter().map(|(_, c)| *c);
        for choice in choices {
            for (cols, rows) in [(1, 1), (2, 1), (5, 3), (12, 4), (24, 8), (60, 20)] {
                for seed in 1..6 {
                    let mut g = Garden::new(choice, seed, cols, rows);
                    g.react(Event::Failure);
                    run(&mut g, 3);
                    assert_eq!(g.lines(&cfg(true)).len(), rows);
                }
            }
        }
    }

    #[test]
    fn a_tree_has_wood_and_leaves_in_every_form() {
        for form in FORMS {
            let g = Garden::new(FormChoice(Some(form)), 3, 56, 20);
            let wood = g.base.iter().filter(|&&p| kind_of(p) == WOOD).count();
            assert!(wood > 20, "{form:?} has {wood} pixels of wood");
            assert!(g.leafy.len() > 60, "{form:?} has {} of leaves", g.leafy.len());
        }
    }

    #[test]
    fn a_seed_grows_the_same_tree_twice_and_another_grows_another() {
        let draw = |seed| garden(seed).lines(&cfg(true));
        assert_eq!(draw(11), draw(11));
        assert_ne!(draw(11), draw(12));
    }

    /// A tree of this kind in these leaves, as text.
    fn tree(species: Species, leaves: Leaves, seed: u32) -> Garden {
        let variety = Variety {
            species,
            leaves: LeavesChoice(Some(leaves)),
            ..Variety::default()
        };
        Garden::new(variety, seed, 56, 20)
    }

    #[test]
    fn a_leaf_colour_changes_the_leaves_and_nothing_else() {
        let (pine, maple) = (
            tree(Species::Bonsai, Leaves::Pine, 11),
            tree(Species::Bonsai, Leaves::Maple, 11),
        );

        // Wood and ground are untouched, and the leaves are where they were.
        assert_eq!(pine.base, maple.base);
        let shape = |g: &Garden| g.foliage.iter().map(|&p| p != 0).collect::<Vec<_>>();
        assert_eq!(shape(&pine), shape(&maple));

        for &p in maple.foliage.iter().filter(|&&p| p != 0) {
            let Rgb(r, green, b) = colour_of(p);
            assert!(r > green && r > b, "not red: {r} {green} {b}");
        }
        for &p in pine.foliage.iter().filter(|&&p| p != 0) {
            let Rgb(r, green, _) = colour_of(p);
            assert!(green >= r, "pine lost its green");
        }
    }

    #[test]
    fn a_maple_is_a_tree_of_its_own() {
        let bonsai = tree(Species::Bonsai, Leaves::Maple, 11);
        let maple = tree(Species::Maple, Leaves::Maple, 11);
        assert_ne!(bonsai.base, maple.base, "the same trunk");

        for seed in 1..40 {
            let g = tree(Species::Maple, Leaves::Maple, seed);
            let leaves = g.leafy.len();
            assert!(leaves > 250, "seed {seed}: only {leaves} pixels of leaves");

            // A trunk standing in the middle, from the ground well up.
            let wood: Vec<(usize, usize)> = (0..g.h)
                .flat_map(|y| (0..g.w).map(move |x| (x, y)))
                .filter(|&(x, y)| kind_of(g.base[y * g.w + x]) == WOOD)
                .collect();
            let middle = wood.iter().filter(|(x, _)| x.abs_diff(g.w / 2) <= 6);
            let (top, foot) = middle.fold((g.h, 0), |(a, b), &(_, y)| (a.min(y), b.max(y)));
            assert!(foot + 3 >= g.ground_row as usize, "seed {seed}: floating");
            assert!(foot - top >= g.h / 4, "seed {seed}: no trunk, {top}..{foot}");
        }
    }

    #[test]
    fn a_maple_grows_at_every_size_and_stays_itself_for_a_seed() {
        let variety = Variety {
            species: Species::Maple,
            ..Variety::default()
        };
        for (cols, rows) in [(1, 1), (2, 1), (5, 3), (12, 4), (24, 8), (60, 20)] {
            for seed in 1..8 {
                let mut g = Garden::new(variety, seed, cols, rows);
                g.react(Event::Failure);
                run(&mut g, 3);
                assert_eq!(g.lines(&cfg(true)).len(), rows);
                let mut big = Garden::pictured(variety, seed, cols, rows, (10, 20));
                run(&mut big, 2);
            }
        }
        let draw = |seed| Garden::new(variety, seed, 56, 20).lines(&cfg(true));
        assert_eq!(draw(3), draw(3));
        assert_ne!(draw(3), draw(4));
    }

    #[test]
    fn no_row_is_wider_than_the_picture() {
        let mut g = garden(5);
        g.react(Event::Success);
        for _ in 0..60 {
            run(&mut g, 1);
            for color in [true, false] {
                for line in g.lines(&cfg(color)) {
                    assert!(strip_sgr(&line).chars().count() <= 56, "{line:?}");
                }
            }
        }
    }

    #[test]
    fn without_colour_there_are_no_escapes() {
        let lines = garden(2).lines(&cfg(false));
        assert!(lines.iter().all(|l| !l.contains('\x1b')));
        let all = lines.join("");
        assert!(all.contains('#') && all.contains('&'), "{lines:#?}");
    }

    #[test]
    fn grey_has_no_hue_in_it() {
        let cfg = Config {
            color: true,
            gray: true,
            ..Config::default()
        };
        for line in garden(2).lines(&cfg) {
            for part in line.split("\x1b[").skip(1) {
                let Some(codes) = part.split('m').next() else {
                    continue;
                };
                let parts: Vec<&str> = codes.split(';').collect();
                if parts.len() == 5 {
                    assert!(parts[2] == parts[3] && parts[3] == parts[4], "{codes}");
                }
            }
        }
    }

    #[test]
    fn every_coloured_row_is_closed() {
        for line in garden(4).lines(&cfg(true)) {
            assert!(line.is_empty() || line.ends_with(RESET), "{line:?}");
        }
    }

    #[test]
    fn the_same_frame_twice_moves_nothing() {
        let mut g = garden(8);
        assert!(g.advance(1, 0.1));
        let clock = g.clock;
        assert!(!g.advance(1, 0.1));
        assert_eq!(g.clock, clock);
    }

    #[test]
    fn it_moves_over_time() {
        let mut g = garden(8);
        let still = g.lines(&cfg(true));
        let moved = (0..40).any(|_| {
            run(&mut g, 1);
            g.lines(&cfg(true)) != still
        });
        assert!(moved);
    }

    #[test]
    fn a_failure_shakes_more_leaves_loose_than_a_success() {
        let (mut good, mut bad) = (garden(9), garden(9));
        good.react(Event::Success);
        bad.react(Event::Failure);
        assert!(bad.leaves.len() > good.leaves.len());
        assert!(good.wind.duration > 0.0, "a success is a breeze");
    }

    #[test]
    fn fallen_leaves_are_cleared_away_and_never_pile_up() {
        let mut g = garden(10);
        for _ in 0..20 {
            g.react(Event::Failure);
            run(&mut g, 6);
        }
        assert!(g.leaves.len() <= 12 + 56 / 3);
        run(&mut g, 12 * 40);
        let ground = f64::from(g.ground_row);
        assert!(g.leaves.iter().all(|l| l.y <= ground));
        assert!(g.leaves.len() <= 4 + 56 / 8 + 1, "{}", g.leaves.len());
    }
}
