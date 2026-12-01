//! Pinning the fetch above your own shell, keeping its history and aliases.
//!
//! In a kitty that takes remote control the fetch gets a split of its own, see
//! [`crate::split`], and the shell's screen is left alone. Everywhere else it
//! shares the screen, which is safe from a separate process because: the scroll
//! region means our rows are never scrolled, each frame is one write bracketed
//! by save/restore cursor, and painting pauses when something other than the
//! shell holds the terminal. That last one is what keeps the cat off the top of
//! `vim`.

use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::bonsai;
use crate::layout::{Fetch, Layout, Split};
use crate::render::Pane;
use crate::theme as theme_colours;
use crate::{palette, render, split, term};

/// How often to re-check the terminal size while pinned.
const RESIZE_POLL: Duration = Duration::from_millis(500);

/// What a `--pin` does about a pin that is already on the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Existing {
    /// Take the terminal over: the run has settings of its own to look at.
    Replace,
    /// Leave it, and say nothing: a nested shell running the rc file's bare
    /// `--pin`, where noise on every subshell gets a tool uninstalled.
    Keep,
    /// Leave it, and say so: a run that saves is for the terminals still to be
    /// opened, and without a word the old look here reads as the save having
    /// done nothing.
    KeepAndSay,
}

/// What a call to [`start`] came to, which is not the same in the process the
/// shell ran and in the one that went on to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    /// Pinned: the screen is set up and the animation runs in another process.
    /// What was to be said can be said now, below the pane.
    Pinned,
    /// A pin was already there and was left as it is.
    Kept,
    /// The drawing process, once its animation has ended. It says nothing.
    Finished,
}

/// What `--save` with `--pin` tells a terminal that kept its pin.
pub const KEPT_NOTE: &str = "this terminal keeps the pin it has; new terminals start with the saved \
settings\n(to change this one now: animfetch --unpin, then animfetch --pin)";

