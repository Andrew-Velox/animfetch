//! The bonsai: an animation grown from a seed instead of read from frames.
//!
//! - [`mod@grow`]: the trees: the bonsai, ported from Nozomi, and the maple
//! - [`garden`]: what moves, and how it is drawn as text
//! - [`pictures`]: the same as real pixels, on a terminal that shows them
//! - [`grid`], [`noise`]: what both are built on

mod garden;
mod grid;
mod grow;
mod noise;
mod pictures;

use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer};

use crate::border::kitty;
use crate::color::Rgb;
use crate::config::{BorderRender, Choice, Config};

pub use garden::{Event, Garden};
pub use pictures::clear as clear_pictures;

/// The name it goes by among the animations.
pub const NAME: &str = "bonsai";

/// The maple, grown in the open.
pub const MAPLE: &str = "maple";

/// Every animation that is grown, each by its name.
pub const GROWN: [(&str, Species); 2] = [(NAME, Species::Bonsai), (MAPLE, Species::Maple)];

/// What kind of tree grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Species {
    #[default]
    Bonsai,
    Maple,
}

impl Species {
    /// The leaves it wears unless others are asked for.
    pub fn own_leaves(self) -> Leaves {
        match self {
            Species::Bonsai => Leaves::Pine,
            Species::Maple => Leaves::Maple,
        }
    }
}

/// What colour the leaves are: every palette Nozomi has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaves {
    Pine,
    Juniper,
    Matcha,
    Mint,
    Maple,
    Autumn,
    Gold,
    Sakura,
    Blush,
    Rose,
    Peach,
    Coral,
    Lavender,
    Violet,
    Sky,
    White,
}

impl Leaves {
    /// The light, middle and deep `0xrrggbb` the tones are mixed between.
    fn anchors(self) -> [u32; 3] {
        match self {
            Leaves::Pine => [0xe6f6d8, 0x5c9e4a, 0x1c4424],
            Leaves::Juniper => [0xe0f5ee, 0x4f9e86, 0x164a3e],
            Leaves::Matcha => [0xeaf6d4, 0x86b848, 0x35591a],
            Leaves::Mint => [0xe2fff0, 0x4cc796, 0x1a6a48],
            Leaves::Maple => [0xffe3d3, 0xe5532f, 0x66150f],
            Leaves::Autumn => [0xfff0c8, 0xe89a2b, 0x733a0c],
            Leaves::Gold => [0xfff4d2, 0xe0ae4c, 0x74500f],
            Leaves::Sakura => [0xffe6f2, 0xfb74b2, 0x8f2a5a],
            Leaves::Blush => [0xfff0f3, 0xf08ea6, 0x8c3a52],
            Leaves::Rose => [0xffd9e2, 0xf2587e, 0x7a1f3a],
            Leaves::Peach => [0xffeadb, 0xf29a70, 0x8a3d1e],
            Leaves::Coral => [0xffe2da, 0xf26b52, 0x7c2418],
            Leaves::Lavender => [0xf2e8ff, 0xa98be0, 0x4b3290],
            Leaves::Violet => [0xf1e0ff, 0x9a58dc, 0x4a1a86],
            Leaves::Sky => [0xe4f2ff, 0x5aa4ee, 0x1f4f86],
            Leaves::White => [0xffffff, 0xf3b6cd, 0xa04b6c],
        }
    }
}

/// What `bonsai_leaves` asks for: a palette, or the tree's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeavesChoice(pub Option<Leaves>);

impl Choice for LeavesChoice {
    const WORDS: &'static [(&'static str, Self)] = &[
        ("auto", LeavesChoice(None)),
        ("pine", LeavesChoice(Some(Leaves::Pine))),
        ("juniper", LeavesChoice(Some(Leaves::Juniper))),
        ("matcha", LeavesChoice(Some(Leaves::Matcha))),
        ("mint", LeavesChoice(Some(Leaves::Mint))),
        ("maple", LeavesChoice(Some(Leaves::Maple))),
        ("autumn", LeavesChoice(Some(Leaves::Autumn))),
        ("gold", LeavesChoice(Some(Leaves::Gold))),
        ("sakura", LeavesChoice(Some(Leaves::Sakura))),
        ("blush", LeavesChoice(Some(Leaves::Blush))),
        ("rose", LeavesChoice(Some(Leaves::Rose))),
        ("peach", LeavesChoice(Some(Leaves::Peach))),
        ("coral", LeavesChoice(Some(Leaves::Coral))),
        ("lavender", LeavesChoice(Some(Leaves::Lavender))),
        ("violet", LeavesChoice(Some(Leaves::Violet))),
        ("sky", LeavesChoice(Some(Leaves::Sky))),
        ("white", LeavesChoice(Some(Leaves::White))),
    ];
}

