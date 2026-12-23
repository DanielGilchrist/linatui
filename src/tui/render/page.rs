use std::collections::HashSet;
use std::num::NonZeroU16;

use ratatui::{
    layout::{Rect, Size},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph},
    Frame,
};
use ratatui_image::sliced::{SignedPosition, SlicedImage};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::image::{self, DrawnImage, Placeholder, Shown};
use super::theme;
use crate::api::ImageUrl;
use crate::tui::cache::Remote;
use crate::tui::markdown::{ImagePlacement, Rendered};
use crate::tui::spinner::Spinner;
use crate::tui::workspace::ImageStore;

pub const PLACEHOLDER_ROWS: u16 = 6;
const NARROWEST_TEXT: usize = 8;

#[derive(Clone)]
struct Placed {
    image: ImagePlacement,
    top: usize,
    rows: u16,
    indent: u16,
    expanded: bool,
}

pub struct Sizing<'a> {
    pub max_rows: NonZeroU16,
    pub images: &'a ImageStore,
    pub expanded: &'a HashSet<ImageUrl>,
}

pub struct Page {
    pub width: usize,
    pub lines: Vec<Line<'static>>,
    pub spots: Vec<(usize, usize)>,
    pub highlighted: Option<usize>,
    placed: Vec<Placed>,
}

pub fn saturating_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