/// Set up the screen, then detach and animate until the terminal goes away.
/// `colours` are the sequences that dress a terminal in the theme in use, which
/// a split opened for the fetch has yet to be told.
pub fn start(
    fetch: &Fetch<'_>,
    existing: Existing,
    colours: Option<&str>,
) -> io::Result<Started> {
    // Claiming is one atomic create, not a check followed by a write: two
    // shells starting on the same terminal at once could otherwise both see no
    // owner and both go on to animate the same rows.
    if !claim_terminal()? {
        match existing {
            Existing::Keep | Existing::KeepAndSay => return Ok(Started::Kept),
            Existing::Replace => {}
        }

        let mut out = io::stdout();
        let Some(old) = end_owner(&mut out)? else {
            return Ok(Started::Kept);
        };
        out.flush()?;
        wait_for_exit(old.pid);

        if !claim_terminal()? {
            return Ok(Started::Kept);
        }
    }

    let (cols, rows) = term::size();
    let layout = Layout::pinned(fetch, cols, rows);

    let Some(shared) = Split::fit(&layout, fetch.cfg, rows) else {
        release_terminal();
        return Err(io::Error::other("terminal too short to pin a fetch"));
    };

    // Captured before forking, while our parent is still the shell.
    // SAFETY: both calls only read process state.
    let shell_pgid = unsafe { libc::getpgid(libc::getppid()) };

    // Named while the terminal is surely there: once it has gone it has no
    // name, and these are still to be removed.
    let pid_file = pid_path()?;
    let split_file = split_path()?;
    // Left by a pin whose end went unseen, it would be taken for this one's.
    let _ = std::fs::remove_file(&split_file);

    // A split of its own where kitty will make one. Only whether it will is
    // asked here: the shell is waiting, and opening one takes many times as long
    // as everything else, so the drawing process does that. If kitty will not,
    // say why and share the screen.
    let mut refused = None;
    let own = split::shell_window().filter(|&shell| {
        split::use_splits_layout(shell)
            .map_err(|e| refused = Some(e))
            .is_ok()
    });

    // Before the fork, so the region exists before the shell's next prompt.
    let mut stdout = io::stdout();
    if let Some(shell) = own {
        // Written down before there is a split, so that an --unpin which comes
        // first still knows it has no scroll region to undo.
        let windows = split::Windows { art: 0, shell };
        std::fs::write(&split_file, windows.record())?;
    } else {
        write!(
            stdout,
            "{}{}{}{}",
            term::CLEAR_SCREEN,
            term::scroll_region(shared.scroll_top, rows),
            term::SET_ORIGIN_MODE,
            term::HOME
        )?;
        if let Some(e) = refused {
            writeln!(stdout, "animfetch: no kitty split, pinned in place instead: {e}")?;
        }
    }
    stdout.flush()?;

    // SAFETY: getppid only reads process state.
    let shell_pid = unsafe { libc::getppid() };

    // SAFETY: single-threaded here, so the child inherits no locks.
    match unsafe { libc::fork() } {
        -1 => {
            let _ = std::fs::remove_file(&split_file);
            release_terminal();
            return Err(io::Error::last_os_error());
        }
        0 => {} // child: fall through and animate
        child => {
            // Written here rather than in the child: the parent must not return
            // to the shell until the file names the process doing the drawing,
            // or an --unpin run straight afterwards finds nothing pinned.
            write_pid_file(child)?;
            return Ok(Started::Pinned);
        }
    }

    // Leave the shell's group, or a Ctrl-C at its prompt kills the animation.
    // Not `setsid`: that drops the controlling terminal, which `tcgetpgrp` needs.
    // SAFETY: valid on self here, since we are not a session leader.
    unsafe { libc::setpgid(0, 0) };

    let own = match own {
        Some(shell) => {
            let want = shared.pane_h as u16 + 1;
            let colours = colours.filter(|_| fetch.cfg.color).unwrap_or_default();
            match split::open(shell, want, rows, &pid_file, colours).and_then(|own| {
                std::fs::write(&split_file, own.windows.record())?;
                adopt(&own)?;
                Ok(own)
            }) {
                Ok(own) => Some(own),
                Err(e) => {
                    // The shell has its prompt by now, so the screen is not
                    // taken from under it: say what happened and give up.
                    eprint!("\r\nanimfetch: could not open a kitty split: {e}\r\n");
                    let _ = std::fs::remove_file(&split_file);
                    let _ = std::fs::remove_file(&pid_file);
                    return Ok(Started::Finished);
                }
            }
        }
        None => None,
    };

    let windows = own.as_ref().map(|own| own.windows);
    let result = animate(fetch, shell_pgid, shell_pid, windows);
    let _ = std::fs::remove_file(&pid_file);

    if let Some(own) = &own {
        // The split closes itself once the lock goes, which is when we do.
        forget_split(own, &split_file);
        return result.map(|()| Started::Finished);
    }

    // Pictures outlive the scroll region unless they are taken away.
    let mut gone = String::new();
    crate::border::clear_if_supported(&mut gone);
    let _ = write!(io::stdout(), "{gone}");

    // Usually already gone by here, so best effort.
    let _ = write!(
        io::stdout(),
        "{}{}",
        term::RESET_ORIGIN_MODE,
        term::RESET_SCROLL_REGION
    );
    let _ = io::stdout().flush();
    result.map(|()| Started::Finished)
}

