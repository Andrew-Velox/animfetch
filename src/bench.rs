//! Function-level benchmarks, run by `bench/bench.py`.
//!
//! An ignored test rather than a `benches/` target: the crate is a binary, so
//! only something compiled inside it can call these functions, and this way it
//! needs no new dependency and `cargo test` is unaffected.
//!
//! ```sh
//! cargo test --release bench::microbenchmarks -- --ignored --nocapture
//! ```
//!
//! `BENCH_FILTER=compose` runs only the names containing that text.
//!
//! Each benchmark reports time, heap allocations and, on Linux, user-space
//! instructions per call. The last two barely move between runs, so they show a
//! change that the clock would bury in noise.

use std::alloc::{GlobalAlloc, Layout as Block, System};
use std::cell::Cell;
use std::hint::black_box;
use std::time::{Duration, Instant};

use crate::anim::{self, Animation, Ink};
use crate::bonsai::{FormChoice, Garden};
use crate::border::{self, Bitmap, Borders, Mode, Slot};
use crate::cli::Args;
use crate::config::{self, ArtColor, Config, InfoStyle, Module, Style};
use crate::fetch::{self, Item};
use crate::layout::{Fetch, Layout};
use crate::render::test_util::sample_items;
use crate::render::{self, Pane};

// ---------------------------------------------------------------- counting --

/// The system allocator, counting what this thread asks it for.
struct Counting;

thread_local! {
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
    static BYTES: Cell<u64> = const { Cell::new(0) };
}

fn count(bytes: usize) {
    // `try_with`: threads still allocate while their locals are torn down.
    let _ = ALLOCS.try_with(|n| n.set(n.get() + 1));
    let _ = BYTES.try_with(|n| n.set(n.get() + bytes as u64));
}