impl Page {
    pub fn new(width: usize) -> Self {
        Self {
            width,
            lines: Vec::new(),
            spots: Vec::new(),
            highlighted: None,
            placed: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn push(&mut self, line: impl Into<Line<'static>>) {
        self.lines.push(line.into());
    }

    pub fn blank(&mut self) {
        self.push("");
    }

    pub fn push_wrapped(&mut self, line: Line<'static>, lead: &[Span<'static>]) {
        self.lines.extend(wrap(&line, self.width, lead));
    }

    pub fn section(&mut self, text: &str) {
        let rule = self.width.saturating_sub(text.width() + 1);

        self.push(vec![
            Span::styled(format!("{text} "), theme::section()),
            Span::styled("─".repeat(rule), theme::dim()),
        ]);
    }

    pub fn push_rendered(
        &mut self,
        rendered: &Rendered,
        lead: &[Span<'static>],
        sizing: &Sizing<'_>,
    ) {
        let indent = saturating_u16(lead.iter().map(Span::width).sum());

        for (index, line) in rendered.lines.iter().enumerate() {
            let top = self.lines.len();
            self.push_wrapped(line.clone(), lead);

            let Some(image) = rendered.images.iter().find(|image| image.top == index) else {
                continue;
            };

            let expanded = sizing.expanded.contains(&image.url);
            let rows = self.image_rows(&image.url, indent, expanded, sizing);

            for _ in self.lines.len()..top + usize::from(rows) {
                self.push(lead.to_vec());
            }

            self.placed.push(Placed {
                image: image.clone(),
                top,
                rows,
                indent,
                expanded,
            });
        }
    }

    fn image_rows(&self, url: &ImageUrl, indent: u16, expanded: bool, sizing: &Sizing<'_>) -> u16 {
        if !expanded {
            return 1;
        }

        let width = saturating_u16(self.width).saturating_sub(indent);

        sizing
            .images
            .get(url)
            .and_then(Remote::value)
            .map_or(PLACEHOLDER_ROWS, |loaded| {
                loaded.rows_for(width, sizing.max_rows)
            })
    }

    pub fn texts(&self) -> Vec<String> {
        self.lines.iter().map(ToString::to_string).collect()
    }

    pub fn draw(
        &self,
        frame: &mut Frame,
        area: Rect,
        from: usize,
        images: &ImageStore,
        spinner: Spinner,
    ) -> Vec<DrawnImage> {
        let shown: Vec<Line> = self
            .lines
            .iter()
            .skip(from)
            .take(usize::from(area.height))
            .cloned()
            .collect();

        frame.render_widget(Paragraph::new(shown), area);

        let row = self
            .highlighted
            .and_then(|line| line.checked_sub(from))
            .filter(|row| *row < usize::from(area.height));

        if let Some(row) = row {
            frame.buffer_mut().set_style(
                Rect {
                    y: area.y.saturating_add(saturating_u16(row)),
                    height: 1,
                    ..area
                },
                theme::selected(),
            );
        }

        self.placed
            .iter()
            .filter(|placed| placed.expanded)
            .filter_map(|placed| {
                let spot = self.spot(placed, area, from)?;

                draw_image(frame, spot, placed, images, spinner)
            })
            .collect()
    }

    fn spot(&self, placed: &Placed, area: Rect, from: usize) -> Option<Spot> {
        let hidden_above = from.saturating_sub(placed.top);
        let below = placed.top.saturating_sub(from);
        let rows = usize::from(placed.rows).checked_sub(hidden_above)?;
        let visible = rows.min(usize::from(area.height).checked_sub(below)?);

        if visible == 0 {
            return None;
        }

        let width = saturating_u16(self.width).min(area.width);

        Some(Spot {
            visible: Rect {
                x: area.x.saturating_add(placed.indent),
                y: area.y.saturating_add(saturating_u16(below)),
                width: width.saturating_sub(placed.indent),
                height: saturating_u16(visible),
            },
            offset: i16::try_from(hidden_above)
                .unwrap_or(i16::MAX)
                .saturating_neg(),
        })
    }
}

#[derive(Clone, Copy)]
struct Spot {
    visible: Rect,
    offset: i16,
}

fn draw_image(
    frame: &mut Frame,
    spot: Spot,
    placed: &Placed,
    images: &ImageStore,
    spinner: Spinner,
) -> Option<DrawnImage> {
    frame.render_widget(Clear, spot.visible);

    let natural = Size::new(spot.visible.width, placed.rows);
    let cell = images.get(&placed.image.url);

    match &image::shown(cell, natural) {
        Shown::Drawn(encoded) => {
            let position = SignedPosition::from((0, spot.offset));

            frame.render_widget(SlicedImage::new(encoded.sliced(), position), spot.visible);
        }
        Shown::Placeholder(placeholder) => {
            draw_placeholder(frame, spot.visible, &placed.image, placeholder, spinner);
        }
    }

    cell.and_then(Remote::value).map(|_| DrawnImage {
        url: placed.image.url.clone(),
        size: natural,
    })
}

fn draw_placeholder(
    frame: &mut Frame,
    rect: Rect,
    placement: &ImagePlacement,
    placeholder: &Placeholder,
    spinner: Spinner,
) {
    let label = if placement.alt.is_empty() {
        "image"
    } else {
        placement.alt.as_str()
    };

    let block = Block::bordered()
        .title(Span::styled(label.to_string(), theme::dim()))
        .border_style(theme::dim());
    let inner = block.inner(rect);

    frame.render_widget(block, rect);

    let style = if placeholder.is_failure() {
        theme::error()
    } else {
        theme::dim()
    };

    frame.render_widget(
        Paragraph::new(Span::styled(placeholder.message(spinner), style)),
        inner,
    );
}

type Glyph = (char, Style);

fn glyph_width(glyph: &Glyph) -> usize {
    glyph.0.width().unwrap_or(0)
}

fn hang(text: &[Glyph]) -> Vec<Glyph> {
    let mut hang: Vec<Glyph> = Vec::new();
    let mut rest = text;

    loop {
        match rest {
            [(' ', style), tail @ ..] => {
                hang.push((' ', *style));
                rest = tail;
            }
            [bar @ ('▌' | '▏', _), (' ', style), tail @ ..] => {
                hang.extend([*bar, (' ', *style)]);
                rest = tail;
            }
            _ => break,
        }
    }

    let word: Vec<char> = rest
        .iter()
        .map(|(c, _)| *c)
        .take_while(|c| *c != ' ')
        .collect();
    let is_marker = match word.as_slice() {
        ['•' | '☐' | '☑' | '✓'] => true,
        [digits @ .., '.'] => !digits.is_empty() && digits.iter().all(char::is_ascii_digit),
        _ => false,
    };

    if is_marker {
        hang.extend(vec![(' ', Style::default()); word.len() + 1]);
    }

    hang
}

fn wrap(line: &Line<'static>, width: usize, lead: &[Span<'static>]) -> Vec<Line<'static>> {
    let room = width
        .saturating_sub(lead.iter().map(Span::width).sum())
        .max(NARROWEST_TEXT);
    let text: Vec<Glyph> = line
        .spans
        .iter()
        .flat_map(|span| {
            let style = line.style.patch(span.style);

            span.content.chars().map(move |c| (c, style))
        })
        .collect();