/// Make a new split what is drawn on.
fn adopt(own: &split::Opened) -> io::Result<()> {
    // Everything drawn from here on goes to the split. Standard input stays the
    // shell's terminal, which is how the shell is watched.
    // SAFETY: both descriptors are open, and ours.
    if unsafe { libc::dup2(own.tty.as_raw_fd(), libc::STDOUT_FILENO) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Undo what a split pin leaves behind, bar the split itself.
fn forget_split(own: &split::Opened, record: &Path) {
    own.windows.restore_shell();
    let _ = std::fs::remove_file(&own.lock_path);
    let _ = std::fs::remove_file(record);
}

/// The whole of the terminal, lent to a full-screen program while the art's
/// split is out of sight, and given back when this goes. Nothing at all where
/// the pin does not have a split.
pub struct Zoomed {
    shell: u32,
}

impl Zoomed {
    pub fn new() -> Option<Self> {
        // Only the split of the window that is asking: what is run in another
        // window is no business of this one's art.
        let mine = split::shell_window()?;
        let record = std::fs::read_to_string(split_path().ok()?).ok()?;
        let windows = split::Windows::from_record(&record)?;
        let live = windows.art != 0 && windows.shell == mine && pinned_here();
        (live && split::zoom(mine).is_ok()).then_some(Self { shell: mine })
    }
}

impl Drop for Zoomed {
    fn drop(&mut self) {
        split::unzoom(self.shell);
    }
}

/// Whether a fetch is pinned to this terminal.
pub fn pinned_here() -> bool {
    matches!(live_owner(), Ok(Some(_)))
}

/// Stop the instance pinned to this terminal, if any.
pub fn stop() -> io::Result<bool> {
    let mut stdout = io::stdout();
    let Some(ended) = end_owner(&mut stdout)? else {
        return Ok(false);
    };

    // A split took nothing of the shell's screen, so there is nothing to wipe.
    if !ended.had_split {
        write!(stdout, "{}{}", term::CLEAR_SCREEN, term::move_to(1, 1))?;
        stdout.flush()?;
    }
    Ok(true)
}

/// The pin that [`end_owner`] took down.
struct Ended {
    pid: libc::pid_t,
    had_split: bool,
}

/// Signal the pinned process, free the terminal for the next claim and take its
/// split, or its pictures and scroll region, away. `None` if nothing was there.
fn end_owner(out: &mut impl Write) -> io::Result<Option<Ended>> {
    let Some(pid) = live_owner()? else {
        return Ok(None);
    };

    // SAFETY: `pid` came from our pid file and was just confirmed alive.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let _ = std::fs::remove_file(pid_path()?);

    let record = split_path()?;
    if let Some(windows) = std::fs::read_to_string(&record)
        .ok()
        .and_then(|text| split::Windows::from_record(&text))
    {
        // Closed here and now, so a pin that follows finds the room free.
        windows.close();
        split::sweep(&pid_path()?, pid);
        let _ = std::fs::remove_file(record);
        return Ok(Some(Ended {
            pid,
            had_split: true,
        }));
    }

    let mut gone = String::new();
    crate::border::clear_if_supported(&mut gone);
    write!(
        out,
        "{gone}{}{}",
        term::RESET_ORIGIN_MODE,
        term::RESET_SCROLL_REGION
    )?;
    Ok(Some(Ended {
        pid,
        had_split: false,
    }))
}

/// Until `pid` is gone, so it cannot paint one more frame over its successor.
/// Bounded: a process that will not go is not worth hanging a shell for.
fn wait_for_exit(pid: libc::pid_t) {
    for _ in 0..50 {
        // SAFETY: signal 0 checks permission without delivering.
        if unsafe { libc::kill(pid, 0) } != 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Draw until the shell goes. `own` names the windows of a split of our own,
/// which standard output is then; otherwise it is the shell's screen.
fn animate(
    fetch: &Fetch<'_>,
    shell_pgid: libc::pid_t,
    shell_pid: libc::pid_t,
    own: Option<split::Windows>,
) -> io::Result<()> {
    let cfg = fetch.cfg;
    let mut stdout = io::stdout();
    let mut pane = match own {
        Some(_) => Pane::new(),
        None => Pane::new().with_origin_mode(),
    };

    // Only colours can change under a pinned fetch. `cfg` still owns geometry.
    let mut theme = cfg.clone();
    let mut palette = palette::Watch::new(cfg);
    // The same for a theme that follows the desktop's terminal colours.
    let mut desktop = theme_colours::Follow::new(cfg);
    // Ticked only while we hold the terminal, so nothing is read for a pane
    // that is hidden behind a full-screen program.
    let mut live = crate::fetch::Live::new(cfg, fetch.items);

    let (mut cols, mut rows) = term::size();
    let fit = |cols: u16, rows: u16| {
        if own.is_some() {
            // All of the split is the fetch's, bar the row left as a gap.
            let pane_h = usize::from(rows.saturating_sub(1)).max(1);
            let layout = Layout::within(fetch, cols, pane_h);
            (layout, Some((pane_h, 1)))
        } else {
            let layout = Layout::pinned(fetch, cols, rows);
            let split = Split::fit(&layout, cfg, rows);
            (layout, split.map(|s| (s.pane_h, s.scroll_top)))
        }
    };
    // The pane's height, and the first row below it that scrolls.
    let (mut layout, mut split) = fit(cols, rows);
    // The width and rows of both windows that the split's height was set for.
    let mut fitted = own.and_then(|_| both_windows(cols, rows));
    layout.show_borders(&mut stdout, &mut pane)?;

    let interval = cfg.frame_interval();
    let mut phase = 0usize;
    let mut next_resize_check = Instant::now() + RESIZE_POLL;
    // So we can tell when a command just finished.
    let mut had_terminal = true;

    loop {
        // Nothing signals us any more, so notice the shell leaving ourselves.
        // SAFETY: signal 0 checks permission without delivering.
        if unsafe { libc::kill(shell_pid, 0) } != 0 {
            return Ok(());
        }

        let foreground = foreground_group();
        if foreground < 0 {
            return Ok(()); // the controlling terminal went away
        }
        let holds_terminal = foreground == shell_pgid;
        // Nothing the shell runs can draw over a split of our own.
        let may_paint = own.is_some() || holds_terminal;

        // Every frame, not on the slow poll. Terminals drop the scroll region
        // when the window resizes, and until we set it again our absolute rows
        // scroll with everything else, smearing copies of the art down the
        // screen. A `size` call is an ioctl on a fd we already hold, so this is
        // far cheaper than the frame it protects.
        let (w, h) = term::size();
        if (w, h) != (cols, rows) {
            (cols, rows) = (w, h);
            (layout, split) = fit(cols, rows);
            // A failed write means the terminal is gone.
            if layout.show_borders(&mut stdout, &mut pane).is_err() {
                return Ok(());
            }

            if let (None, Some((_, top))) = (own, split) {
                reassert_region(&mut stdout, top, rows)?;
            }
            pane.invalidate();
        }

        if may_paint {
            if holds_terminal && !had_terminal {
                if own.is_none() {
                    // A full-screen program may have reset the region on exit.
                    let top = split.map_or(1, |(_, top)| top);
                    reassert_region(&mut stdout, top, rows)?;
                    pane.invalidate();
                }
                // Something else had the terminal and has finished with it.
                layout.react(bonsai::Event::Finished);
            }

            live.tick();
            layout.animate(phase, &theme);

            if let Some((pane_h, _)) = split {
                let scene = layout.scene_with(phase, live.items()).kept_within(pane_h);
                let lines = render::compose(&scene, &theme);
                // A failed write means the terminal is gone.
                let painted = pane.paint_with(&mut stdout, &lines, pane_h, |all, out| {
                    layout.draw_art(all, pane_h, &theme, out);
                });
                if painted.is_err() {
                    return Ok(());
                }
            }
            phase = phase.wrapping_add(1);
        }
        had_terminal = holds_terminal;

        if Instant::now() >= next_resize_check {
            next_resize_check = Instant::now() + RESIZE_POLL;

            // Rethemed since the last check; take the new colours. Both are
            // asked, so that neither is left to report the change next time.
            let palette = palette.changed();
            if desktop.changed() {
                let sequences = theme_colours::follow(&mut theme, !cfg.leaves_chosen);
                if may_paint && cfg.color {
                    let _ = stdout.write_all(sequences.as_bytes());
                }
                // The shell's window is a second one to dress.
                if own.is_some() && holds_terminal && cfg.color {
                    let _ = io::stderr().write_all(sequences.as_bytes());
                }
                if let Some(planting) = &fetch.animation.bonsai {
                    layout.redress(planting.species(), &theme);
                }
                pane.invalidate();
            } else if palette {
                crate::palette::apply(&mut theme);
                pane.invalidate();
            }

            // The terminal was resized, which kitty shares out by proportion:
            // give the split the height the fetch wants at this size. A change
            // in neither is the divider being dragged, and is left as it is.
            if let Some(windows) = own
                && let Some(now) = both_windows(cols, rows)
                && fitted.is_none_or(|(w, total)| w != now.0 || total.abs_diff(now.1) > 1)
            {
                fitted = Some(now);
                let whole = Layout::pinned(fetch, now.0, now.1);
                if let Some(s) = Split::fit(&whole, cfg, now.1) {
                    windows.resize(libc::STDOUT_FILENO, s.pane_h as u16 + 1);
                }
            }
        }

        std::thread::sleep(interval);
    }
}

/// The width of a split of our own, and the rows it and the shell's window have
/// between them. `rows` is the split's.
fn both_windows(cols: u16, rows: u16) -> Option<(u16, u16)> {
    let (_, shell_rows) = term::size_of(libc::STDIN_FILENO)?;
    Some((cols, rows.saturating_add(shell_rows)))
}

/// Re-establish the scroll region. Bracketed with save/restore because setting
/// a region homes the cursor, and the shell's must come back where it was.
fn reassert_region(out: &mut impl Write, top: u16, rows: u16) -> io::Result<()> {
    write!(
        out,
        "\x1b7{}{}\x1b8",
        term::scroll_region(top, rows),
        term::SET_ORIGIN_MODE
    )
}

/// The process group currently holding the terminal, or -1 if we have none.
fn foreground_group() -> libc::pid_t {
    // SAFETY: reads terminal state only.
    unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) }
}

/// Pid file keyed by terminal device, so nested shells find each other.
fn pid_path() -> io::Result<PathBuf> {
    // SAFETY: ttyname returns a static buffer or null.
    let name = unsafe {
        let raw = libc::ttyname(libc::STDIN_FILENO);
        if raw.is_null() {
            return Err(io::Error::other("not attached to a terminal"));
        }
        std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned()
    };

    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    let slug: String = name
        .trim_start_matches('/')
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    Ok(dir.join(format!("animfetch-{slug}.pid")))
}

/// Where the windows of a split pin are written down, beside the pid file.
fn split_path() -> io::Result<PathBuf> {
    Ok(pid_path()?.with_extension("split"))
}

/// The pid pinned to this terminal, if one is recorded and still running.
fn live_owner() -> io::Result<Option<libc::pid_t>> {
    let path = pid_path()?;
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    let Ok(pid) = text.trim().parse::<libc::pid_t>() else {
        return Ok(None);
    };

    // SAFETY: signal 0 tests existence without delivering anything.
    if unsafe { libc::kill(pid, 0) } == 0 {
        Ok(Some(pid))
    } else {
        // Stale file from a terminal that went away.
        let _ = std::fs::remove_file(&path);
        Ok(None)
    }
}

fn write_pid_file(pid: libc::pid_t) -> io::Result<()> {
    std::fs::write(pid_path()?, pid.to_string())
}

/// Take ownership of this terminal, or report that someone else holds it.
///
/// `create_new` is the whole point: the check and the claim are one syscall, so
/// two instances racing cannot both win. The placeholder is our own pid, which
/// is alive for as long as it matters: the parent replaces it with the child's
/// before returning, and anyone reading in between sees a live owner either way.
fn claim_terminal() -> io::Result<bool> {
    let path = pid_path()?;

    for _ in 0..2 {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                write!(file, "{}", std::process::id())?;
                return Ok(true);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // Someone owns it, or left a file behind. `live_owner` deletes
                // the file when the owner is gone, so one retry settles it.
                if live_owner()?.is_some() {
                    return Ok(false);
                }
            }
            Err(e) => return Err(e),
        }
    }

    Ok(false)
}

