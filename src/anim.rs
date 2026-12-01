use std::fs;
use std::io;
use std::path::Path;

use crate::bonsai::{self, Planting};
use crate::color::{Rgb, Sgr};

pub const DEFAULT_NAME: &str = "cat-run";

include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

pub struct Frame {
    width: usize,
    height: usize,
    ink: Vec<bool>,
    art: Vec<(char, Option<Rgb>)>,
    hole: Vec<bool>,
}

impl Frame {
    fn parse(text: &str) -> Self {
        let height = text.lines().count();
        let width = text
            .lines()
            .map(|l| crate::color::strip_sgr(l).chars().count())
            .max()
            .unwrap_or(0);

        let mut ink = vec![false; width * height];
        let mut art = vec![(' ', None); width * height];
        for (y, line) in text.lines().enumerate() {
            let base = y * width;
            let mut x = 0usize;
            let mut fg: Option<Rgb> = None;
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                if c == '\x1b' {
                    let mut params = String::new();
                    let mut final_byte = '\0';
                    for c in chars.by_ref() {
                        if c.is_ascii_alphabetic() {
                            final_byte = c;
                            break;
                        }
                        params.push(c);
                    }
                    if final_byte == 'm' && params.starts_with('[') {
                        match crate::color::parse_sgr(&params[1..]) {
                            Sgr::Reset => fg = None,
                            Sgr::Fg(rgb) => fg = Some(rgb),
                            Sgr::Ignore => {}
                        }
                    }
                } else if x < width {
                    ink[base + x] = !c.is_whitespace();
                    art[base + x] = (c, fg);
                    x += 1;
                }
            }
        }

