//! The bonsai in real pixels, through the kitty graphics protocol.
//!
//! Three layers, so that a frame costs only what moved:
//!
//! - the ground, rock and wood, one picture that is sent and left alone;
//! - the leaves and grass over it, in tiles, each resent when it changes;
//! - the falling leaves, a few tiny pictures that are only moved about.

use super::Species;
use super::garden::{Garden, Packed, colour_of};
use super::grid::{Tone, mix};
use super::grow::Ramp;
use crate::border::kitty;
use crate::color::Rgb;
use crate::config::Config;

/// Ids from here up are this program's bonsai.
const ID: u32 = 0x0AF1_0000;
const BASE_ID: u32 = ID;
const TILE_ID: u32 = ID + 1;
const SPRITE_ID: u32 = ID + 200;

/// A tile of the moving layer, in cells.
const TILE: (usize, usize) = (5, 2);
/// Enough for the largest picture the bonsai grows.
const MOST_TILES: usize = 128;
/// Falling leaves on screen at once, at most.
pub const MOST_LEAVES: usize = 40;
/// Four shapes of leaf, each in four colours and one faded for the ground.
const SHAPES: usize = 4;
const TONES: usize = 5;

/// How far under the text each layer sits.
const BASE_Z: i32 = -4;
const MOVING_Z: i32 = -3;
const LEAF_Z: i32 = -2;

/// Where a falling leaf was last put: its picture, and its screen pixel.
type Spot = (u32, usize, usize);

/// What a pictured garden has on the screen.
pub struct Pictures {
    cols: usize,
    rows: usize,
    cell: (usize, usize),
    /// Screen pixels to each side of one pixel of the picture.
    zoom: usize,
    /// The moving layer as last sent, empty before the first time.
    sent: Vec<Packed>,
    /// The garden's clock when it was.
    sent_at: f64,
    leaves: Vec<Option<Spot>>,
}

impl Pictures {
    pub fn new(cols: usize, rows: usize, cell: (usize, usize)) -> Self {
        // Chunky pixels, as Nozomi draws them, and more so on a dense screen.
        let zoom = ((cell.1 + 5) / 10).clamp(2, 6);
        Self {
            cols,
            rows,
            cell,
            zoom,
            sent: Vec::new(),
            sent_at: 0.0,
            leaves: vec![None; MOST_LEAVES],
        }
    }

    /// The picture's size in its own pixels, covering all of its cells.
    pub fn grid(&self) -> (usize, usize) {
        (
            (self.cols * self.cell.0).div_ceil(self.zoom),
            (self.rows * self.cell.1).div_ceil(self.zoom),
        )
    }

