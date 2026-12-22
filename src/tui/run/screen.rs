use std::io::{self, Stdout, Write};

use anyhow::Result;
use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::backend::{Backend, ClearType, CrosstermBackend, WindowSize};
use ratatui::buffer::{Buffer, Cell, CellDiffOption, CellWidth};
use ratatui::layout::{Position, Size};
use ratatui::Terminal;

use crate::tui::app::App;
use crate::tui::render;

const EMOJI_PRESENTATION: char = '\u{FE0F}';
const FIRST_PICTOGRAPH: char = '\u{1F000}';
const STAND_IN: &str = "·";

pub struct Screen<W: Write = Stdout> {
    terminal: Terminal<WholeGlyphs<W>>,
    wide: Vec<Position>,
}

impl Screen {
    pub fn stdout() -> io::Result<Self> {
        Ok(Self::on(Terminal::new(WholeGlyphs::new(io::stdout()))?))
    }
}

impl<W: Write> Screen<W> {
    fn on(terminal: Terminal<WholeGlyphs<W>>) -> Self {
        Self {
            terminal,
            wide: Vec::new(),
        }
    }

    pub fn draw(&mut self, app: &mut App) -> Result<()> {
        crossterm::queue!(self.writer(), BeginSynchronizedUpdate)?;
        self.draw_with(|frame| render::render(app, frame))?;
        crossterm::execute!(self.writer(), EndSynchronizedUpdate)?;

        Ok(())
    }

    fn draw_with(&mut self, render: impl FnOnce(&mut ratatui::Frame)) -> io::Result<()> {
        let wide = &mut self.wide;

        self.terminal.draw(|frame| {
            render(frame);

            let buffer = frame.buffer_mut();
            agree_on_widths(buffer);

            for left_behind in std::mem::replace(wide, wide_glyphs(buffer)) {
                redraw_second_half(buffer, left_behind);
            }
        })?;

        Ok(())
    }

    pub fn redraw_everything(&mut self) -> io::Result<()> {
        let area = self.terminal.size()?.into();

        self.terminal.resize(area)
    }

    pub fn writer(&mut self) -> &mut impl Write {
        self.terminal.backend_mut()
    }
}

fn agree_on_widths(buffer: &mut Buffer) {
    let columns = usize::from(buffer.area.width).max(1);

    for at in 0..buffer.content.len() {
        let emoji = as_emoji(&buffer.content[at]);

        if emoji.is_none() && !is_wide(&buffer.content[at]) {
            continue;
        }

        let has_room = (at + 1) % columns != 0
            && buffer
                .content
                .get(at + 1)
                .is_some_and(|next| next.symbol() == " " && is_text(next));

        if !has_room {
            buffer.content[at].set_symbol(STAND_IN);
        } else if let Some(emoji) = emoji {
            buffer.content[at].set_symbol(&emoji);
        }
    }
}

fn as_emoji(cell: &Cell) -> Option<String> {
    let mut chars = cell.symbol().chars();
    let (Some(glyph), None) = (chars.next(), chars.next()) else {
        return None;
    };

    if glyph < FIRST_PICTOGRAPH || cell.cell_width() != 1 || !is_text(cell) {
        return None;
    }

    let emoji = format!("{glyph}{EMOJI_PRESENTATION}");

    (emoji.cell_width() == 2).then_some(emoji)
}

fn is_text(cell: &Cell) -> bool {
    match cell.diff_option {
        CellDiffOption::None | CellDiffOption::AlwaysUpdate => true,
        CellDiffOption::Skip | CellDiffOption::ForcedWidth(_) => false,
    }
}

fn is_wide(cell: &Cell) -> bool {
    is_text(cell) && cell.cell_width() > 1
}

fn is_composed(cell: &Cell) -> bool {
    is_text(cell) && cell.symbol().chars().nth(1).is_some()
}

fn wide_glyphs(buffer: &Buffer) -> Vec<Position> {
    buffer
        .area
        .positions()
        .zip(&buffer.content)
        .filter(|(_, cell)| is_wide(cell))
        .map(|(at, _)| at)
        .collect()
}

fn redraw_second_half(buffer: &mut Buffer, wide: Position) {
    if let Some(cell) = buffer.cell_mut((wide.x + 1, wide.y)) {
        if is_text(cell) {
            cell.set_diff_option(CellDiffOption::AlwaysUpdate);
        }
    }
}

pub struct WholeGlyphs<W: Write>(CrosstermBackend<W>);

impl<W: Write> WholeGlyphs<W> {
    fn new(writer: W) -> Self {
        Self(CrosstermBackend::new(writer))
    }

    fn draw_wide(&mut self, x: u16, y: u16, cell: &Cell) -> io::Result<()> {
        let mut blank = cell.clone();
        blank.set_symbol(" ");

        self.0
            .draw((x..x + cell.cell_width()).map(|column| (column, y, &blank)))?;
        self.0.draw(std::iter::once((x, y, cell)))
    }
}

impl<W: Write> Write for WholeGlyphs<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Write::flush(&mut self.0)
    }
}

