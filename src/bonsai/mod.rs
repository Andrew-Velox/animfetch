//! The bonsai: an animation grown from a seed instead of read from frames.
//!
//! - [`mod@grow`]: the tree itself, ported from Nozomi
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

use crate::config::Choice;

pub use garden::{Event, Garden};
pub use pictures::clear as clear_pictures;

/// The name it goes by among the animations.
pub const NAME: &str = "bonsai";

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
}

impl Planting {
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

    /// Draw it in real pixels: the terminal shows pictures.
    pub fn show_pictures(&self) {
        self.pictures.set(true);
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