        let hole = Self::enclosed_holes(&ink, width, height);
        Self {
            width,
            height,
            ink,
            art,
            hole,
        }
    }

    fn enclosed_holes(ink: &[bool], width: usize, height: usize) -> Vec<bool> {
        if width == 0 || height == 0 {
            return Vec::new();
        }

        let border = (0..width)
            .flat_map(|x| [x, (height - 1) * width + x])
            .chain((0..height).flat_map(|y| [y * width, y * width + width - 1]));

        let mut outside = vec![false; width * height];
        let mut queue: Vec<usize> = Vec::new();
        for i in border {
            if !ink[i] && !outside[i] {
                outside[i] = true;
                queue.push(i);
            }
        }

        while let Some(i) = queue.pop() {
            for n in neighbors(i, width, height) {
                if !ink[n] && !outside[n] {
                    outside[n] = true;
                    queue.push(n);
                }
            }
        }

        let mut hole: Vec<bool> = (0..width * height)
            .map(|i| !ink[i] && !outside[i])
            .collect();
        Self::drop_specks(&mut hole, width, height);
        hole
    }

    const MIN_HOLE_CELLS: usize = 2;

    /// Erase enclosed regions smaller than [`Self::MIN_HOLE_CELLS`].
    fn drop_specks(hole: &mut [bool], width: usize, height: usize) {
        let mut seen = vec![false; width * height];
        let mut component = Vec::new();

        for start in 0..width * height {
            if !hole[start] || seen[start] {
                continue;
            }

            component.clear();
            let mut stack = vec![start];
            seen[start] = true;

            while let Some(i) = stack.pop() {
                component.push(i);
                for n in neighbors(i, width, height) {
                    if hole[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }

            if component.len() < Self::MIN_HOLE_CELLS {
                for &i in &component {
                    hole[i] = false;
                }
            }
        }
    }

    fn coverage(&self, ox: usize, oy: usize, out_w: usize, out_h: usize) -> f32 {
        let (x0, x1) = span(ox, out_w, self.width);
        let (y0, y1) = span(oy, out_h, self.height);

        let mut hits = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y * self.width + x;
                if self.hole[i] {
                    return 0.0;
                }
                hits += self.ink[i] as usize;
            }
        }
        hits as f32 / ((y1 - y0) * (x1 - x0)) as f32
    }

    pub fn scale(&self, out_w: usize, out_h: usize, ink: Ink<'_>) -> Vec<String> {
        if out_w == 0 || out_h == 0 || self.width == 0 || self.height == 0 {
            return Vec::new();
        }
        (0..out_h)
            .map(|oy| {
                let mut line = String::with_capacity(out_w * 8);

                let mut keep_len = 0usize;
                let mut open: Option<Rgb> = None;
                for ox in 0..out_w {
                    self.write_cell(&mut line, ox, oy, out_w, out_h, ink, &mut open);
                    if line.chars().last().is_some_and(|c| c != ' ') {
                        keep_len = line.len();
                    }
                }

                line.truncate(keep_len);
                if open.is_some() {
                    line.push_str(crate::color::RESET);
                }
                line
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn write_cell(
        &self,
        out: &mut String,
        ox: usize,
        oy: usize,
        out_w: usize,
        out_h: usize,
        ink: Ink<'_>,
        open: &mut Option<Rgb>,
    ) {
        match ink {
            Ink::Half => {
                let rows = out_h * 2;
                let solid = |y: usize| self.coverage(ox, y, out_w, rows) >= 0.5;

                match (solid(oy * 2), solid(oy * 2 + 1)) {
                    (true, true) => out.push('█'),
                    (true, false) => out.push('▀'),
                    (false, true) => out.push('▄'),
                    (false, false) => out.push(' '),
                }
            }
            Ink::Quad => {
                let (cols, rows) = (out_w * 2, out_h * 2);
                let solid = |x: usize, y: usize| self.coverage(x, y, cols, rows) >= 0.5;

                let (x, y) = (ox * 2, oy * 2);
                let bits = (solid(x, y) as usize) << 3
                    | (solid(x + 1, y) as usize) << 2
                    | (solid(x, y + 1) as usize) << 1
                    | (solid(x + 1, y + 1) as usize);
                out.push(QUADRANTS[bits]);
            }
            Ink::Raw { color } => {
                let (x0, x1) = span(ox, out_w, self.width);
                let (y0, y1) = span(oy, out_h, self.height);
                let (cx, cy) = ((x0 + x1 - 1) / 2, (y0 + y1 - 1) / 2);
                let mut pick: Option<(char, Option<Rgb>)> = None;
                let mut best = usize::MAX;
                for y in y0..y1 {
                    for x in x0..x1 {
                        if let Some(&(c, rgb)) = self.art.get(y * self.width + x)
                            && !c.is_whitespace()
                        {
                            let d = x.abs_diff(cx) + y.abs_diff(cy);
                            if d < best {
                                best = d;
                                pick = Some((c, rgb));
                            }
                        }
                    }
                }

                if let Some((c, rgb)) = pick {
                    let target = if color { rgb } else { None };
                    if *open != target {
                        if open.is_some() {
                            out.push_str(crate::color::RESET);
                        }
                        if let Some(rgb) = target {
                            rgb.fg(out);
                        }
                        *open = target;
                    }
                    out.push(c);
                } else {
                    out.push(' ');
                }
            }
            Ink::Ramp(ramp) => {
                debug_assert!(!ramp.is_empty());
                let top = (ramp.len() - 1) as f32;
                let coverage = self.coverage(ox, oy, out_w, out_h);
                out.push(ramp[(coverage * top).round() as usize]);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Ink<'a> {
    /// Two vertical samples per cell. Crisp, twice the vertical resolution.
    Half,
    /// 2x2 samples per cell. Double `Half` in both directions, which is what a
    /// detail two source columns wide needs.
    Quad,
    /// One sample per cell, mapped onto a density ramp by coverage.
    Ramp(&'a [char]),
    /// The characters exactly as authored, nearest-neighbour sampled. For art
    /// whose glyphs carry the picture, where a coverage mask discards it.
    Raw {
        /// Emit each cell's authored colour, when it has one.
        color: bool,
    },
}

/// Indexed by the four samples as bits: TL, TR, BL, BR.
const QUADRANTS: [char; 16] = [
    ' ', '▗', '▖', '▄', '▝', '▐', '▞', '▟', '▘', '▚', '▌', '▙', '▀', '▜', '▛', '█',
];

fn neighbors(i: usize, width: usize, height: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % width, i / width);
    // Backward steps are lazy: they underflow at the edge they guard.
    [
        (x > 0).then(|| i - 1),
        (x + 1 < width).then_some(i + 1),
        (y > 0).then(|| i - width),
        (y + 1 < height).then_some(i + width),
    ]
    .into_iter()
    .flatten()
}

fn span(i: usize, out_len: usize, src_len: usize) -> (usize, usize) {
    let start = i * src_len / out_len;
    let end = ((i + 1) * src_len).div_ceil(out_len).min(src_len);
    (start, end.max(start + 1))
}

pub struct Animation {
    /// Empty for an animation that is grown rather than read.
    pub frames: Vec<Frame>,
    pub width: usize,
    pub height: usize,
    /// Set for the bonsai: which tree it is.
    pub bonsai: Option<Planting>,
}

impl Animation {
    /// Take the colour out of every frame, once, rather than on every paint.
    pub fn grayscale(&mut self) {
        for frame in &mut self.frames {
            for (_, rgb) in &mut frame.art {
                *rgb = rgb.map(Rgb::gray);
            }
        }
    }

    fn from_texts(texts: impl IntoIterator<Item = String>) -> Option<Self> {
        let frames: Vec<Frame> = texts.into_iter().map(|t| Frame::parse(&t)).collect();
        if frames.is_empty() {
            return None;
        }

        let width = frames.iter().map(|f| f.width).max().unwrap_or(0);
        let height = frames.iter().map(|f| f.height).max().unwrap_or(0);

        Some(Self {
            frames,
            width,
            height,
            bonsai: None,
        })
    }

    pub fn load(dir: Option<&Path>, name: &str) -> io::Result<Self> {
        if let Some(dir) = dir {
            let path = dir.join(name);
            if path.is_dir()
                && let Some(anim) = Self::from_texts(read_frame_dir(&path)?)
            {
                return Ok(anim);
            }
        }

        if let Some((_, frames)) = BUNDLED.iter().find(|(n, _)| *n == name) {
            return Self::from_texts(frames.iter().map(|s| s.to_string()))
                .ok_or_else(|| io::Error::other("bundled animation is empty"));
        }

        if let Some(&(_, species)) = bonsai::GROWN.iter().find(|(n, _)| *n == name) {
            let (width, height) = bonsai::SIZE;
            return Ok(Self {
                frames: Vec::new(),
                width,
                height,
                bonsai: Some(Planting::of(species)),
            });
        }

        let where_ = dir.map_or_else(
            || "no animation directory is configured".to_string(),
            |d| format!("looked in {}", d.join(name).display()),
        );
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no animation named {name:?} ({where_}); try --list"),
        ))
    }

    pub fn fit(&self, max_w: usize, max_h: usize) -> (usize, usize) {
        if self.bonsai.is_some() {
            return bonsai::fit(max_w, max_h);
        }
        let by_width = max_w as f32 / self.width as f32;
        let by_height = max_h as f32 / self.height as f32;
        // Capped at 1:1: upscaling a mask gives chunkier blocks, not detail.
        let scale = by_width.min(by_height).min(1.0);

        let w = ((self.width as f32 * scale).round() as usize).clamp(1, max_w.max(1));
        let h = ((self.height as f32 * scale).round() as usize).clamp(1, max_h.max(1));
        (w, h)
    }
}

pub struct Entry {
    pub name: String,
    /// `0` for a grown animation, which has none.
    pub frames: usize,
    /// Whether its frames carry colours of their own.
    pub coloured: bool,
    /// Where it came from, or `None` when it is compiled into the binary.
    pub path: Option<std::path::PathBuf>,
}

/// The three sorts of animation, as the list of them is divided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Frames that carry colours of their own.
    Coloured,
    /// Frames of characters alone, coloured by the theme.
    Plain,
    /// Grown on the spot instead of read from frames.
    Trees,
}

impl Kind {
    /// In the order they are listed.
    pub const ALL: [Kind; 3] = [Kind::Coloured, Kind::Plain, Kind::Trees];

    /// What it is called, on screen and on the command line.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Coloured => "coloured",
            Kind::Plain => "plain",
            Kind::Trees => "trees",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Kind::Coloured => "Art with colours of its own",
            Kind::Plain => "Art that takes your theme's colours",
            Kind::Trees => "Trees grown on the spot, moving in the wind",
        }
    }

    /// The one to show for the whole sort, when none of it is in use.
    pub fn showpiece(self) -> &'static str {
        match self {
            Kind::Coloured => "dragon",
            Kind::Plain => DEFAULT_NAME,
            Kind::Trees => bonsai::MAPLE,
        }
    }
}

