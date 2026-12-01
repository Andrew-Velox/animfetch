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
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::term;

/// The argument that makes a run the holder of a split. Not for typing.
pub const HOLD_FLAG: &str = "--split-pane";

/// How long a new split has to say which tty it is.
const REPORT_WAIT: Duration = Duration::from_secs(3);
/// How long kitty has to answer. A shell is waiting on the first question.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// How often to look for something that is on its way.
const LOOK_AGAIN: Duration = Duration::from_millis(2);

/// What opens and closes a remote control message, in either direction.
const COMMAND_START: &str = "\x1bP@kitty-cmd";
const COMMAND_END: &str = "\x1b\\";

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
        let _ = remote("close-window", &format!(r#"{{"match":"{}"}}"#, id(self.art)));
        self.restore_shell();
    }

    pub fn restore_shell(self) {
        // `null` is the configured margin again.
        let _ = set_margin(self.shell, "margin-top", "null");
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
            let step = i32::from(want) - i32::from(have);
            let payload = format!(
                r#"{{"match":"{}","axis":"vertical","increment":{step}}}"#,
                id(self.art)
            );
            // Refused, or held where it is by the layout.
            if remote("resize-window", &payload).is_err() || !changes_from(tty, have) {
                return;
            }
        }
    }
}

/// Whether the terminal on `tty` soon stops being `rows` tall. kitty answers
/// before the new size has reached the tty.
fn changes_from(tty: i32, rows: u16) -> bool {
    let deadline = Instant::now() + Duration::from_millis(50);
    while term::size_of(tty).is_some_and(|(_, now)| now == rows) {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(LOOK_AGAIN);
    }
    true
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

/// The lock and the report of the split that the process `drawer` opens.
fn meeting_files(stem: &Path, drawer: impl std::fmt::Display) -> [PathBuf; 2] {
    ["lock", "tty"].map(|kind| stem.with_extension(format!("{drawer}.{kind}")))
}

/// Remove what a drawer that was stopped leaves behind. The split's holder does
/// so too, but may be closed before it gets there.
pub fn sweep(stem: &Path, drawer: libc::pid_t) {
    for file in meeting_files(stem, drawer) {
        let _ = std::fs::remove_file(file);
    }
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
    var("KITTY_LISTEN_ON").filter(|on| on.starts_with("unix:"))?;
    var("KITTY_WINDOW_ID")?.parse().ok()
}

/// Open a split above `shell`, `want` of the `total` rows the shell has now,
/// in a tab that [`use_splits_layout`] has readied. `stem` names the files the
/// two processes meet over, and `colours` are the sequences the split is to
/// dress itself in before it shows anything.
pub fn open(
    shell: u32,
    want: u16,
    total: u16,
    stem: &Path,
    colours: &str,
) -> io::Result<Opened> {
    let [lock_path, report] = meeting_files(stem, std::process::id());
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
    let command = [
        &exe.to_string_lossy(),
        HOLD_FLAG,
        &lock_path.to_string_lossy(),
        &report.to_string_lossy(),
        &shell.to_string(),
        colours,
    ]
    .map(quoted)
    .join(",");
    // The keyboard stays with the shell, which may already be typed at.
    let payload = format!(
        r#"{{"args":[{command}],"type":"window","location":"hsplit","next_to":"{}","bias":{bias},"keep_focus":true,"window_title":"animfetch"}}"#,
        id(shell)
    );
    let art = remote("launch", &payload)
        .and_then(|answer| {
            data_of(&answer)
                .and_then(|data| data.parse().ok())
                .ok_or_else(|| io::Error::other("kitty did not say which window it made"))
        })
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
    // Swaps the focused split with its neighbour: the shell, which kept the
    // focus, and the new split beside it.
    let rotate = format!(
        r#"{{"action":"layout_action rotate 180","match_window":"{}"}}"#,
        id(windows.shell)
    );
    remote("action", &rotate)?;
    set_margin(windows.art, "margin-bottom", "0")?;
    set_margin(windows.shell, "margin-top", "0")?;

    let deadline = Instant::now() + REPORT_WAIT;
    loop {
        if let Ok(path) = std::fs::read_to_string(report) {
            return OpenOptions::new().read(true).write(true).open(path);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::other("the new split did not start"));
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}

/// Switch the shell's tab to the layout that has splits, if it is in another.
/// Only then: switching to the layout in use would undo the splits made in it.
/// Fails where kitty will not be told what to do.
pub fn use_splits_layout(shell: u32) -> io::Result<()> {
    let tab = format!("window_id:{shell}");
    let answer = remote("ls", &format!(r#"{{"match_tab":"{tab}"}}"#))?;
    if data_of(&answer)
        .as_deref()
        .and_then(layout_of)
        .is_some_and(|name| name.starts_with("splits"))
    {
        return Ok(());
    }
    let payload = format!(r#"{{"layout":"splits","match":"{tab}"}}"#);
    remote("goto-layout", &payload)?;
    Ok(())
}

/// The layout named in what `ls` says about one tab.
fn layout_of(listing: &str) -> Option<&str> {
    let (_, after) = listing.split_once("\"layout\":")?;
    after.trim_start().strip_prefix('"')?.split('"').next()
}

/// Give the whole of the shell's tab to the shell's window, which hides the
/// art's split without closing it. Fails where the layout that does so is not
/// enabled. Waits for the window to have its new size, as what is shown in it
/// next is sized by that.
pub fn zoom(shell: u32) -> io::Result<()> {
    let before = term::size();
    let payload = format!(r#"{{"layout":"stack","match":"window_id:{shell}"}}"#);
    remote("goto-layout", &payload)?;

    let deadline = Instant::now() + Duration::from_millis(100);
    while term::size() == before && Instant::now() < deadline {
        std::thread::sleep(LOOK_AGAIN);
    }
    Ok(())
}

/// Bring the art's split back, as it was: kitty keeps the arrangement of a
/// layout while another is in use.
pub fn unzoom(shell: u32) {
    let payload = format!(r#"{{"layout":"splits","match":"window_id:{shell}"}}"#);
    let _ = remote("goto-layout", &payload);
}

/// Keep a split open until the drawer lets go of the lock. `args` are the
/// lock, the file to report our tty in, the shell's window and the colours.
pub fn hold(args: &[String]) -> io::Result<()> {
    let [lock_path, report, shell, colours] = args else {
        return Err(io::Error::other(format!("{HOLD_FLAG} is not for typing")));
    };
    let lock = File::open(lock_path)?;

    // Nothing typed here is to be echoed over the art.
    crossterm::terminal::enable_raw_mode()?;
    let mut out = io::stdout();
    // The colours first, so the split is never seen without them.
    write!(
        out,
        "{colours}{}{}{}",
        term::HIDE_CURSOR,
        term::CLEAR_SCREEN,
        term::HOME
    )?;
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
            let _ = remote("focus-window", &format!(r#"{{"match":"{}"}}"#, id(shell)));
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

fn set_margin(window: u32, side: &str, to: &str) -> io::Result<()> {
    let payload = format!(
        r#"{{"match_window":"{}","settings":{{"{side}":{to}}}}}"#,
        id(window)
    );
    remote("set-spacing", &payload).map(drop)
}

/// Ask kitty to do something, and hand back its answer. Said straight to its
/// socket: starting `kitten` to say it takes many times longer, and a split
/// takes several of these.
fn remote(command: &str, payload: &str) -> io::Result<String> {
    let listen = std::env::var("KITTY_LISTEN_ON").map_err(io::Error::other)?;
    let mut kitty = connect(&listen)?;
    kitty.set_read_timeout(Some(ANSWER_WAIT))?;
    kitty.set_write_timeout(Some(ANSWER_WAIT))?;
    kitty.write_all(message(command, payload).as_bytes())?;

    let mut answer = Vec::new();
    let mut part = [0u8; 4096];
    while !answer.ends_with(COMMAND_END.as_bytes()) {
        match kitty.read(&mut part)? {
            0 => return Err(io::Error::other("kitty hung up")),
            n => answer.extend_from_slice(&part[..n]),
        }
    }
    accepted(String::from_utf8_lossy(&answer).into_owned())
}

/// Connect to what `KITTY_LISTEN_ON` names.
fn connect(listen: &str) -> io::Result<UnixStream> {
    let name = listen
        .strip_prefix("unix:")
        .ok_or_else(|| io::Error::other("kitty is not on a unix socket"))?;

    // `@` is Linux's way of naming a socket that is no file.
    #[cfg(target_os = "linux")]
    if let Some(name) = name.strip_prefix('@') {
        use std::os::linux::net::SocketAddrExt;
        let address = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
        return UnixStream::connect_addr(&address);
    }
    UnixStream::connect(name)
}

/// One remote control command, as kitty reads it. The version is the oldest
/// that has everything asked for here; kitty refuses only newer ones.
fn message(command: &str, payload: &str) -> String {
    format!(
        r#"{COMMAND_START}{{"cmd":"{command}","version":[0,26,0],"payload":{payload}}}{COMMAND_END}"#
    )
}

/// The answer, if it says yes, and otherwise why not.
fn accepted(answer: String) -> io::Result<String> {
    if after_key(&answer, "ok").is_some_and(|rest| rest.starts_with("true")) {
        return Ok(answer);
    }
    Err(io::Error::other(
        string_at(&answer, "error").unwrap_or_else(|| "kitty did not say yes".to_string()),
    ))
}

/// What follows `"key":` in `json`. A key quoted inside a string is escaped,
/// and so is not found.
fn after_key<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let (_, after) = json.split_once(&format!("\"{key}\":"))?;
    Some(after.trim_start())
}

/// The string that `key` holds, unescaped.
fn string_at(json: &str, key: &str) -> Option<String> {
    let mut rest = after_key(json, key)?.strip_prefix('"')?.chars();
    let mut text = String::new();
    loop {
        match rest.next()? {
            '"' => return Some(text),
            '\\' => text.push(match rest.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                other => other,
            }),
            other => text.push(other),
        }
    }
}

/// What an answer carries back.
fn data_of(answer: &str) -> Option<String> {
    string_at(answer, "data")
}

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    let mut json = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => json.extend(['\\', c]),
            c if c.is_control() => json.push_str(&format!("\\u{:04x}", c as u32)),
            c => json.push(c),
        }
    }
    json.push('"');
    json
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
        assert_eq!(kitty(&[("KITTY_LISTEN_ON", Some("tcp:localhost:1"))]), None);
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

        // As it arrives: a listing written out as a string inside the answer.
        let answer = r#"{"ok": true, "data": "[{\n \"layout\": \"tall\"}]"}"#;
        assert_eq!(data_of(answer).as_deref().and_then(layout_of), Some("tall"));
    }

    #[test]
    fn a_refusal_is_told_apart_from_a_yes() {
        let yes = r#"{"ok": true, "data": "12"}"#.to_string();
        assert_eq!(data_of(&accepted(yes).unwrap()).as_deref(), Some("12"));

        let no = r#"{"ok": false, "error": "No \"splits\" here"}"#.to_string();
        assert_eq!(accepted(no).unwrap_err().to_string(), "No \"splits\" here");
        // A yes quoted inside what was refused is not one.
        let sly = r#"{"ok": false, "error": "{\"ok\": true}"}"#.to_string();
        assert!(accepted(sly).is_err());
    }

    #[test]
    fn colour_sequences_go_into_a_message_whole() {
        assert_eq!(
            quoted("\x1b]11;#101010\x1b\\ \"a\" b"),
            r#""\u001b]11;#101010\u001b\\ \"a\" b""#
        );
        assert_eq!(
            message("ls", "{}"),
            "\x1bP@kitty-cmd{\"cmd\":\"ls\",\"version\":[0,26,0],\"payload\":{}}\x1b\\"
        );
    }
}
