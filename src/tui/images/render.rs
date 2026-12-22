use ratatui::{
    layout::{Rect, Size},
    text::Span,
    widgets::{Block, Paragraph},
    Frame,
};
use ratatui_image::sliced::{SignedPosition, SlicedImage};

use super::{ImageView, IMAGE, IMAGE_HINTS};
use crate::tui::cache::Remote;
use crate::tui::render::image::{self, DrawnImage, Shown};
use crate::tui::render::theme::{self, Emphasis};
use crate::tui::render::{clear, OverlayData, OverlayView};
use crate::tui::spinner::Spinner;
use crate::tui::workspace::ImageStore;

fn render(
    view: &ImageView,
    images: &ImageStore,
    spinner: Spinner,
    frame: &mut Frame,
    area: Rect,
) -> Option<DrawnImage> {
    let (position, total) = view.position();
    let title = if total > 1 {
        format!(" {} · {position} of {total} ", view.url())
    } else {
        format!(" {} ", view.url())
    };

    let block = Block::bordered()
        .title(Span::styled(title, theme::dim()))
        .border_style(Emphasis::Focused.border());
    let inner = block.inner(area);

    frame.render_widget(block, area);

    let size = Size::new(inner.width, inner.height);
    let cell = images.get(view.url());
    let state = image::shown(cell, size);

    match &state {
        Shown::Drawn(encoded) => {
            frame.render_widget(
                SlicedImage::new(encoded.sliced(), SignedPosition::from((0, 0))),
                inner,
            );
        }
        Shown::Placeholder(placeholder) => {
            frame.render_widget(
                Paragraph::new(Span::styled(placeholder.message(spinner), theme::dim())),
                inner,
            );
        }
    }

    cell.and_then(Remote::value).map(|_| DrawnImage {
        url: view.url().clone(),
        size,
    })
}

impl OverlayView for ImageView {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;

        IMAGE.hint_bar(IMAGE_HINTS)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let full = frame.area();
        let area = clear(
            frame,
            Rect {
                height: full.height.saturating_sub(1),
                ..full
            },
        );

        render(self, data.workspace.images(), data.spinner, frame, area)
    }
}
