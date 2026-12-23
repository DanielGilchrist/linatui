use ratatui::{layout::Rect, text::Span, Frame};

use super::super::clear;
use super::super::theme::{self, Emphasis};
use super::frame_block;
use crate::tui::app::{App, Zoom};

const SIDE: u16 = 2;
const TOP: u16 = 1;
const SHORTEST: u16 = 12;

pub fn float(app: &App, frame: &mut Frame, body: Rect, main: Rect) -> Option<Rect> {
    let crumbs = app.crumbs()?;

    if app.ui.zoom == Zoom::Full || body.height < SHORTEST {
        return None;
    }

    let first = crumbs.first().issue.identifier.clone();
    let behind = frame_block(Emphasis::Blurred).title(Span::raw(first));
    frame.render_widget(behind, main);

    let window = Rect {
        x: body.x + SIDE,
        y: body.y + TOP,
        width: body.width.saturating_sub(2 * SIDE),
        height: body.height.saturating_sub(2 * TOP),
    };

    clear(
        frame,
        Rect {
            x: body.x,
            width: body.width,
            ..window
        },
    );
    frame.buffer_mut().set_style(body, theme::receded());

    for y in window.top()..window.bottom() {
        for x in [body.left(), body.right().saturating_sub(1)] {
            frame.buffer_mut().set_string(x, y, "│", theme::receded());
        }
    }

    Some(clear(frame, window))
}