impl Entry {
    /// Which sort it is, by what is in it: your own art sorts itself the same
    /// way the built-in art does.
    pub fn kind(&self) -> Kind {
        match self {
            Entry { frames: 0, .. } => Kind::Trees,
            Entry { coloured: true, .. } => Kind::Coloured,
            _ => Kind::Plain,
        }
    }
}

pub fn list(dir: Option<&Path>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = BUNDLED
        .iter()
        .map(|(name, frames)| Entry {
            name: (*name).to_string(),
            frames: frames.len(),
            coloured: carries_colour(frames),
            path: None,
        })
        .collect();
    entries.extend(bonsai::GROWN.map(|(name, _)| Entry {
        name: name.to_string(),
        frames: 0,
        coloured: false,
        path: None,
    }));

    if let Some(dir) = dir
        && let Ok(read) = fs::read_dir(dir)
    {
        for path in read
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
        {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let texts = read_frame_dir(&path).unwrap_or_default();
            if texts.is_empty() {
                continue;
            }

            let entry = Entry {
                name: name.to_string(),
                frames: texts.len(),
                coloured: carries_colour(&texts),
                path: Some(path.clone()),
            };
            match entries.iter_mut().find(|e| e.name == name) {
                Some(existing) => *existing = entry,
                None => entries.push(entry),
            }
        }
    }

    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

/// Whether any of these frames holds a colour: an escape in the text.
fn carries_colour(frames: &[impl AsRef<str>]) -> bool {
    frames.iter().any(|f| f.as_ref().contains('\x1b'))
}

/// Every `.txt` in `dir`, sorted. Sorting defines frame order, so zero-pad.
fn read_frame_dir(dir: &Path) -> io::Result<Vec<String>> {
    let mut paths: Vec<_> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "txt"))
        .collect();
    paths.sort();

    paths.iter().map(fs::read_to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::strip_sgr;

    const RAMP: Ink<'static> = Ink::Ramp(&[' ', '░', '▒', '▓', '█']);

    #[test]
    fn spans_are_never_empty() {
        for out in 1..40usize {
            for src in 1..40usize {
                for i in 0..out {
                    let (a, b) = span(i, out, src);
                    assert!(b > a, "empty span for i={i} out={out} src={src}");
                    assert!(b <= src);
                }
            }
        }
    }

    #[test]
    fn solid_block_stays_solid_at_any_size() {
        let frame = Frame::parse("####\n####\n####\n####\n");
        for (w, h) in [(2, 2), (4, 4), (9, 7), (1, 1)] {
            let out = frame.scale(w, h, RAMP);
            assert_eq!(out.len(), h);
            assert!(
                out.iter().all(|l| l.chars().all(|c| c == '█')),
                "{w}x{h} produced {out:?}"
            );
        }
    }

    #[test]
    fn thin_stroke_survives_downscaling() {
        let mut rows = vec![vec!['.'; 8]; 8];
        for (i, row) in rows.iter_mut().enumerate() {
            row[i] = '#';
        }
        let text: String = rows
            .iter()
            .map(|r| r.iter().collect::<String>() + "\n")
            .collect();

        let text = text.replace('.', " ");
        let frame = Frame::parse(&text);

        let out = frame.scale(4, 4, RAMP);
        assert_eq!(out.len(), 4);
        assert!(
            out.iter().all(|l| l.chars().any(|c| c != ' ')),
            "stroke lost: {out:?}"
        );
    }

    #[test]
    fn blank_canvas_renders_empty_lines() {
        let frame = Frame::parse("    \n    \n");
        assert_eq!(
            frame.scale(2, 2, RAMP),
            vec!["".to_string(), "".to_string()]
        );
        assert_eq!(
            frame.scale(2, 2, Ink::Half),
            vec!["".to_string(), "".to_string()]
        );
    }

    #[test]
    fn quadrants_resolve_all_four_corners() {
        for (art, expected) in [
            ("#.\n..\n", '▘'),
            (".#\n..\n", '▝'),
            ("..\n#.\n", '▖'),
            ("..\n.#\n", '▗'),
            ("#.\n.#\n", '▚'),
            ("##\n##\n", '█'),
        ] {
            let frame = Frame::parse(&art.replace('.', " "));
            assert_eq!(
                frame.scale(1, 1, Ink::Quad),
                vec![expected.to_string()],
                "{art:?}"
            );
        }
    }

    #[test]
    fn quadrants_keep_a_hole_half_blocks_would_lose() {
        let mut rows = vec![vec!['#'; 32]; 8];
        for row in rows.iter_mut() {
            row[12] = ' ';
            row[13] = ' ';
        }
        let text: String = rows
            .iter()
            .map(|r| r.iter().collect::<String>() + "\n")
            .collect();
        let frame = Frame::parse(&text);

        let quad = frame.scale(8, 4, Ink::Quad);
        assert!(
            quad.iter()
                .all(|l| l.contains('▐') || l.contains('▌') || l.contains(' ')),
            "hole lost in quad mode: {quad:?}"
        );
    }

    #[test]
    fn half_blocks_use_only_solid_glyphs() {
        let frame = Frame::parse("##  \n#  #\n  ##\n####\n");
        let out = frame.scale(4, 2, Ink::Half);
        assert!(
            out.iter()
                .flat_map(|l| l.chars())
                .all(|c| " ▀▄█".contains(c)),
            "{out:?}"
        );
    }

    #[test]
    fn half_blocks_resolve_two_source_rows_per_cell() {
        let frame = Frame::parse("##\n  \n");
        assert_eq!(frame.scale(2, 1, Ink::Half), vec!["▀▀".to_string()]);

        let frame = Frame::parse("  \n##\n");
        assert_eq!(frame.scale(2, 1, Ink::Half), vec!["▄▄".to_string()]);
    }

    #[test]
    fn enclosed_holes_are_told_apart_from_background() {
        let frame = Frame::parse("#####\n#   #\n#####\n");
        assert!(frame.hole[5 + 2], "centre of a ring must be a hole");
        assert!(!frame.hole[0], "border must be background");

        // The same shape opened at the bottom is a bay, not a hole.
        let frame = Frame::parse("#####\n#   #\n#   #\n");
        assert!(frame.hole.iter().all(|h| !h), "an open gap is not a hole");
    }

    #[test]
    fn a_hole_survives_every_alignment_against_the_output_grid() {
        for offset in 0..12 {
            let mut rows = vec![vec!['#'; 40]; 9];
            for row in rows.iter_mut().take(6).skip(3) {
                row[10 + offset] = ' ';
                row[11 + offset] = ' ';
            }
            let text: String = rows
                .iter()
                .map(|r| r.iter().collect::<String>() + "\n")
                .collect();
            let frame = Frame::parse(&text);

            for width in [19usize, 23, 25, 31] {
                let out = frame.scale(width, 4, Ink::Half);
                assert!(
                    out.iter().any(|l| l.contains(' ')),
                    "hole at offset {offset} vanished at width {width}: {out:?}"
                );
            }
        }
    }

    #[test]
    fn a_hole_stays_a_hole_instead_of_becoming_a_shade() {
        let mut rows = vec![vec!['#'; 12]; 8];
        for row in rows.iter_mut().take(5).skip(2) {
            row[4] = ' ';
            row[5] = ' ';
        }
        let text: String = rows
            .iter()
            .map(|r| r.iter().collect::<String>() + "\n")
            .collect();
        let frame = Frame::parse(&text);

        let out = frame.scale(12, 4, Ink::Half);
        assert!(
            out.iter().any(|l| l.contains(' ')),
            "the hole was filled in: {out:?}"
        );
    }

    #[test]
    fn escapes_do_not_count_as_cells() {
        let plain = Frame::parse("# \n# \n");
        let colored = Frame::parse("\x1b[38;2;1;2;3m#\x1b[0m \n# \n");
        assert_eq!(colored.width, plain.width);
        assert_eq!(colored.height, plain.height);
    }

    #[test]
    fn raw_colored_emits_what_no_color_strips_to() {
        let frame = Frame::parse("\x1b[38;2;250;250;250m^\x1b[38;2;230;183;135m-\x1b[0m\n");
        let on = frame.scale(2, 1, Ink::Raw { color: true });
        let off = frame.scale(2, 1, Ink::Raw { color: false });

        assert_eq!(strip_sgr(&on[0]), off[0]);
        assert!(on[0].contains("\x1b[38;2;"));
        assert!(!off[0].contains('\x1b'));
        assert!(on[0].ends_with(crate::color::RESET));
    }

    #[test]
    fn coloured_cells_keep_their_own_colour_across_blanks() {
        let frame = Frame::parse("\x1b[38;2;9;9;9mab\x1b[0mcd\x1b[38;2;1;1;1me\x1b[0m\n");
        let out = frame.scale(5, 1, Ink::Raw { color: true });

        assert_eq!(strip_sgr(&out[0]), "abcde");
        assert!(out[0].contains("\x1b[38;2;9;9;9ma"));
        assert!(out[0].contains("\x1b[38;2;1;1;1me"));
        // The segment between the two colours carries no sequence.
        let between = out[0].split("\x1b[0m").nth(1).unwrap();
        assert!(between.starts_with("cd"));
    }

    #[test]
    fn colored_lines_trim_without_losing_escapes() {
        let frame = Frame::parse("\x1b[38;2;9;9;9m#\x1b[0m   \n");
        let out = frame.scale(4, 1, Ink::Raw { color: true });
        assert_eq!(out[0], "\x1b[38;2;9;9;9m#\x1b[0m");
    }

    #[test]
    fn whitespace_never_opens_a_colour_sequence() {
        let frame = Frame::parse("\x1b[38;2;9;9;9m  #\n");
        let off = frame.scale(3, 1, Ink::Raw { color: false });
        assert_eq!(off[0], "  #");
        let on = frame.scale(3, 1, Ink::Raw { color: true });
        // Bare spaces first, and the colour opens only at the glyph.
        assert!(on[0].starts_with("  \x1b[38;2;9;9;9m#"), "{on:?}");
        assert_eq!(strip_sgr(&on[0]), "  #");
    }

    #[test]
    fn raw_downscaling_keeps_a_thin_row() {
        let mut rows = vec![vec![' '; 8]; 8];
        for cell in rows[1].iter_mut() {
            *cell = '#';
        }
        let text: String = rows
            .iter()
            .map(|r| r.iter().collect::<String>() + "\n")
            .collect();
        let frame = Frame::parse(&text);
        let out = frame.scale(2, 2, Ink::Raw { color: false });
        assert_eq!(out, vec!["##".to_string(), "".to_string()], "{out:?}");
    }

    #[test]
    fn raw_downscaling_is_exact_at_one_to_one() {
        let frame = Frame::parse("ab\x1b[38;2;9;9;9mc\n   \n");
        let out = frame.scale(3, 2, Ink::Raw { color: true });
        assert_eq!(strip_sgr(&out[0]), "abc");
        assert_eq!(out[1], "");
    }

    #[test]
    fn embedded_frames_share_one_canvas() {
        let anim = Animation::load(None, DEFAULT_NAME).expect("bundled art must load");
        assert_eq!(anim.frames.len(), 5);
        assert!(anim.frames.iter().all(|f| f.height == anim.height));
        assert!(anim.frames.iter().all(|f| f.width == anim.width));
    }

    #[test]
    fn the_bonsai_loads_by_name_with_no_frames() {
        let anim = Animation::load(None, bonsai::NAME).unwrap();
        assert!(anim.bonsai.is_some() && anim.frames.is_empty());
        assert!(list(None).iter().any(|e| e.name == bonsai::NAME && e.frames == 0));
    }

    #[test]
    fn each_grown_name_loads_as_its_own_tree() {
        for (name, species) in bonsai::GROWN {
            let anim = Animation::load(None, name).unwrap();
            assert_eq!(anim.bonsai.map(|p| p.species()), Some(species), "{name}");
            assert!(list(None).iter().any(|e| e.name == name && e.frames == 0));
        }
    }

    #[test]
    fn a_folder_of_your_own_called_bonsai_wins_over_the_grown_one() {
        let dir = std::env::temp_dir().join(format!("animfetch-bonsai-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(bonsai::NAME)).unwrap();
        std::fs::write(dir.join(bonsai::NAME).join("00.txt"), "##\n").unwrap();

        let anim = Animation::load(Some(&dir), bonsai::NAME).unwrap();
        assert!(anim.bonsai.is_none());
        assert_eq!(anim.frames.len(), 1);
        let listed = list(Some(&dir));
        let mine: Vec<_> = listed.iter().filter(|e| e.name == bonsai::NAME).collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].frames, 1);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_list_knows_which_art_carries_colour() {
        let listed = list(None);
        let coloured = |name: &str| listed.iter().find(|e| e.name == name).unwrap().coloured;
        assert!(coloured("dragon") && coloured("fire"));
        assert!(!coloured("cat-run") && !coloured("saturn") && !coloured("bonsai"));

        // The same answer as the frames themselves give once read.
        for entry in listed.iter().filter(|e| e.frames > 0) {
            let anim = Animation::load(None, &entry.name).unwrap();
            let read = anim
                .frames
                .iter()
                .any(|f| f.art.iter().any(|(_, colour)| colour.is_some()));
            assert_eq!(entry.coloured, read, "{}", entry.name);
        }
    }

    #[test]
    fn every_animation_is_one_of_three_sorts() {
        let listed = list(None);
        let of = |kind| listed.iter().filter(move |e| e.kind() == kind);
        let total: usize = Kind::ALL.iter().map(|&k| of(k).count()).sum();
        assert_eq!(total, listed.len());
        for kind in Kind::ALL {
            assert!(
                of(kind).any(|e| e.name == kind.showpiece()),
                "{kind:?} has no {}",
                kind.showpiece()
            );
        }
        let trees: Vec<&str> = of(Kind::Trees).map(|e| e.name.as_str()).collect();
        assert_eq!(trees, ["bonsai", "maple"]);
    }

    #[test]
    fn the_art_folders_say_what_is_in_them() {
        // `coloured/` holds art with colours of its own and `plain/` art
        // without. The program goes by what is in a frame, so this is what
        // keeps the folders from telling a different story.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/anim");
        let mut seen = 0;
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for path in fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    folders.push(path);
                }
            }
            let frames = read_frame_dir(&folder).unwrap();
            if frames.is_empty() {
                continue;
            }
            let inside = folder.strip_prefix(&root).unwrap();
            let coloured = match inside.iter().next().and_then(|s| s.to_str()) {
                Some("coloured") => true,
                Some("plain") => false,
                _ => panic!("{inside:?} is in neither coloured/ nor plain/"),
            };
            assert_eq!(carries_colour(&frames), coloured, "{inside:?}");
            seen += 1;
        }
        assert_eq!(seen, BUNDLED.len());
    }

    #[test]
    fn every_bundled_animation_loads_and_is_listed() {
        let listed = list(None);
        // Every folder of frames, and those that are grown instead.
        assert_eq!(listed.len(), BUNDLED.len() + bonsai::GROWN.len());

        for (name, frames) in BUNDLED {
            let anim = Animation::load(None, name).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(anim.frames.len(), frames.len(), "{name}");
            assert!(
                anim.frames.iter().all(|f| f.height == anim.height),
                "{name} height"
            );
            assert!(
                anim.frames.iter().all(|f| f.width == anim.width),
                "{name} width"
            );
            assert!(listed.iter().any(|e| e.name == *name && e.path.is_none()));
        }
    }

    fn hole_components(frame: &Frame) -> Vec<Vec<(usize, usize)>> {
        let mut seen = vec![false; frame.width * frame.height];
        let mut components = Vec::new();

        for start in 0..frame.width * frame.height {
            if !frame.hole[start] || seen[start] {
                continue;
            }
            let mut component = Vec::new();
            let mut stack = vec![start];
            seen[start] = true;

            while let Some(i) = stack.pop() {
                component.push((i % frame.width, i / frame.width));
                for n in neighbors(i, frame.width, frame.height) {
                    if frame.hole[n] && !seen[n] {
                        seen[n] = true;
                        stack.push(n);
                    }
                }
            }
            components.push(component);
        }
        components
    }

    fn hole_is_visible(
        component: &[(usize, usize)],
        frame: &Frame,
        out: &[String],
        w: usize,
        h: usize,
    ) -> bool {
        component.iter().any(|&(x, y)| {
            let (ox, oy) = (x * w / frame.width, y * h / frame.height);
            // A short row was trimmed, so the cell is blank: still visible.
            out.get(oy)
                .is_none_or(|line| line.chars().nth(ox).is_none_or(|c| c != '█'))
        })
    }

    #[test]
    fn no_bundled_frame_loses_its_holes_at_any_usable_size() {
        for (name, _) in BUNDLED {
            let anim = Animation::load(None, name).unwrap();

            for (i, frame) in anim.frames.iter().enumerate() {
                if !frame.hole.iter().any(|&h| h) {
                    continue; // this pose genuinely has no holes to keep
                }

                for cap in [44usize, 50, 56, 62, 68, 74] {
                    let (w, h) = anim.fit(cap, 20);
                    for ink in [Ink::Half, Ink::Quad] {
                        let out = frame.scale(w, h, ink);
                        for component in hole_components(frame) {
                            assert!(
                                hole_is_visible(&component, frame, &out, w, h),
                                "{name} frame {i}: a {}-cell hole at {:?} was \
                                 swallowed at {w}x{h}",
                                component.len(),
                                component[0],
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_unknown_animation_is_an_error_not_a_silent_cat() {
        // An earlier version used "fox-run", which then got bundled.
        let missing = "no-such-animation";
        let Err(err) = Animation::load(None, missing) else {
            panic!("a typo must not silently resolve to the bundled art");
        };
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(err.to_string().contains(missing), "{err}");
    }

    #[test]
    fn grayscale_takes_the_hue_out_of_every_cell_and_keeps_the_rest() {
        let mut anim = Animation::from_texts([
            "\x1b[38;2;255;0;0m#\x1b[0m.\n".to_string(),
            "\x1b[38;2;0;200;90m#\x1b[0m.\n".to_string(),
        ])
        .unwrap();
        let before: Vec<char> = anim.frames[0].art.iter().map(|(c, _)| *c).collect();

        anim.grayscale();

        for frame in &anim.frames {
            for (_, rgb) in &frame.art {
                if let Some(Rgb(r, g, b)) = rgb {
                    assert!(r == g && g == b, "{rgb:?} kept its hue");
                }
            }
            assert!(frame.art.iter().any(|(_, rgb)| rgb.is_some()), "lost the colour cells");
        }
        let after: Vec<char> = anim.frames[0].art.iter().map(|(c, _)| *c).collect();
        assert_eq!(before, after);
    }
}