impl<W: Write> Backend for WholeGlyphs<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let mut run = Vec::new();
        let mut covered = None;

        for (x, y, cell) in content {
            if covered.is_some_and(|(row, end)| row == y && x < end) {
                continue;
            }

            covered = None;

            if is_wide(cell) {
                self.0.draw(run.drain(..))?;
                self.draw_wide(x, y, cell)?;
                covered = Some((y, x + cell.cell_width()));
            } else {
                run.push((x, y, cell));

                if is_composed(cell) {
                    self.0.draw(run.drain(..))?;
                }
            }
        }

        self.0.draw(run.into_iter())
    }

    fn append_lines(&mut self, n: u16) -> io::Result<()> {
        self.0.append_lines(n)
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.0.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.0.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        self.0.get_cursor_position()
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.0.set_cursor_position(position)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.0.clear()
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        self.0.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        self.0.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.0.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ratatui::style::Modifier;
    use ratatui::text::Line;
    use ratatui::{TerminalOptions, Viewport};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[derive(Clone, Default)]
    struct Recorder(Rc<RefCell<Vec<u8>>>);

    impl Recorder {
        fn take(&self) -> Result<String, std::string::FromUtf8Error> {
            String::from_utf8(self.0.take())
        }
    }

    impl Write for Recorder {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn frames(texts: &[&str]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let area = ratatui::layout::Rect::new(0, 0, 12, 1);
        let options = TerminalOptions {
            viewport: Viewport::Fixed(area),
        };
        let written = Recorder::default();
        let mut screen = Screen::on(Terminal::with_options(
            WholeGlyphs::new(written.clone()),
            options,
        )?);
        let mut drawn = Vec::new();

        for text in texts {
            screen.draw_with(|frame| frame.render_widget(Line::raw(*text), area))?;
            drawn.push(without_colours(&written.take()?));
        }

        Ok(drawn)
    }

    fn without_colours(bytes: &str) -> String {
        let mut parts = bytes.split("\x1b[");
        let mut out = parts.next().unwrap_or_default().to_string();

        for part in parts {
            match part.split_once('m') {
                Some((codes, text)) if codes.chars().all(|c| c.is_ascii_digit() || c == ';') => {
                    out.push_str(text)
                }
                _ => {
                    out.push_str("\x1b[");
                    out.push_str(part);
                }
            }
        }

        out
    }

    #[test]
    fn both_halves_of_an_emoji_are_cleared_when_it_goes() -> TestResult {
        for emoji in ["🤖", "❤️", "👍"] {
            let drawn = frames(&[&format!("a{emoji}  b"), "a    b"])?;

            assert!(drawn[1].contains("\x1b[1;2H  "), "{:?}", drawn[1]);
        }

        Ok(())
    }

    #[test]
    fn text_after_an_emoji_is_placed_by_position() -> TestResult {
        for emoji in ["🤖", "❤️"] {
            let drawn = frames(&["zzzzzzzz", &format!("a{emoji}bc")])?;

            assert!(
                drawn[1].contains(&format!("\x1b[1;2H  \x1b[1;2H{emoji}\x1b[1;4Hbc")),
                "{:?}",
                drawn[1]
            );
        }

        Ok(())
    }

    #[test]
    fn text_after_a_combined_character_is_placed_by_position() -> TestResult {
        let drawn = frames(&["zzzzzzzz", "ae\u{301}bc"])?;

        assert!(drawn[1].contains("ae\u{301}\x1b[1;3Hbc"), "{:?}", drawn[1]);

        Ok(())
    }

    #[test]
    fn an_emoji_that_moves_one_column_is_still_placed_whole() -> TestResult {
        let drawn = frames(&["a❤️bcdef", "aa❤️cdef"])?;

        assert!(
            drawn[1].contains("\x1b[1;3H  \x1b[1;3H❤️"),
            "{:?}",
            drawn[1]
        );

        Ok(())
    }

    #[test]
    fn an_emoji_whose_second_half_is_covered_gives_way() {
        let mut buffer = Buffer::with_lines(["a🤖  "]);
        buffer.content[2].set_symbol("│");

        agree_on_widths(&mut buffer);

        assert_eq!(buffer.content[1].symbol(), STAND_IN);
        assert_eq!(buffer.content[2].symbol(), "│");
    }

    #[test]
    fn a_pictograph_terminals_disagree_on_takes_two_columns() -> TestResult {
        let drawn = frames(&["🛠 fix", "🛠fix"])?;

        assert!(drawn[0].contains("🛠\u{FE0F}\x1b[1;3Hfix"), "{:?}", drawn[0]);
        assert!(drawn[1].contains("·fix"), "{:?}", drawn[1]);

        Ok(())
    }

    #[test]
    fn cells_that_carry_an_image_are_left_alone() {
        let mut buffer = Buffer::with_lines(["🛠  "]);
        buffer.content[0].set_diff_option(CellDiffOption::Skip);

        agree_on_widths(&mut buffer);

        assert_eq!(buffer.content[0].symbol(), "🛠");
    }

    #[test]
    fn a_blank_drawn_under_an_emoji_keeps_its_style() -> TestResult {
        let written = Recorder::default();
        let mut backend = WholeGlyphs::new(written.clone());
        let mut cell = Cell::new("🤖");
        cell.modifier = Modifier::REVERSED;

        backend.draw(std::iter::once((0, 0, &cell)))?;

        let bytes = written.take()?;
        assert!(bytes.contains("\x1b[7m  "), "{bytes:?}");

        Ok(())
    }
}