    let mut hang = hang(&text);

    if hang.iter().map(glyph_width).sum::<usize>() * 2 > room {
        hang.clear();
    }

    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    let mut row: Vec<Glyph> = Vec::new();
    let mut used = 0;
    let mut last_space: Option<usize> = None;

    for glyph in text {
        if used + glyph_width(&glyph) > room {
            let carried = match last_space {
                _ if glyph.0 == ' ' => Vec::new(),
                Some(at) => row.split_off(at + 1),
                None => Vec::new(),
            };

            rows.push(std::mem::replace(&mut row, hang.clone()));
            row.extend(carried);
            used = row.iter().map(glyph_width).sum();
            last_space = None;

            if glyph.0 == ' ' {
                continue;
            }
        }

        if glyph.0 == ' ' && row.len() > hang.len() {
            last_space = Some(row.len());
        }

        used += glyph_width(&glyph);
        row.push(glyph);
    }

    rows.push(row);

    rows.into_iter()
        .map(|row| {
            let mut spans = lead.to_vec();
            spans.extend(join(row));

            Line::from(spans)
        })
        .collect()
}

fn join(glyphs: Vec<Glyph>) -> Vec<Span<'static>> {
    let mut runs: Vec<(String, Style)> = Vec::new();

    for (c, style) in glyphs {
        match runs.last_mut() {
            Some((text, run)) if *run == style => text.push(c),
            _ => runs.push((c.to_string(), style)),
        }
    }

    runs.into_iter()
        .map(|(text, style)| Span::styled(text, style))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(text: &'static str, width: usize) -> Vec<String> {
        wrap(&Line::from(text), width, &[])
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn words_wrap_whole_and_never_pass_the_width() {
        assert_eq!(
            wrapped("one two three four", 9),
            vec!["one two ", "three ", "four"]
        );
        assert_eq!(wrapped("four one two", 8), vec!["four one", "two"]);
        assert_eq!(wrapped("abcdefghijkl", 8), vec!["abcdefgh", "ijkl"]);
        assert_eq!(wrapped("", 9), vec![""]);
    }

    #[test]
    fn list_items_and_quotes_keep_their_indent() {
        assert_eq!(wrapped("• alpha bravo", 9), vec!["• alpha ", "  bravo"]);
        assert_eq!(wrapped("▌ alpha bravo", 9), vec!["▌ alpha ", "▌ bravo"]);
        assert_eq!(
            wrapped("  12. alpha bravo", 16),
            vec!["  12. alpha ", "      bravo"]
        );
    }

    #[test]
    fn wide_characters_count_twice() {
        assert_eq!(wrapped("日本語日本語", 8), vec!["日本語日", "本語"]);
    }

    #[test]
    fn a_lead_is_repeated_on_every_row_and_takes_room() {
        let rows = wrap(&Line::from("alpha bravo"), 10, &[Span::raw("┃ ")]);
        let texts: Vec<String> = rows.iter().map(ToString::to_string).collect();

        assert_eq!(texts, vec!["┃ alpha ", "┃ bravo"]);
    }
}