// SAFETY: every call is passed straight to `System`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, block: Block) -> *mut u8 {
        count(block.size());
        unsafe { System.alloc(block) }
    }

    unsafe fn alloc_zeroed(&self, block: Block) -> *mut u8 {
        count(block.size());
        unsafe { System.alloc_zeroed(block) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, block: Block, size: usize) -> *mut u8 {
        count(size);
        unsafe { System.realloc(ptr, block, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, block: Block) {
        unsafe { System.dealloc(ptr, block) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// This thread's retired user-space instructions, where the kernel allows it.
#[cfg(target_os = "linux")]
struct Instructions(Option<std::os::fd::OwnedFd>);

#[cfg(target_os = "linux")]
impl Instructions {
    fn new() -> Self {
        use std::os::fd::{FromRawFd, OwnedFd};

        /// The first version of `perf_event_attr`, 64 bytes.
        #[repr(C)]
        #[derive(Default)]
        struct Attr {
            kind: u32,
            size: u32,
            config: u64,
            sample: u64,
            sample_type: u64,
            read_format: u64,
            flags: u64,
            wakeup: u32,
            bp_type: u32,
            config1: u64,
        }

        const HARDWARE: u32 = 0;
        const INSTRUCTIONS: u64 = 1;
        const EXCLUDE_KERNEL: u64 = 1 << 5;
        const EXCLUDE_HV: u64 = 1 << 6;

        let attr = Attr {
            kind: HARDWARE,
            size: size_of::<Attr>() as u32,
            config: INSTRUCTIONS,
            flags: EXCLUDE_KERNEL | EXCLUDE_HV,
            ..Attr::default()
        };
        // SAFETY: `attr` is a valid attribute block of the size it states.
        let fd = unsafe {
            libc::syscall(
                libc::SYS_perf_event_open,
                &raw const attr,
                0,   // this thread
                -1,  // any CPU
                -1,  // no group
                0u64,
            )
        };
        // SAFETY: a non-negative return is a new descriptor that is ours.
        Self((fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) }))
    }

    fn read(&self) -> Option<u64> {
        use std::os::fd::AsRawFd;

        let fd = self.0.as_ref()?.as_raw_fd();
        let mut value = 0u64;
        // SAFETY: reads at most the eight bytes `value` holds.
        let got = unsafe { libc::read(fd, (&raw mut value).cast(), 8) };
        (got == 8).then_some(value)
    }
}

#[cfg(not(target_os = "linux"))]
struct Instructions;

#[cfg(not(target_os = "linux"))]
impl Instructions {
    fn new() -> Self {
        Self
    }

    fn read(&self) -> Option<u64> {
        None
    }
}

// ----------------------------------------------------------------- harness --

struct Bench {
    filter: Option<String>,
    samples: usize,
    sample_time: Duration,
    instructions: Instructions,
    ran: usize,
}

impl Bench {
    fn new() -> Self {
        let number = |key: &str, default: u64| {
            std::env::var(key)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        Self {
            filter: std::env::var("BENCH_FILTER").ok(),
            samples: number("BENCH_SAMPLES", 25).max(3) as usize,
            sample_time: Duration::from_millis(number("BENCH_SAMPLE_MS", 10).max(1)),
            instructions: Instructions::new(),
            ran: 0,
        }
    }

    /// Time `f`, and print one line of JSON about it.
    fn run<T>(&mut self, name: &str, mut f: impl FnMut() -> T) {
        if self.filter.as_deref().is_some_and(|w| !name.contains(w)) {
            return;
        }

        // Double the batch until it is long enough to time. This also warms up.
        let mut iters = 1u64;
        loop {
            let start = Instant::now();
            for _ in 0..iters {
                black_box(f());
            }
            if start.elapsed() >= self.sample_time || iters >= 1 << 30 {
                break;
            }
            iters *= 2;
        }

        let mut ns: Vec<f64> = Vec::with_capacity(self.samples);
        for _ in 0..self.samples {
            let start = Instant::now();
            for _ in 0..iters {
                black_box(f());
            }
            ns.push(start.elapsed().as_nanos() as f64 / iters as f64);
        }
        ns.sort_by(f64::total_cmp);

        // Counted apart from the timing, over a fixed number of calls.
        let counted = iters.min(256);
        let (allocs, bytes) = (ALLOCS.get(), BYTES.get());
        let before = self.instructions.read();
        for _ in 0..counted {
            black_box(f());
        }
        let after = self.instructions.read();
        let allocs = (ALLOCS.get() - allocs) as f64 / counted as f64;
        let bytes = (BYTES.get() - bytes) as f64 / counted as f64;
        let instructions = match (before, after) {
            (Some(a), Some(b)) => format!("{:.1}", (b - a) as f64 / counted as f64),
            _ => "null".into(),
        };

        let at = |q: f64| ns[((ns.len() - 1) as f64 * q).round() as usize];
        println!(
            "BENCH\t{{\"name\":\"{name}\",\"ns\":{:.2},\"ns_min\":{:.2},\
             \"ns_p25\":{:.2},\"ns_p75\":{:.2},\"allocs\":{allocs:.2},\
             \"alloc_bytes\":{bytes:.1},\"instructions\":{instructions},\
             \"iters\":{iters},\"samples\":{}}}",
            at(0.5),
            ns[0],
            at(0.25),
            at(0.75),
            self.samples,
        );
        self.ran += 1;
    }
}

// -------------------------------------------------------------- benchmarks --

const INFO_STYLES: [(&str, InfoStyle); 8] = [
    ("classic", InfoStyle::Classic),
    ("boxed", InfoStyle::Boxed),
    ("tree", InfoStyle::Tree),
    ("sections", InfoStyle::Sections),
    ("chips", InfoStyle::Chips),
    ("iconic", InfoStyle::Iconic),
    ("card", InfoStyle::Card),
    ("minimal", InfoStyle::Minimal),
];

fn animations(b: &mut Bench) {
    b.run("anim/list", || anim::list(None));
    // Small, the default, and the largest bundled one.
    for name in ["saturn", "cat-run", "gojo-dance"] {
        b.run(&format!("anim/load/{name}"), || {
            Animation::load(None, name).unwrap()
        });
    }

    let ramp = Config::default().ramp();
    for (art, name) in [("cat", "cat-run"), ("gojo", "gojo-dance")] {
        let animation = Animation::load(None, name).unwrap();
        let frame = &animation.frames[0];
        for (size, w, h) in [("56x20", 56, 20), ("160x50", 160, 50)] {
            let (w, h) = animation.fit(w, h);
            for (style, ink) in [
                ("half", Ink::Half),
                ("quad", Ink::Quad),
                ("ramp", Ink::Ramp(&ramp)),
                ("raw", Ink::Raw { color: true }),
            ] {
                b.run(&format!("anim/scale/{art}/{style}/{size}"), || {
                    frame.scale(w, h, ink)
                });
            }
        }
    }
}

fn composing(b: &mut Bench) {
    let animation = Animation::load(None, "cat-run").unwrap();
    let items = sample_items();

    for (label, info_style) in INFO_STYLES {
        let cfg = Config {
            info_style,
            ..Config::default()
        };
        let fetch = Fetch {
            animation: &animation,
            cfg: &cfg,
            title: "user@host",
            items: &items,
            borders: None,
        };
        let layout = Layout::pinned(&fetch, 120, 50);

        let mut phase = 0usize;
        b.run(&format!("render/compose/{label}"), || {
            phase = phase.wrapping_add(1);
            render::compose(&layout.scene(phase), &cfg)
        });
        b.run(&format!("render/info_width/{label}"), || {
            render::info_width("user@host", &items, &cfg)
        });
    }
}

/// Layout, composing and painting for the setups people are likely to run.
fn pipeline(b: &mut Bench) {
    let items = sample_items();

    let plain = Config::default;
    let setups: [(&str, &str, Config, u16, u16); 6] = [
        ("default", "cat-run", plain(), 120, 40),
        ("large", "cat-run", Config { width: 0, height: 0, ..plain() }, 240, 70),
        ("nocolor", "cat-run", Config { color: false, ..plain() }, 120, 40),
        ("gradient_scroll", "cat-run", Config { gradient_scroll: true, ..plain() }, 120, 40),
        (
            "raw_coloured",
            "gojo-dance",
            Config { style: Style::Raw, art_color: ArtColor::Own, ..plain() },
            120,
            40,
        ),
        ("noart", "cat-run", Config { art: false, ..plain() }, 120, 40),
    ];

    for (label, name, cfg, cols, rows) in setups {
        let animation = Animation::load(None, name).unwrap();
        let fetch = Fetch {
            animation: &animation,
            cfg: &cfg,
            title: "user@host",
            items: &items,
            borders: None,
        };

        b.run(&format!("layout/pinned/{label}"), || {
            Layout::pinned(&fetch, cols, rows)
        });
        b.run(&format!("layout/still/{label}"), || {
            Layout::still(&fetch, cols, rows)
        });

        let layout = Layout::pinned(&fetch, cols, rows);
        let frames: Vec<Vec<String>> = (0..animation.frames.len().max(2))
            .map(|p| render::compose(&layout.scene(p), &cfg))
            .collect();
        let height = frames.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = Vec::with_capacity(1 << 20);

        let mut pane = Pane::new();
        b.run(&format!("pane/paint_full/{label}"), || {
            out.clear();
            pane.invalidate();
            pane.paint(&mut out, &frames[0], height).unwrap();
            out.len()
        });

        let mut pane = Pane::new();
        b.run(&format!("pane/paint_unchanged/{label}"), || {
            out.clear();
            pane.paint(&mut out, &frames[0], height).unwrap();
            out.len()
        });

        let mut pane = Pane::new();
        let mut i = 0usize;
        b.run(&format!("pane/paint_next/{label}"), || {
            out.clear();
            i = (i + 1) % frames.len();
            pane.paint(&mut out, &frames[i], height).unwrap();
            out.len()
        });

        // What one tick of the pinned loop costs, short of the terminal.
        let mut pane = Pane::new();
        let mut phase = 0usize;
        b.run(&format!("frame/compose_and_paint/{label}"), || {
            out.clear();
            phase = phase.wrapping_add(1);
            let lines = render::compose(&layout.scene(phase), &cfg);
            pane.paint(&mut out, &lines, height).unwrap();
            out.len()
        });
    }
}

fn borders(b: &mut Bench) {
    if !cfg!(feature = "bundled-borders") {
        return;
    }
    let bytes = border::load(Slot::Left, "07", None).unwrap();
    let bottom = border::load(Slot::Bottom, "12", None).unwrap();

    b.run("border/list", || border::list(Slot::Left, None));
    b.run("border/decode", || Bitmap::decode(&bytes).unwrap());

    let left = Bitmap::decode(&bytes).unwrap().trimmed().unwrap();
    let bottom = Bitmap::decode(&bottom)
        .unwrap()
        .trimmed()
        .unwrap()
        .rotated_cw();
    b.run("border/trimmed", || left.trimmed());
    b.run("border/rotated_cw", || left.rotated_cw());
    b.run("border/grayscale", || left.clone().grayscale());
    b.run("border/resized", || left.resized(120, 400));
    b.run("border/dotted", || left.dotted(24, 80, 0.5));

    for (label, mode) in [("cells", Mode::Cells), ("image", Mode::Image)] {
        let borders = Borders::new(Some(left.clone()), Some(bottom.clone()), mode);
        b.run(&format!("border/plan_and_frame/{label}"), || {
            let plan = borders.plan(120, 20, 50, 60);
            borders.frame(&plan, 20, 60)
        });
        if mode == Mode::Image {
            let frame = borders.frame(&borders.plan(120, 20, 50, 60), 20, 60);
            let mut out = String::new();
            b.run("border/transmit_and_place", || {
                out.clear();
                frame.transmit(&mut out);
                frame.place_at(1, &mut out);
                out.len()
            });
        }
    }
}

fn bonsai(b: &mut Bench) {
    let cfg = Config::default();
    for (size, cols, rows) in [("30x10", 30, 10), ("56x20", 56, 20)] {
        b.run(&format!("bonsai/grow/{size}"), || {
            Garden::new(FormChoice::default(), 7, cols, rows)
        });
        let mut garden = Garden::new(FormChoice::default(), 7, cols, rows);
        let mut phase = 0usize;
        // One tick: the wind moved on and the picture drawn again.
        b.run(&format!("bonsai/frame/{size}"), || {
            phase += 1;
            garden.advance(phase, 1.0 / 12.0);
            garden.lines(&cfg)
        });
    }

    // The same tick in pixels, on cells of 10 by 20: what changed, sent.
    let mut garden = Garden::pictured(FormChoice::default(), 7, 56, 20, (10, 20));
    let mut phase = 0usize;
    let mut out = String::new();
    b.run("bonsai/frame_pictured/56x20", || {
        phase += 1;
        out.clear();
        garden.advance(phase, 1.0 / 12.0);
        garden.send(false, &cfg, &mut out, |_, _, _| {});
        out.len()
    });
}

fn configuration(b: &mut Bench) {
    let example = include_str!("../config.example.toml");
    b.run("config/parse_example", || {
        toml::from_str::<Config>(example).unwrap()
    });
    b.run("config/default", Config::default);

    let dir = std::env::temp_dir().join(format!("animfetch-bench-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), example).unwrap();
    b.run("config/load_file", || config::load(Some(&dir)));
    std::fs::remove_dir_all(&dir).unwrap();

    let argv = ["--pin", "-a", "cat-tail", "--style", "quad", "--fps", "20"];
    b.run("cli/parse", || {
        Args::parse_from(argv.iter().map(|s| s.to_string())).map(drop)
    });

    let coloured = "\x1b[38;2;9;9;9m████\x1b[0m  ".repeat(20);
    b.run("color/strip_sgr", || crate::color::strip_sgr(&coloured));
}

/// These read the machine they run on, so they only compare on that machine.
fn system(b: &mut Bench) {
    let modules = [
        ("os", Module::Os),
        ("host", Module::Host),
        ("kernel", Module::Kernel),
        ("uptime", Module::Uptime),
        ("packages", Module::Packages),
        ("shell", Module::Shell),
        ("wm", Module::Wm),
        ("terminal", Module::Terminal),
        ("cpu", Module::Cpu),
        ("gpu", Module::Gpu),
        ("memory", Module::Memory),
        ("swap", Module::Swap),
        ("disk", Module::Disk),
        ("disks", Module::Disks),
        ("display", Module::Display),
        ("font", Module::Font),
        ("battery", Module::Battery),
        ("temperature", Module::Temperature),
        ("shell_path", Module::ShellPath),
        ("os_age", Module::OsAge),
        ("colors", Module::Colors),
    ];
    for (label, module) in modules {
        b.run(&format!("fetch/module/{label}"), || {
            fetch::collect(&[module], false)
        });
    }

    b.run("fetch/title", fetch::title);
    let cfg = Config::default();
    b.run("fetch/gather_default", || -> Vec<Item> { fetch::gather(&cfg) });
}

#[test]
#[ignore = "a benchmark, run on purpose by bench/bench.py"]
fn microbenchmarks() {
    let mut b = Bench::new();
    println!();
    animations(&mut b);
    composing(&mut b);
    pipeline(&mut b);
    borders(&mut b);
    bonsai(&mut b);
    configuration(&mut b);
    system(&mut b);
    assert!(b.ran > 0, "BENCH_FILTER matched nothing");
}
