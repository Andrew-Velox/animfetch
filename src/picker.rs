//! Choosing a preset or a colour theme: the list below, and above it the fetch
//! as that choice draws it, animating, changing as you move through the list.

use std::cell::OnceCell;
use std::io::{self, Write};
use std::time::Instant;

use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use crossterm::{execute, terminal};

use crate::anim::Animation;
use crate::border::{self, Borders};
use crate::color::{RESET, Rgb};
use crate::config::Config;
use crate::fetch::{Item, Live};
use crate::layout::{Fetch, Layout};
use crate::pin;
use crate::render::{self, Pane};
use crate::term;

/// One name in the list.
pub struct Entry {
    pub name: String,
    pub description: String,
    /// The colour that stands for it.
    pub swatch: Rgb,
}

/// For choices that colour the whole terminal, which a preview does to the one
/// it is shown on.
pub struct Recolour<'a> {
    /// What gives the terminal the colours of the entry at this place.
    pub show: &'a dyn Fn(usize) -> String,
    /// What puts back the colours it had, if it is left without a choice.
    pub restore: String,
}

/// An entry that, taken, asks for a name instead of being the choice.
pub struct Naming<'a> {
    /// Where in the list it is.
    pub entry: usize,
    /// What a name would do: `Ok(false)` is free, `Ok(true)` replaces one, and
    /// an error says why it will not do.
    pub check: &'a dyn Fn(&str) -> Result<bool, String>,
}

/// How a list was left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    Entry(usize),
    /// A name typed for the [`Naming`] entry.
    Named(String),
}

/// A name being typed.
#[derive(Debug, Default, PartialEq, Eq)]
struct Typing {
    name: String,
    /// What the last Enter ran into.
    said: String,
    /// The name Enter must be pressed on again, as it replaces one.
    replacing: Option<String>,
}

/// What a key did to a name being typed.
#[derive(Debug, PartialEq, Eq)]
enum Typed {
    On,
    Done(String),
    Back,
    Leave,
}

impl Typing {
    fn key(&mut self, key: KeyEvent, check: &dyn Fn(&str) -> Result<bool, String>) -> Typed {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Char('c' | 'd') if ctrl => return Typed::Leave,
            KeyCode::Char('u') if ctrl => self.name.clear(),
            KeyCode::Esc => return Typed::Back,
            KeyCode::Backspace => {
                self.name.pop();
            }
            KeyCode::Char(c) if !ctrl && !c.is_control() && self.name.len() < 40 => {
                self.name.push(c.to_ascii_lowercase());
            }
            KeyCode::Enter => {
                let name = self.name.clone();
                match check(&name) {
                    Ok(true) if self.replacing.as_ref() != Some(&name) => {
                        self.said = format!("{name} exists: Enter again to replace it");
                        self.replacing = Some(name);
                    }
                    Ok(_) => return Typed::Done(name),
                    Err(why) => self.said = why,
                }
                return Typed::On;
            }
            _ => return Typed::On,
        }
        self.said.clear();
        self.replacing = None;
        Typed::On
    }

    /// The line it is typed on, in place of the hint.
    fn line(&self, cols: usize) -> String {
        let after = if self.said.is_empty() {
            "Enter: save    Esc: back"
        } else {
            &self.said
        };
        let asked = format!("Save your look as: {}\u{2588}    {after}", self.name);
        cut(&asked, cols)
    }
}

/// Everything one preview is drawn from.
pub struct Prepared {
    pub cfg: Config,
    pub animation: Animation,
    pub borders: Option<Borders>,
    pub title: String,
    pub items: Vec<Item>,
}

const ENTER_ALTERNATE: &str = "\x1b[?1049h";
const LEAVE_ALTERNATE: &str = "\x1b[?1049l";
const REVERSE: &str = "\x1b[7m";
const BOLD: &str = "\x1b[1m";
/// Set the terminal's colours aside, and take them back: kitty restores
/// exactly what it had. Others ignore both.
const PUSH_COLOURS: &str = "\x1b]30001\x1b\\";
const POP_COLOURS: &str = "\x1b]30101\x1b\\";
/// Shows the colours the terminal had when the list was opened, where the
/// terminal can bring them back.
pub const ORIGINAL_COLOURS: &str = "\x1b]30101\x1b\\\x1b]30001\x1b\\";
/// Rows the sample of the terminal's colours takes, and the gap after it.
const SAMPLE: usize = 3;