    /// Screen pixels of a part of a layer: `w` by `h` of them from `(x, y)`.
    fn paint(
        &self,
        layer: &[Packed],
        (x, y): (usize, usize),
        (w, h): (usize, usize),
        cfg: &Config,
    ) -> Vec<u8> {
        let across = self.grid().0;
        let mut rgba = vec![0u8; w * h * 4];
        for (row, line) in rgba.chunks_exact_mut(w * 4).enumerate() {
            let from = (y + row) / self.zoom * across;
            for (col, out) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let p = layer[from + (x + col) / self.zoom];
                if p != 0 {
                    let Rgb(r, g, b) = cfg.tone(colour_of(p));
                    *out = [r, g, b, 255];
                }
            }
        }
        rgba
    }

    /// Whether any picture pixel under this screen area differs between the
    /// two layers, or, with no second layer, is there at all.
    fn differs(
        &self,
        new: &[Packed],
        old: Option<&[Packed]>,
        (x, y): (usize, usize),
        (w, h): (usize, usize),
    ) -> bool {
        let across = self.grid().0;
        let (x0, x1) = (x / self.zoom, (x + w).div_ceil(self.zoom));
        (y / self.zoom..(y + h).div_ceil(self.zoom)).any(|row| {
            let span = row * across + x0..row * across + x1;
            match old {
                Some(old) => new[span.clone()] != old[span],
                None => new[span].iter().any(|&p| p != 0),
            }
        })
    }

    /// A leaf of one shape and colour, as a picture of its own.
    fn sprite(
        &self,
        species: Species,
        shape: usize,
        colour: Tone,
        cfg: &Config,
    ) -> (usize, usize, Vec<u8>) {
        // Nozomi's four: a tiny flower, a square, a leaf on its side, a speck.
        const PARTS: [&[&str]; SHAPES] = [
            &[" # ", "###", " # "],
            &["##", "##"],
            &["##"],
            &["#"],
        ];
        // A maple's: broad, tilted, on its side, and a speck far off.
        const MAPLE: [&[&str]; SHAPES] = [
            &["  #  ", "# # #", "#####", " ### ", "  #  "],
            &["#  # ", " ####", " ### ", "#### ", " #  #"],
            &["  ## ", "#####", " ### ", "  #  "],
            &[" # ", "###", " # "],
        ];
        let (art, u) = match species {
            Species::Bonsai => (PARTS[shape], self.zoom),
            // Drawn finer, so that the points of the leaf can be told apart.
            Species::Maple => (MAPLE[shape], (self.zoom / 2).max(1)),
        };
        let (w, h) = (art[0].len() * u, art.len() * u);
        let [r, g, b] = colour.map(|v| v.round() as u8);
        let Rgb(r, g, b) = cfg.tone(Rgb(r, g, b));
        let mut rgba = vec![0u8; w * h * 4];
        for (i, out) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if art[i / w / u].as_bytes()[i % w / u] == b'#' {
                *out = [r, g, b, 255];
            }
        }
        (w, h, rgba)
    }

    fn sprites(&self, species: Species, ramp: Ramp, cfg: &Config, out: &mut String) {
        for shape in 0..SHAPES {
            for tone in 0..TONES {
                // The last is a leaf gone dull on the ground.
                let colour = if tone + 1 < TONES {
                    ramp[2 + tone]
                } else {
                    mix(ramp[5], [10.0, 16.0, 23.0], 0.3)
                };
                let (w, h, rgba) = self.sprite(species, shape, colour, cfg);
                let id = SPRITE_ID + (shape * TONES + tone) as u32;
                kitty::transmit(out, id, w, h, &rgba);
            }
        }
    }

    pub fn send(
        &mut self,
        garden: &Garden,
        all: bool,
        cfg: &Config,
        out: &mut String,
        goto: impl Fn(&mut String, usize, usize),
    ) {
        let all = all || self.sent.is_empty();
        // A redraw between frames has nothing new to show.
        if !all && garden.clock == self.sent_at {
            return;
        }
        let (cw, ch) = self.cell;

        if all {
            let size = (self.cols * cw, self.rows * ch);
            let rgba = self.paint(garden.base(), (0, 0), size, cfg);
            goto(out, 0, 0);
            kitty::show(out, BASE_ID, size.0, size.1, &rgba, BASE_Z);
            // Sending a picture again takes its copies off the screen.
            self.sprites(garden.species(), garden.ramp(), cfg, out);
            self.leaves.fill(None);
        }

        let moving = garden.moving();
        let across = self.cols.div_ceil(TILE.0);
        for ty in 0..self.rows.div_ceil(TILE.1) {
            for tx in 0..across {
                let n = ty * across + tx;
                if n >= MOST_TILES {
                    break;
                }
                let (col, row) = (tx * TILE.0, ty * TILE.1);
                let at = (col * cw, row * ch);
                let size = (
                    TILE.0.min(self.cols - col) * cw,
                    TILE.1.min(self.rows - row) * ch,
                );
                let old = (!all).then_some(self.sent.as_slice());
                if old.is_some() && !self.differs(&moving, old, at, size) {
                    continue;
                }
                let id = TILE_ID + n as u32;
                if self.differs(&moving, None, at, size) {
                    let rgba = self.paint(&moving, at, size, cfg);
                    goto(out, col, row);
                    kitty::show(out, id, size.0, size.1, &rgba, MOVING_Z);
                } else if old.is_some() {
                    kitty::delete(out, id);
                }
            }
        }
        self.sent = moving;
        self.sent_at = garden.clock;

        for slot in 0..MOST_LEAVES {
            let new = garden.leaves.get(slot).and_then(|leaf| {
                let tone = if leaf.rest.is_some() {
                    TONES - 1
                } else {
                    leaf.tone
                };
                let x = (leaf.x.max(0.0) * self.zoom as f64) as usize;
                let y = (leaf.y.max(0.0) * self.zoom as f64) as usize;
                let id = SPRITE_ID + (leaf.shape * TONES + tone) as u32;
                (x < self.cols * cw && y < self.rows * ch).then_some((id, x, y))
            });
            let old = self.leaves[slot];
            if old == new {
                continue;
            }
            if let Some((id, ..)) = old
                && new.is_none_or(|n| n.0 != id)
            {
                kitty::lift(out, id, slot + 1);
            }
            if let Some((id, x, y)) = new {
                goto(out, x / cw, y / ch);
                kitty::put(out, id, slot + 1, x % cw, y % ch, LEAF_Z);
            }
            self.leaves[slot] = new;
        }
    }
}