impl LeavesChoice {
    /// The leaf colour closest in hue to `colour`, so a tree can take after a
    /// palette it was not made for. A colour with hardly any hue gets pine.
    pub fn nearest(colour: Rgb) -> Self {
        let Some(wanted) = hue(colour) else {
            return LeavesChoice(Some(Leaves::Pine));
        };
        let apart = |leaves: Leaves| {
            let [_, middle, _] = leaves.anchors();
            let [_, r, g, b] = middle.to_be_bytes();
            let d = (hue(Rgb(r, g, b)).unwrap_or(0.0) - wanted).abs();
            d.min(360.0 - d)
        };
        Self::WORDS
            .iter()
            .filter_map(|(_, choice)| choice.0)
            // Its middle tone is pink, whatever it is called.
            .filter(|&leaves| leaves != Leaves::White)
            .min_by(|&a, &b| apart(a).total_cmp(&apart(b)))
            .map_or_else(Self::default, |leaves| LeavesChoice(Some(leaves)))
    }
}

/// The hue in degrees, or `None` for a grey or near it.
fn hue(Rgb(r, g, b): Rgb) -> Option<f32> {
    let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
    let high = r.max(g).max(b);
    let span = high - r.min(g).min(b);
    if span < 24.0 {
        return None;
    }
    let sixth = if high == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if high == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    Some(sixth * 60.0)
}

impl<'de> Deserialize<'de> for LeavesChoice {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        Self::from_word(&word).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown leaf colour: {word} ({})", Self::list()))
        })
    }
}

/// Which tree to grow: its kind, its style and its leaves.
#[derive(Debug, Clone, Copy, Default)]
pub struct Variety {
    pub species: Species,
    /// A bonsai's style. A maple has only its own.
    pub form: FormChoice,
    pub leaves: LeavesChoice,
}

impl Variety {
    /// The leaves it will wear.
    pub fn wears(self) -> Leaves {
        self.leaves.0.unwrap_or(self.species.own_leaves())
    }
}

impl From<FormChoice> for Variety {
    fn from(form: FormChoice) -> Self {
        Self {
            form,
            ..Self::default()
        }
    }
}

/// Columns for each row of art: the ground runs wide under a squarish tree.
const COLS_PER_ROW: usize = 3;

/// The largest picture it grows, in cells. More only spreads the same tree
/// over more grass, and costs more to repaint.
pub const SIZE: (usize, usize) = (60, 20);

/// The classic styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Informal upright: an S-curved trunk.
    Moyogi,
    /// Formal upright: straight, in tiers.
    Chokkan,
    /// Slanting.
    Shakan,
    /// Windswept: everything streams to one side.
    Fukinagashi,
    /// Twin trunk.
    Sokan,
    /// Broom: a straight trunk under a round crown.
    Hokidachi,
    /// On a slab of stone, with roots gripping it.
    Ishitsuki,
    /// Spiral: a thick trunk twisted like rope.
    Nejikan,
    /// Semi-cascade: a sweeping crown over thick roots.
    Hankengai,
    /// Cascade.
    Kengai,
    /// Literati: tall, thin, bare.
    Bunjin,
}

const FORMS: [Form; 11] = [
    Form::Moyogi,
    Form::Chokkan,
    Form::Shakan,
    Form::Fukinagashi,
    Form::Sokan,
    Form::Hokidachi,
    Form::Ishitsuki,
    Form::Nejikan,
    Form::Hankengai,
    Form::Kengai,
    Form::Bunjin,
];

/// What `bonsai_form` asks for: one style, or any of them with a trunk of its
/// own invention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FormChoice(pub Option<Form>);

impl Choice for FormChoice {
    const WORDS: &'static [(&'static str, Self)] = &[
        ("random", FormChoice(None)),
        ("moyogi", FormChoice(Some(Form::Moyogi))),
        ("chokkan", FormChoice(Some(Form::Chokkan))),
        ("shakan", FormChoice(Some(Form::Shakan))),
        ("fukinagashi", FormChoice(Some(Form::Fukinagashi))),
        ("sokan", FormChoice(Some(Form::Sokan))),
        ("hokidachi", FormChoice(Some(Form::Hokidachi))),
        ("ishitsuki", FormChoice(Some(Form::Ishitsuki))),
        ("nejikan", FormChoice(Some(Form::Nejikan))),
        ("hankengai", FormChoice(Some(Form::Hankengai))),
        ("kengai", FormChoice(Some(Form::Kengai))),
        ("bunjin", FormChoice(Some(Form::Bunjin))),
    ];
}

impl<'de> Deserialize<'de> for FormChoice {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let word = String::deserialize(d)?;
        Self::from_word(&word).ok_or_else(|| {
            serde::de::Error::custom(format!("unknown bonsai form: {word} ({})", Self::list()))
        })
    }
}

/// Which tree is on screen, kept so that a resize regrows the same one.
#[derive(Debug, Default)]
pub struct Planting {
    seed: Cell<Option<u32>>,
    pictures: Cell<bool>,
    species: Species,
}

