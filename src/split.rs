//! A pin in a kitty split of its own, above the shell's.
//!
//! A scroll region below row 1 loses every line that leaves it: terminals only
//! keep what scrolls off the top of the screen. Giving the art its own split
//! leaves the shell's screen alone, so its scrollback is whole and scrolls
//! under the art.
//!
//! The split runs [`hold`], which only keeps it open. The drawing stays in the
//! process the shell started, which knows what the shell's surroundings are,
//! and writes to the split's tty. A lock ties the two together: the drawer
//! holds it, and the kernel lets it go however the drawer ends, at which the
//! holder leaves and kitty closes the split.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::term;

/// The argument that makes a run the holder of a split. Not for typing.
pub const HOLD_FLAG: &str = "--split-pane";

/// How long a new split has to say which tty it is.
const REPORT_WAIT: Duration = Duration::from_secs(3);

/// The two kitty windows of a split pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Windows {
    pub art: u32,
    pub shell: u32,
}

impl Windows {
    /// As kept beside the pid file, for the run that takes the pin down.
    pub fn record(self) -> String {
        format!("{} {}", self.art, self.shell)
    }

    pub fn from_record(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace().map(str::parse::<u32>);
        match (words.next()?, words.next()?) {
            (Ok(art), Ok(shell)) => Some(Self { art, shell }),
            _ => None,
        }
    }

    /// Close the art's split and give the shell its margin back. Best effort:
    /// either window may be gone already.
    pub fn close(self) {
        let _ = remote(&["close-window", "--match", &id(self.art)]);
        self.restore_shell();
    }

    pub fn restore_shell(self) {
        let _ = remote(&["set-spacing", "--match", &id(self.shell), "margin-top=default"]);
    }

    /// Make the art's split `want` rows tall, as near as the layout allows.
    /// `tty` is the split's, which is where its height is read.
    pub fn resize(self, tty: i32, want: u16) {
        // kitty rounds a step to its own measure, so one may fall short or
        // overshoot. A few goes settle it.
        for _ in 0..6 {
            let Some((_, have)) = term::size_of(tty) else {
                return;
            };
            if have == want {
                return;
            }
            let step = (i32::from(want) - i32::from(have)).to_string();
            let resized = remote(&[
                "resize-window",
                "--match",
                &id(self.art),
                "--axis",
                "vertical",
                "--increment",
                &step,
            ]);
            std::thread::sleep(Duration::from_millis(30));
            // Refused, or held where it is by the layout.
            if resized.is_err() || term::size_of(tty).is_none_or(|(_, now)| now == have) {
                return;
            }
        }
    }
}

/// A split that has been opened and is waiting to be drawn on.
pub struct Opened {
    pub windows: Windows,
    pub tty: File,
    /// Held for as long as the split is to stay. Never read: it is the holding
    /// that counts.
    #[expect(dead_code)]
    pub lock: File,
    pub lock_path: PathBuf,
}

/// The kitty window the shell is in, if kitty will take orders from us.
pub fn shell_window() -> Option<u32> {
    window_from(|name| std::env::var(name).ok())
}

fn window_from(var: impl Fn(&str) -> Option<String>) -> Option<u32> {
    // `KITTY_*` is inherited by whatever is started from a kitty shell, other
    // terminals and multiplexers included; `TERM` is each one's own.
    if var("TERM")? != "xterm-kitty" || var("TMUX").is_some() {
        return None;
    }
    var("KITTY_LISTEN_ON").filter(|on| !on.is_empty())?;
    var("KITTY_WINDOW_ID")?.parse().ok()
}

/// Open a split above `shell`, `want` of the `total` rows the shell has now,
/// in a tab that [`use_splits_layout`] has readied. `stem` names the files the
/// two processes meet over.
pub fn open(shell: u32, want: u16, total: u16, stem: &Path) -> io::Result<Opened> {
    let unique = std::process::id();
    let lock_path = stem.with_extension(format!("{unique}.lock"));
    let report = stem.with_extension(format!("{unique}.tty"));
    let _ = std::fs::remove_file(&report);

    // Taken before the split exists, so the holder cannot get in first.
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&lock_path)?;
    flock(&lock)?;

    // The share asked for lands on the lower split, and the two are swapped
    // below, which leaves each share where it was.
    let bias = 100 - (u32::from(want) * 100 / u32::from(total.max(1))).clamp(5, 90);
    let exe = std::env::current_exe()?;
    let out = Command::new("kitten")
        .args(["@", "launch", "--type=window", "--location=hsplit"])
        // The keyboard stays with the shell, which may already be typed at.
        .arg("--keep-focus")
        .args(["--next-to", &id(shell), "--title", "animfetch"])
        .arg(format!("--bias={bias}"))
        .arg("--")
        .arg(exe)
        .arg(HOLD_FLAG)
        .arg(&lock_path)
        .arg(&report)
        .arg(shell.to_string())
        .output()?;
    let art = checked(out)
        .and_then(|said| said.trim().parse().map_err(io::Error::other))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&lock_path);
        })?;
    let windows = Windows { art, shell };

    let tty = arrange(windows, &report).inspect_err(|_| {
        windows.close();
        let _ = std::fs::remove_file(&lock_path);
    })?;
    let _ = std::fs::remove_file(&report);

    windows.resize(tty.as_raw_fd(), want);

    Ok(Opened {
        windows,
        tty,
        lock,
        lock_path,
    })
}