/// Take every picture of a bonsai off the screen and out of the terminal.
pub fn clear(out: &mut String) {
    kitty::delete(out, BASE_ID);
    for n in 0..MOST_TILES as u32 {
        kitty::delete(out, TILE_ID + n);
    }
    for n in 0..(SHAPES * TONES) as u32 {
        kitty::delete(out, SPRITE_ID + n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bonsai::{Event, FormChoice};

    fn cfg() -> Config {
        Config {
            color: true,
            ..Config::default()
        }
    }

    fn garden() -> Garden {
        Garden::pictured(FormChoice::default(), 7, 56, 20, (9, 19))
    }

    fn send(garden: &mut Garden, all: bool) -> String {
        let mut out = String::new();
        garden.send(all, &cfg(), &mut out, |out, col, row| {
            // The move is checked here, where every one of them passes.
            assert!(col < 56 && row < 20, "off the art: {col},{row}");
            out.push_str("<go>");
        });
        out
    }

    #[test]
    fn the_picture_has_far_more_pixels_than_the_text_one() {
        let (w, h) = garden().size();
        assert!(w >= 200 && h >= 150, "{w}x{h}");
        assert!(w * 2 >= 56 * 9 && h * 2 >= 20 * 19, "does not cover its cells");
    }

    #[test]
    fn its_rows_of_text_are_the_room_it_shows_through() {
        let lines = garden().lines(&cfg());
        assert_eq!(lines.len(), 20);
        assert!(lines.iter().all(String::is_empty));
    }

    #[test]
    fn the_first_send_is_everything() {
        let out = send(&mut garden(), false);
        assert!(out.contains(&format!("i={BASE_ID},p=1,z={BASE_Z}")), "no base");
        assert!(out.contains(&format!("i={SPRITE_ID},")), "no leaf shapes");
        assert!(out.contains(&format!("z={MOVING_Z}")), "no leaves");
        assert!(out.contains("q=2"));
    }

    #[test]
    fn nothing_is_sent_between_frames() {
        let mut g = garden();
        send(&mut g, true);
        assert_eq!(send(&mut g, false), "");
    }

    #[test]
    fn a_frame_sends_far_less_than_everything_and_never_the_base() {
        let mut g = garden();
        let whole = send(&mut g, true).len();
        g.react(Event::Failure);
        let mut most = 0;
        for phase in 1..40 {
            g.advance(phase, 1.0 / 12.0);
            let out = send(&mut g, false);
            assert!(!out.contains(&format!("i={BASE_ID},")), "base resent");
            most = most.max(out.len());
        }
        assert!(most > 0 && most < whole, "{most} of {whole}");
    }

    #[test]
    fn leaves_are_moved_without_sending_their_pixels_again() {
        let mut g = garden();
        send(&mut g, true);
        g.react(Event::Failure);
        g.advance(1, 0.1);
        let out = send(&mut g, false);
        assert!(out.contains("a=p,i="), "no leaf placed");
        // Only sprites are sent without being shown.
        assert!(!out.contains("a=t,"), "pixels of a leaf resent");
    }

    #[test]
    fn clearing_takes_every_id_it_can_have_used() {
        let mut out = String::new();
        clear(&mut out);
        let mut g = garden();
        for part in send(&mut g, true).split("\x1b_G").skip(1) {
            if let Some(id) = part
                .split([',', ';', '\x1b'])
                .find_map(|k| k.strip_prefix("i="))
            {
                assert!(out.contains(&format!("i={id},")), "{id} is left behind");
            }
        }
    }

    #[test]
    fn it_survives_the_smallest_and_largest_cells() {
        for cell in [(1, 1), (5, 10), (20, 40), (40, 90)] {
            for (cols, rows) in [(1, 1), (7, 3), (60, 20)] {
                let mut g = Garden::pictured(FormChoice::default(), 3, cols, rows, cell);
                let mut out = String::new();
                g.react(Event::Failure);
                for phase in 1..4 {
                    g.advance(phase, 0.1);
                    g.send(false, &cfg(), &mut out, |_, _, _| {});
                }
                assert!(!out.is_empty());
            }
        }
    }
}
