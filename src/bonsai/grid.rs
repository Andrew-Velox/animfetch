//! The picture a tree is grown onto: square pixels, in layers.

/// A colour while it is still being mixed. Rounded once, when drawn.
pub type Tone = [f64; 3];

/// What a pixel is, which is what decides how it moves and how it is shown
/// without colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wood,
    Leaf,
    Ground,
}

#[derive(Debug, Clone, Copy)]
pub struct Pixel {
    pub color: Tone,
    pub kind: Kind,
}

pub struct Grid {
    pub w: i32,
    pub h: i32,
    pub cells: Vec<Option<Pixel>>,
}

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w: w as i32,
            h: h as i32,
            cells: vec![None; w * h],
        }
    }

    /// The index of a pixel, or `None` off the picture.
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }

    pub fn at(&self, x: i32, y: i32) -> Option<Pixel> {
        self.index(x, y).and_then(|i| self.cells[i])
    }

    /// Painting off the picture does nothing, so shapes need no clipping.
    pub fn set(&mut self, x: i32, y: i32, color: Tone, kind: Kind) {
        if let Some(i) = self.index(x, y) {
            self.cells[i] = Some(Pixel { color, kind });
        }
    }
}

/// `t = 0` gives `a`, `t = 1` gives `b`.
pub fn mix(a: Tone, b: Tone, t: f64) -> Tone {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// A `0xrrggbb` colour.
pub const fn hex(v: u32) -> Tone {
    [
        ((v >> 16) & 255) as f64,
        ((v >> 8) & 255) as f64,
        (v & 255) as f64,
    ]
}