/// Move the new split above the shell, close the gap between the two, and open
/// the split's tty.
fn arrange(windows: Windows, report: &Path) -> io::Result<File> {
    let art = id(windows.art);
    let shell = id(windows.shell);

    // Swaps the focused split with its neighbour: the shell, which kept the
    // focus, and the new split beside it.
    remote(&["action", "--match", &shell, "layout_action", "rotate", "180"])?;
    remote(&["set-spacing", "--match", &art, "margin-bottom=0"])?;
    remote(&["set-spacing", "--match", &shell, "margin-top=0"])?;

    let deadline = Instant::now() + REPORT_WAIT;
    loop {
        if let Ok(path) = std::fs::read_to_string(report) {
            return OpenOptions::new().read(true).write(true).open(path);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("the new split did not start"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Switch the shell's tab to the layout that has splits, if it is in another.
/// Only then: switching to the layout in use would undo the splits made in it.
/// Fails where kitty will not be told what to do.
pub fn use_splits_layout(shell: u32) -> io::Result<()> {
    let listing = remote(&["ls", "--match-tab", &format!("window_id:{shell}")])?;
    if layout_of(&listing).is_some_and(|name| name.starts_with("splits")) {
        return Ok(());
    }
    remote(&["goto-layout", "--match", &format!("window_id:{shell}"), "splits"])?;
    Ok(())
}

/// The layout named in what `ls` says about one tab.
fn layout_of(listing: &str) -> Option<&str> {
    let (_, after) = listing.split_once("\"layout\":")?;
    after.trim_start().strip_prefix('"')?.split('"').next()
}

/// Keep a split open until the drawer lets go of the lock. `args` are the
/// lock, the file to report our tty in, and the shell's window.
pub fn hold(args: &[String]) -> io::Result<()> {
    let [lock_path, report, shell] = args else {
        return Err(io::Error::other(format!("{HOLD_FLAG} is not for typing")));
    };
    let lock = File::open(lock_path)?;

    // Nothing typed here is to be echoed over the art.
    crossterm::terminal::enable_raw_mode()?;
    let mut out = io::stdout();
    write!(out, "{}{}{}", term::HIDE_CURSOR, term::CLEAR_SCREEN, term::HOME)?;
    out.flush()?;

    // Written aside and moved into place, so it is never read half done.
    let draft = format!("{report}.new");
    std::fs::write(&draft, tty_name()?)?;
    std::fs::rename(draft, report)?;

    // Typing here means the wrong split has the keyboard: hand it back.
    let shell = shell.parse().map_err(io::Error::other)?;
    std::thread::spawn(move || {
        let mut keys = [0u8; 64];
        while io::stdin().read(&mut keys).is_ok_and(|n| n > 0) {
            let _ = remote(&["focus-window", "--match", &id(shell)]);
        }
    });

    flock(&lock)?;
    // The report is still there if the drawer went before reading it.
    for left in [lock_path, report] {
        let _ = std::fs::remove_file(left);
    }
    crossterm::terminal::disable_raw_mode()
}

fn tty_name() -> io::Result<String> {
    // SAFETY: ttyname returns a static buffer or null, copied at once.
    unsafe {
        let raw = libc::ttyname(libc::STDOUT_FILENO);
        if raw.is_null() {
            return Err(io::Error::other("not attached to a terminal"));
        }
        Ok(std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned())
    }
}

/// Wait for the whole of a lock on `file`.
fn flock(file: &File) -> io::Result<()> {
    loop {
        // SAFETY: the descriptor is open for as long as `file` is borrowed.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn id(window: u32) -> String {
    format!("id:{window}")
}

/// Ask kitty to do something, and hand back what it said.
fn remote(args: &[&str]) -> io::Result<String> {
    checked(Command::new("kitten").arg("@").args(args).output()?)
}

fn checked(out: std::process::Output) -> io::Result<String> {
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(io::Error::other(why.trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kitty(change: &[(&str, Option<&str>)]) -> Option<u32> {
        let mut vars = std::collections::HashMap::from([
            ("TERM", "xterm-kitty"),
            ("KITTY_LISTEN_ON", "unix:/run/kitty.sock"),
            ("KITTY_WINDOW_ID", "7"),
        ]);
        for &(name, value) in change {
            match value {
                Some(value) => vars.insert(name, value),
                None => vars.remove(name),
            };
        }
        window_from(|name| vars.get(name).map(|v| v.to_string()))
    }

    #[test]
    fn a_split_is_only_for_a_kitty_that_listens() {
        assert_eq!(kitty(&[]), Some(7));
        assert_eq!(kitty(&[("KITTY_LISTEN_ON", None)]), None);
        assert_eq!(kitty(&[("KITTY_WINDOW_ID", None)]), None);
        // Another terminal started from a kitty shell, and a multiplexer.
        assert_eq!(kitty(&[("TERM", Some("foot"))]), None);
        assert_eq!(kitty(&[("TMUX", Some("/tmp/tmux,1,0"))]), None);
    }

    #[test]
    fn the_windows_survive_being_written_down() {
        let windows = Windows { art: 12, shell: 3 };
        assert_eq!(Windows::from_record(&windows.record()), Some(windows));
        assert_eq!(Windows::from_record("12"), None);
        assert_eq!(Windows::from_record("twelve 3"), None);
    }

    #[test]
    fn the_layout_is_read_from_a_listing() {
        let listing = r#"[{"tabs": [{"id": 1, "layout": "splits", "layout_opts": {}}]}]"#;
        assert_eq!(layout_of(listing), Some("splits"));
        assert_eq!(layout_of(r#"{"layout":"fat"}"#), Some("fat"));
        assert_eq!(layout_of("[]"), None);
    }
}