/// The fewest columns one name in the list takes.
const CELL: usize = 16;
/// The most names side by side.
const ACROSS: usize = 6;
/// Rows the preview is not squeezed below while the list can scroll instead.
const PREVIEW: usize = 12;
/// Rows it is not stretched beyond, which leaves the list close under it.
/// The same for every theme, so the list never moves under the pointer.
const TALLEST: usize = 24;

/// Where the list sits and which part of it shows. Rows and columns count
/// from `0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Grid {
    /// Names side by side.
    across: usize,
    /// Rows of names on screen.
    shown: usize,
    /// The first row of the list that is on screen.
    first: usize,
    /// Rows for the preview, from the top of the screen.
    preview: usize,
    /// Rows between the preview and the list, for a sample of the colours.
    extra: usize,
    /// Columns each name takes.
    cell: usize,
    count: usize,
}

impl Grid {
    #[cfg(test)]
    fn new(count: usize, cols: u16, rows: u16, selected: usize) -> Self {
        Self::with_cell(count, cols, rows, selected, 0, CELL)
    }

    /// `extra` rows are wanted above the list, and given where there is room.
    /// Each name has `cell` columns.
    fn with_cell(
        count: usize,
        cols: u16,
        rows: u16,
        selected: usize,
        extra: usize,
        cell: usize,
    ) -> Self {
        let rows = rows as usize;
        let extra = if rows >= PREVIEW + 3 * extra { extra } else { 0 };
        let rows = rows.saturating_sub(extra);
        let across = (cols as usize / cell).clamp(1, ACROSS);
        let all = count.div_ceil(across).max(1);
        // A blank row, the heading and the hint go round the names.
        let room = rows.saturating_sub(3 + PREVIEW).max(rows.saturating_sub(3) / 3);
        let shown = all.min(room.max(1));
        let first = (selected / across + 1).saturating_sub(shown);
        Self {
            across,
            shown,
            first,
            preview: rows.saturating_sub(shown + 3).min(TALLEST),
            extra,
            cell,
            count,
        }
    }

    /// The screen row of the heading above the names.
    fn heading(&self) -> usize {
        self.preview + 1 + self.extra
    }

    /// Where name `i` is drawn, if it is on screen.
    fn place(&self, i: usize) -> Option<(usize, usize)> {
        let row = (i / self.across).checked_sub(self.first)?;
        (row < self.shown).then(|| (self.heading() + 1 + row, i % self.across * self.cell))
    }

    /// Which name is at this screen row and column.
    fn at(&self, row: usize, col: usize) -> Option<usize> {
        let row = row.checked_sub(self.heading() + 1)?;
        let across = col / self.cell;
        if row >= self.shown || across >= self.across {
            return None;
        }
        let i = (self.first + row) * self.across + across;
        (i < self.count).then_some(i)
    }

    /// Where a key takes the selection from `from`.
    fn step(&self, from: usize, key: KeyCode) -> usize {
        let last = self.count.saturating_sub(1);
        match key {
            KeyCode::Left | KeyCode::Char('h') => from.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => (from + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => from.checked_sub(self.across).unwrap_or(from),
            KeyCode::Down | KeyCode::Char('j') => {
                // Onto a shorter last row from beyond its end: its last name.
                if from / self.across < last / self.across {
                    (from + self.across).min(last)
                } else {
                    from
                }
            }
            KeyCode::Tab => (from + 1) % self.count.max(1),
            KeyCode::BackTab => from.checked_sub(1).unwrap_or(last),
            KeyCode::Home => 0,
            KeyCode::End => last,
            _ => from,
        }
    }
}

/// What an event asks of the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Show(usize),
    Take(usize),
    Leave,
}