/// Give the claim back, for the paths that fail after taking it.
fn release_terminal() {
    if let Ok(path) = pid_path() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `claim_terminal` writes through `pid_path`, which needs a tty, so these
    /// exercise the claim logic against a path we control instead.
    fn claim_at(path: &std::path::Path, pid: libc::pid_t) -> io::Result<bool> {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut file) => {
                write!(file, "{pid}")?;
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e),
        }
    }

    #[test]
    fn only_one_claim_can_win() {
        // The bug this guards: a check followed by a separate write let two
        // instances both see no owner and both start animating the same rows.
        let dir = std::env::temp_dir().join(format!("animfetch-claim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pid");
        let _ = std::fs::remove_file(&path);

        assert!(claim_at(&path, 111).unwrap(), "first claim should win");
        assert!(!claim_at(&path, 222).unwrap(), "second claim must lose");

        // The winner's pid is the one recorded, not the loser's.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "111");

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_released_claim_can_be_taken_again() {
        let dir = std::env::temp_dir().join(format!("animfetch-rel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.pid");
        let _ = std::fs::remove_file(&path);

        assert!(claim_at(&path, 111).unwrap());
        std::fs::remove_file(&path).unwrap();
        assert!(
            claim_at(&path, 222).unwrap(),
            "release must free the terminal"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
