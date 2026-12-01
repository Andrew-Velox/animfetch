//! Seeded randomness and smooth noise, bit for bit what Nozomi uses, so that
//! a seed grows the same tree here as it does there.

/// A small seeded generator (mulberry32).
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// The next number in `0.0..1.0`.
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let s = self.0;
        let mut t = (s ^ (s >> 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }

    /// A number between `a` and `b`.
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + self.next() * (b - a)
    }

    /// A whole number below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n.saturating_sub(1))
    }
}

fn hash(x: i32, y: i32) -> f64 {
    let h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    f64::from(h ^ (h >> 16)) / 4_294_967_295.0
}

fn fade(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Smooth value noise in `0.0..=1.0`.
pub fn noise2(x: f64, y: f64) -> f64 {
    let (xi, yi) = (x.floor(), y.floor());
    let u = fade(x - xi);
    let v = fade(y - yi);
    let (xi, yi) = (xi as i32, yi as i32);
    let (x1, y1) = (xi.wrapping_add(1), yi.wrapping_add(1));
    let top = hash(xi, yi) + (hash(x1, yi) - hash(xi, yi)) * u;
    let bottom = hash(xi, y1) + (hash(x1, y1) - hash(xi, y1)) * u;
    top + (bottom - top) * v
}