fn on_key(grid: Grid, selected: usize, key: KeyEvent) -> Wanted {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Enter => Wanted::Take(selected),
        KeyCode::Esc | KeyCode::Backspace | KeyCode::Char('q') => Wanted::Leave,
        KeyCode::Char('c' | 'd') if ctrl => Wanted::Leave,
        code => Wanted::Show(grid.step(selected, code)),
    }
}

fn on_mouse(grid: Grid, selected: usize, mouse: MouseEvent) -> Wanted {
    let under = grid.at(mouse.row as usize, mouse.column as usize);
    match mouse.kind {
        MouseEventKind::Moved => Wanted::Show(under.unwrap_or(selected)),
        MouseEventKind::Down(MouseButton::Left) => {
            under.map_or(Wanted::Show(selected), Wanted::Take)
        }
        MouseEventKind::ScrollUp => Wanted::Show(grid.step(selected, KeyCode::Left)),
        MouseEventKind::ScrollDown => Wanted::Show(grid.step(selected, KeyCode::Right)),
        _ => Wanted::Show(selected),
    }
}

/// `text` cut to `width` characters. For plain text only.
fn cut(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

/// A few lines in the terminal's own sixteen colours, so that they show
/// whatever those are at the moment.
fn sample() -> [String; 2] {
    let mut blocks = String::from(" ");
    for n in 0..16 {
        blocks.push_str(&format!("\x1b[48;5;{n}m    "));
    }
    blocks.push_str(RESET);
    let line = format!(
        " \x1b[32myou\x1b[0m \x1b[34m~/project\x1b[0m $ ls   \x1b[1;34msrc/\x1b[0m  \
         \x1b[32mrun.sh\x1b[0m  \x1b[31mbackup.zip\x1b[0m  \x1b[35mphoto.png\x1b[0m  \
         \x1b[36mlink\x1b[0m  \x1b[33mnotes\x1b[0m{RESET}"
    );
    [blocks, line]
}

/// The heading, the names and the hint.
fn list(
    grid: Grid,
    title: &str,
    entries: &[Entry],
    selected: usize,
    current: Option<usize>,
    cols: u16,
    leave: &str,
) -> String {
    let cols = cols as usize;
    let colour = std::env::var_os("NO_COLOR").is_none();
    let mut out = String::new();
    let at = |out: &mut String, row: usize, col: usize| {
        out.push_str(&term::move_to(row as u16 + 1, col as u16 + 1));
    };

    at(&mut out, grid.heading(), 0);
    let about = entries.get(selected).map_or("", |t| t.description.as_str());
    let heading = cut(&format!("{title}  {about}"), cols);
    let split = heading
        .char_indices()
        .nth(title.chars().count())
        .map_or(heading.len(), |(i, _)| i);
    let (name, rest) = heading.split_at(split);
    out.push_str(&format!("\x1b[2K{BOLD}{name}{RESET}{rest}"));

    for row in 0..grid.shown {
        at(&mut out, grid.heading() + 1 + row, 0);
        out.push_str("\x1b[2K");
    }
    for (i, entry) in entries.iter().enumerate() {
        let Some((row, col)) = grid.place(i) else {
            continue;
        };
        at(&mut out, row, col);
        let width = grid.cell.min(cols);
        let mark = if current == Some(i) { " ✓" } else { "  " };
        let label = cut(&entry.name, width.saturating_sub(6));
        let pad = " ".repeat(width.saturating_sub(6 + label.chars().count()));
        if i == selected {
            if colour {
                let back = entry.swatch;
                back.bg(&mut out);
                back.contrast().fg(&mut out);
            } else {
                out.push_str(REVERSE);
            }
            out.push_str(&format!(" ▸ {label}{mark}{pad}{RESET}"));
        } else {
            out.push(' ');
            if colour {
                entry.swatch.fg(&mut out);
            }
            out.push_str(&format!("●{RESET} {label}{mark}"));
        }
    }

    at(&mut out, grid.heading() + 1 + grid.shown, 0);
    let hint = format!("arrows or mouse: preview    Enter or click: choose    Esc: {leave}");
    out.push_str(&format!("\x1b[2K{}", cut(&hint, cols)));
    out
}

/// The screen the picker draws on, given back however it ends. Held, it stays
/// up from one list to the next.
pub struct Screen {
    /// What undoes the recolouring, for a list that does any.
    restore: Option<String>,
    /// The terminal's other splits, out of the way: a pin's art has a split of
    /// its own, and a second fetch below it is not wanted. Dropped after the
    /// screen is given back, which is when they return.
    _alone: Option<pin::Zoomed>,
}

impl Screen {
    fn enter(restore: Option<String>) -> io::Result<Self> {
        // First, so everything below is sized for the whole terminal.
        let alone = pin::Zoomed::new();
        terminal::enable_raw_mode()?;
        let screen = Self {
            restore,
            _alone: alone,
        };
        let mut out = io::stdout();
        if screen.restore.is_some() {
            write!(out, "{PUSH_COLOURS}")?;
        }
        // A pin on this terminal leaves a scroll region and rows counted from
        // inside it. Neither is wanted here, and the pin puts them back.
        write!(
            out,
            "{ENTER_ALTERNATE}{}{}{}{}",
            term::RESET_ORIGIN_MODE,
            term::RESET_SCROLL_REGION,
            term::HIDE_CURSOR,
            term::CLEAR_SCREEN
        )?;
        execute!(out, EnableMouseCapture)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let mut gone = String::new();
        // First what any terminal understands, then what puts kitty's own
        // colours back exactly.
        if let Some(restore) = &self.restore {
            gone.push_str(restore);
            gone.push_str(POP_COLOURS);
        }
        border::clear_if_supported(&mut gone);
        let _ = write!(out, "{gone}");
        let _ = execute!(out, DisableMouseCapture);
        let _ = write!(out, "{}{LEAVE_ALTERNATE}", term::SHOW_CURSOR);
        let _ = out.flush();
        let _ = terminal::disable_raw_mode();
    }
}

/// The name being typed, on the hint's row.
fn ask(grid: Grid, typing: &Typing, cols: u16) -> String {
    let at = term::move_to((grid.heading() + 2 + grid.shown) as u16, 1);
    format!("{at}\x1b[2K{BOLD}{}{RESET}", typing.line(cols as usize))
}

/// Show one list, on a screen of its own, until an entry is taken or the list
/// is left. `prepare` readies an entry's preview, the first time it is looked
/// at.
pub fn pick(
    title: &str,
    entries: &[Entry],
    current: Option<usize>,
    recolour: Option<Recolour<'_>>,
    naming: Option<Naming<'_>>,
    prepare: impl Fn(usize) -> Result<Prepared, String>,
) -> io::Result<Option<Picked>> {
    if entries.is_empty() {
        return Ok(None);
    }
    let _screen = Screen::enter(recolour.as_ref().map(|r| r.restore.clone()))?;
    show(title, entries, current, recolour, naming, "cancel", prepare)
}

impl Screen {
    /// A screen to show several lists on, one after another.
    pub fn hold() -> io::Result<Self> {
        Self::enter(None)
    }

    /// Show one of them. `leave` says what Escape does from it.
    pub fn pick(
        &self,
        title: &str,
        entries: &[Entry],
        current: Option<usize>,
        leave: &str,
        prepare: impl Fn(usize) -> Result<Prepared, String>,
    ) -> io::Result<Option<usize>> {
        let picked = show(title, entries, current, None, None, leave, prepare)?;
        Ok(match picked {
            Some(Picked::Entry(i)) => Some(i),
            _ => None,
        })
    }
}

/// A list on the screen already up.
fn show(
    title: &str,
    entries: &[Entry],
    current: Option<usize>,
    recolour: Option<Recolour<'_>>,
    naming: Option<Naming<'_>>,
    leave: &str,
    prepare: impl Fn(usize) -> Result<Prepared, String>,
) -> io::Result<Option<Picked>> {
    if entries.is_empty() {
        return Ok(None);
    }
    let ready: Vec<OnceCell<Result<Prepared, String>>> =
        entries.iter().map(|_| OnceCell::new()).collect();
    let mut out = io::stdout();
    let (mut cols, mut rows) = term::size();
    let mut selected = current.unwrap_or(0).min(entries.len() - 1);
    let extra = if recolour.is_some() { SAMPLE } else { 0 };
    let longest = entries.iter().map(|e| e.name.chars().count()).max();
    let cell = (longest.unwrap_or(0) + 6).clamp(CELL, 24);

    let mut typing: Option<Typing> = None;

    // Once round for each entry looked at, and each size of terminal.
    'show: loop {
        let grid = Grid::with_cell(entries.len(), cols, rows, selected, extra, cell);
        let prepared = ready[selected].get_or_init(|| prepare(selected));

        let mut wipe = String::new();
        if let Some(recolour) = &recolour {
            wipe.push_str(&(recolour.show)(selected));
        }
        border::clear_if_supported(&mut wipe);
        write!(out, "{wipe}{}", term::CLEAR_SCREEN)?;
        write!(out, "{}", list(grid, title, entries, selected, current, cols, leave))?;
        if grid.extra > 0 {
            for (i, line) in sample().iter().enumerate() {
                // Cut by the terminal itself, with wrapping off.
                let at = term::move_to((grid.preview + 2 + i) as u16, 1);
                write!(out, "{at}\x1b[?7l{line}\x1b[?7h")?;
            }
        }

        let fetch = prepared.as_ref().ok().map(|p| Fetch {
            animation: &p.animation,
            cfg: &p.cfg,
            title: &p.title,
            items: &p.items,
            borders: p.borders.as_ref(),
        });
        let mut pane = Pane::new();
        let mut preview = match &fetch {
            Some(fetch) => {
                let layout = Layout::within(fetch, cols, grid.preview);
                layout.show_borders(&mut out, &mut pane)?;
                Some((layout, fetch.cfg, Live::new(fetch.cfg, fetch.items)))
            }
            None => None,
        };
        if let Some(typing) = &typing {
            write!(out, "{}", ask(grid, typing, cols))?;
        }
        if let Err(why) = prepared {
            write!(out, "{}{}", term::move_to(2, 3), cut(why, cols as usize))?;
        }
        out.flush()?;

        let interval = preview
            .as_ref()
            .map_or_else(|| Config::default().frame_interval(), |p| p.1.frame_interval());
        let mut next_frame = Instant::now() + interval;
        let mut phase = 0usize;

        loop {
            if let Some((layout, cfg, live)) = &mut preview {
                live.tick();
                layout.animate(phase, cfg);
                let scene = layout.scene_with(phase, live.items()).kept_within(grid.preview);
                let lines = render::compose(&scene, cfg);
                pane.paint_with(&mut out, &lines, grid.preview, |all, buf| {
                    layout.draw_art(all, grid.preview, cfg, buf);
                })?;
            }

            while let Some(remaining) = next_frame.checked_duration_since(Instant::now()) {
                if !event::poll(remaining)? {
                    break;
                }
                // Take everything waiting before drawing: a pointer crossing
                // the list passes many names, and only the last one matters.
                let mut choice = selected;
                loop {
                    let wanted = match event::read()? {
                        Event::Resize(w, h) => {
                            (cols, rows) = (w, h);
                            selected = choice;
                            continue 'show;
                        }
                        // While a name is typed the keys are its own, and the
                        // pointer is left to wander.
                        Event::Key(key) if key.kind == KeyEventKind::Press => {
                            match (&mut typing, &naming) {
                                (Some(name), Some(naming)) => {
                                    match name.key(key, naming.check) {
                                        Typed::On => write!(out, "{}", ask(grid, name, cols))?,
                                        Typed::Done(name) => return Ok(Some(Picked::Named(name))),
                                        Typed::Back => {
                                            typing = None;
                                            continue 'show;
                                        }
                                        Typed::Leave => return Ok(None),
                                    }
                                    out.flush()?;
                                    Wanted::Show(choice)
                                }
                                _ => on_key(grid, choice, key),
                            }
                        }
                        Event::Mouse(mouse) if typing.is_none() => on_mouse(grid, choice, mouse),
                        _ => Wanted::Show(choice),
                    };
                    match wanted {
                        Wanted::Show(i) => choice = i,
                        Wanted::Take(i) if naming.as_ref().is_some_and(|n| n.entry == i) => {
                            selected = i;
                            typing = Some(Typing::default());
                            continue 'show;
                        }
                        Wanted::Take(i) => return Ok(Some(Picked::Entry(i))),
                        Wanted::Leave => return Ok(None),
                    }
                    if !event::poll(std::time::Duration::ZERO)? {
                        break;
                    }
                }
                if choice != selected {
                    selected = choice;
                    continue 'show;
                }
            }

            phase = phase.wrapping_add(1);
            next_frame += interval;
            let now = Instant::now();
            if next_frame < now {
                next_frame = now + interval;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::strip_sgr;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn mouse(kind: MouseEventKind, row: usize, column: usize) -> MouseEvent {
        MouseEvent {
            kind,
            column: column as u16,
            row: row as u16,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn every_name_is_found_where_it_is_drawn() {
        for (cols, rows) in [(20, 10), (40, 20), (80, 24), (120, 40), (250, 70)] {
            for count in [1, 5, 12, 40] {
                for selected in 0..count {
                    let grid = Grid::new(count, cols, rows, selected);
                    let (row, col) = grid.place(selected).expect("the selection shows");
                    assert!(row < rows as usize, "{cols}x{rows}: row {row}");
                    for i in 0..count {
                        if let Some((row, col)) = grid.place(i) {
                            assert_eq!(grid.at(row, col), Some(i));
                            assert_eq!(grid.at(row, col + CELL - 1), Some(i));
                        }
                    }
                    assert_eq!(grid.at(row, col + 1), Some(selected));
                }
            }
        }
    }

    #[test]
    fn the_preview_keeps_most_of_an_ordinary_terminal() {
        let grid = Grid::new(12, 120, 40, 0);
        assert_eq!((grid.across, grid.shown), (6, 2));
        assert_eq!(grid.preview, TALLEST);

        // A shorter one gives the preview all that the list leaves.
        let grid = Grid::new(12, 120, 24, 0);
        assert_eq!(grid.preview, 24 - 2 - 3);
    }

    #[test]
    fn arrows_move_about_and_stay_inside() {
        // Twelve names, five across: rows of 5, 5 and 2.
        let grid = Grid::new(12, 80, 40, 0);
        assert_eq!(grid.across, 5);
        let go = |from, code| grid.step(from, code);
        assert_eq!(go(0, KeyCode::Left), 0);
        assert_eq!(go(0, KeyCode::Up), 0);
        assert_eq!(go(0, KeyCode::Right), 1);
        assert_eq!(go(1, KeyCode::Down), 6);
        assert_eq!(go(9, KeyCode::Down), 11, "onto the short last row");
        assert_eq!(go(11, KeyCode::Down), 11);
        assert_eq!(go(11, KeyCode::Right), 11);
        assert_eq!(go(11, KeyCode::Up), 6);
        assert_eq!(go(11, KeyCode::Tab), 0);
        assert_eq!(go(0, KeyCode::BackTab), 11);
        assert_eq!(go(3, KeyCode::End), 11);
    }

    #[test]
    fn hovering_previews_and_clicking_takes() {
        let grid = Grid::new(12, 80, 40, 0);
        let (row, col) = grid.place(7).unwrap();

        let hover = mouse(MouseEventKind::Moved, row, col + 3);
        assert_eq!(on_mouse(grid, 0, hover), Wanted::Show(7));
        let click = mouse(MouseEventKind::Down(MouseButton::Left), row, col);
        assert_eq!(on_mouse(grid, 0, click), Wanted::Take(7));

        // Off the list the pointer changes nothing, and a click takes nothing.
        let away = mouse(MouseEventKind::Moved, 2, 2);
        assert_eq!(on_mouse(grid, 4, away), Wanted::Show(4));
        let stray = mouse(MouseEventKind::Down(MouseButton::Left), 2, 2);
        assert_eq!(on_mouse(grid, 4, stray), Wanted::Show(4));
    }

    #[test]
    fn enter_takes_and_the_ways_out_leave() {
        let grid = Grid::new(12, 80, 40, 0);
        assert_eq!(on_key(grid, 3, key(KeyCode::Enter)), Wanted::Take(3));
        for code in [KeyCode::Esc, KeyCode::Backspace, KeyCode::Char('q')] {
            assert_eq!(on_key(grid, 3, key(code)), Wanted::Leave);
        }
        let interrupt = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(on_key(grid, 3, interrupt), Wanted::Leave);
    }

    fn entries() -> Vec<Entry> {
        ["one", "two", "three", "a-much-longer-name"]
            .map(|name| Entry {
                name: name.to_string(),
                description: format!("about {name}"),
                swatch: Rgb(1, 2, 3),
            })
            .into()
    }

    #[test]
    fn the_list_names_every_entry_and_marks_the_one_in_use() {
        let entries = entries();
        let grid = Grid::with_cell(entries.len(), 120, 40, 1, 0, 24);
        let text = strip_sgr(&list(grid, "Themes", &entries, 1, Some(2), 120, "back"));
        for entry in &entries {
            assert!(text.contains(&entry.name), "{} missing", entry.name);
        }
        assert!(text.contains("▸ two"));
        assert!(text.contains("three ✓"));
        assert!(text.contains("Themes") && text.contains("about two"));
        assert!(text.contains("Esc: back"), "{text}");
    }

    #[test]
    fn the_sample_sits_between_the_preview_and_the_list_where_there_is_room() {
        let grid = Grid::with_cell(13, 120, 40, 0, SAMPLE, CELL);
        assert_eq!(grid.extra, SAMPLE);
        assert_eq!(grid.heading(), grid.preview + 1 + SAMPLE);
        let last = grid.heading() + grid.shown + 1;
        assert!(last < 40, "the hint is off the screen: row {last}");

        // A short terminal keeps its rows for the preview and the list.
        assert_eq!(Grid::with_cell(13, 80, 18, 0, SAMPLE, CELL).extra, 0);
    }

    fn type_into(typing: &mut Typing, keys: &str) -> Typed {
        let check = |name: &str| match name {
            "" => Err("a preset needs a name".to_string()),
            "old" => Ok(true),
            _ => Ok(false),
        };
        let mut last = Typed::On;
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '<' => KeyCode::Backspace,
                '!' => KeyCode::Esc,
                c => KeyCode::Char(c),
            };
            last = typing.key(key(code), &check);
        }
        last
    }

    #[test]
    fn a_name_is_typed_corrected_and_given() {
        let mut typing = Typing::default();
        assert_eq!(type_into(&mut typing, "Minx<e\n"), Typed::Done("mine".into()));
        // Letters that choose things in the list are only letters here.
        let mut typing = Typing::default();
        assert_eq!(type_into(&mut typing, "qjkhl"), Typed::On);
        assert_eq!(typing.name, "qjkhl");
        assert_eq!(type_into(&mut typing, "!"), Typed::Back);
    }

    #[test]
    fn a_refused_name_says_why_and_stays() {
        let mut typing = Typing::default();
        assert_eq!(type_into(&mut typing, "\n"), Typed::On);
        assert!(typing.line(80).contains("a preset needs a name"));
        type_into(&mut typing, "a");
        assert!(!typing.line(80).contains("needs a name"), "still scolding");
    }

    #[test]
    fn replacing_one_takes_a_second_enter() {
        let mut typing = Typing::default();
        assert_eq!(type_into(&mut typing, "old\n"), Typed::On);
        assert!(typing.line(80).contains("Enter again to replace"));
        assert_eq!(type_into(&mut typing, "\n"), Typed::Done("old".into()));

        // Changing the name takes the second Enter back.
        let mut typing = Typing::default();
        type_into(&mut typing, "old\n<d");
        assert_eq!(type_into(&mut typing, "\n"), Typed::On);
    }

    #[test]
    fn the_sample_uses_only_the_terminals_own_colours() {
        let text = sample().concat();
        assert!(!text.contains(";2;"), "a fixed colour would not change");
        for n in 0..16 {
            assert!(text.contains(&format!("48;5;{n}m")));
        }
    }
}