impl Planting {
    /// A tree of this kind, its seed not yet chosen.
    pub fn of(species: Species) -> Self {
        Self {
            species,
            ..Self::default()
        }
    }

    pub fn species(&self) -> Species {
        self.species
    }

    /// The seed in use. The first call settles it: the one asked for, or a new
    /// one for `0`.
    pub fn seed(&self, asked: u32) -> u32 {
        let seed = self.seed.get().unwrap_or(match asked {
            0 => fresh_seed(0),
            seed => seed,
        });
        self.seed.set(Some(seed));
        seed
    }

    /// Settle how it is drawn: in real pixels where `cfg` asks for them, or
    /// leaves it to the terminal and this one shows pictures, so long as there
    /// is a terminal to draw on and colour to draw in.
    pub fn draw_for(&self, cfg: &Config, terminal: bool) {
        let wanted = match cfg.bonsai_render {
            BorderRender::Auto => kitty::supported(),
            BorderRender::Image => true,
            BorderRender::Cells => false,
        };
        self.pictures.set(wanted && terminal && cfg.color);
    }

    pub fn pictures(&self) -> bool {
        self.pictures.get()
    }

    /// Choose another tree.
    pub fn replant(&self) {
        let old = self.seed.get().unwrap_or(0);
        self.seed.set(Some(fresh_seed(old)));
    }
}

/// A seed nobody chose, never `0` and never `avoid`.
fn fresh_seed(avoid: u32) -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    // SplitMix64, so that clocks a tick apart give unrelated trees.
    let mut z = nanos ^ u64::from(std::process::id()) << 32;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let mut seed = (z ^ (z >> 31)) as u32;
    while seed == 0 || seed == avoid {
        seed = seed.wrapping_add(1);
    }
    seed
}

/// The cells the picture takes of a box this large.
pub fn fit(max_w: usize, max_h: usize) -> (usize, usize) {
    let h = max_h.min(SIZE.1).max(1);
    let w = max_w.min(h * COLS_PER_ROW).max(1);
    // In a narrow box, shorter rather than a tree squeezed thin.
    (w, h.min((w / 2).max(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_asked_for_is_the_seed_used_until_replanted() {
        let planting = Planting::default();
        assert_eq!(planting.seed(7), 7);
        assert_eq!(planting.seed(7), 7);

        planting.replant();
        let next = planting.seed(7);
        assert_ne!(next, 7, "replanting must change the tree");
        assert_eq!(planting.seed(7), next, "and then keep it");
    }

    #[test]
    fn a_seed_left_to_chance_stays_put() {
        let planting = Planting::default();
        let first = planting.seed(0);
        assert_ne!(first, 0);
        assert_eq!(planting.seed(0), first, "a resize must not change the tree");
    }

    #[test]
    fn every_form_has_its_word() {
        for form in FORMS {
            let choice = FormChoice(Some(form));
            assert_eq!(FormChoice::from_word(choice.word()), Some(choice));
        }
        assert_eq!(FormChoice::WORDS.len(), FORMS.len() + 1);
    }

    #[test]
    fn every_leaf_colour_has_a_word_that_reads_back() {
        assert_eq!(LeavesChoice::WORDS.len(), 17);
        for (word, choice) in LeavesChoice::WORDS {
            assert_eq!(choice.word(), *word);
        }
    }

    #[test]
    fn the_nearest_leaves_go_by_hue() {
        let nearest = |r, g, b| LeavesChoice::nearest(Rgb(r, g, b)).word();
        assert_eq!(nearest(0xe5, 0x53, 0x2f), "maple");
        assert_eq!(nearest(0xfb, 0x74, 0xb2), "sakura");
        assert_eq!(nearest(0x9a, 0x58, 0xdc), "violet");
        assert_eq!(nearest(0x5a, 0xa4, 0xee), "sky");
        assert_eq!(nearest(0x80, 0x80, 0x84), "pine");
        // Pale colours, as a generated palette gives, still have a hue.
        assert_ne!(nearest(0xcd, 0xe8, 0xb0), "white");
    }

    #[test]
    fn each_tree_wears_its_own_leaves_until_told_otherwise() {
        for (_, species) in GROWN {
            let own = Variety {
                species,
                ..Variety::default()
            };
            assert_eq!(own.wears(), species.own_leaves());
            let told = Variety {
                leaves: LeavesChoice(Some(Leaves::Sky)),
                ..own
            };
            assert_eq!(told.wears(), Leaves::Sky);
        }
    }

    #[test]
    fn the_picture_stays_inside_the_box_it_is_given() {
        for max_w in 1..90 {
            for max_h in 1..40 {
                let (w, h) = fit(max_w, max_h);
                assert!(w >= 1 && h >= 1);
                assert!(w <= max_w && h <= max_h, "{w}x{h} in {max_w}x{max_h}");
                assert!(w <= SIZE.0 && h <= SIZE.1);
            }
        }
        assert_eq!(fit(56, 20), (56, 20));
    }
}
