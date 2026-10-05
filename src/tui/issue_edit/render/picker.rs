use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::ListItem,
    Frame,
};

use super::super::{Picker, PickerItem};
use crate::tui::render::image::DrawnImage;
use crate::tui::render::theme::{self, Emphasis};
use crate::tui::render::widgets::StyledList;
use crate::tui::render::{clear, OverlayData, OverlayView};
use crate::tui::spinner::Spinner;
use crate::tui::{action, layout};

fn area(frame_area: Rect) -> Rect {
    layout::centred_rect(frame_area, 44, 55)
}

fn render(picker: &mut Picker, in_flight: bool, spinner: Spinner, frame: &mut Frame, area: Rect) {
    let rows: Vec<ListItem> = picker.items.iter().map(picker_row).collect();

    let placeholder = if in_flight {
        format!("{spinner}  Searching…")
    } else if picker.search_query().is_some() {
        "No matches  ·  / search again".to_string()
    } else if picker.searchable() {
        "/ to search".to_string()
    } else {
        "Nothing to choose".to_string()
    };

    let title = match picker.search_query() {
        Some(query) => format!("{}  {}  ·  {query}", picker.verb(), picker.target_label),
        None => format!("{}  {}", picker.verb(), picker.target_label),
    };

    let selected = picker.state.selected();
    let total = picker.items.len();

    let list = StyledList::new(&title)
        .items(rows)
        .emphasis(Emphasis::Focused)
        .state(&mut picker.state)
        .position(selected, total)
        .placeholder(Line::from(placeholder));

    frame.render_widget(list, area);
}

fn picker_row(item: &PickerItem) -> ListItem<'static> {
    let mut spans = vec![Span::styled(item.label.clone(), theme::TEXT)];

    if let Some(hint) = item.hint() {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(hint.to_string(), theme::dim()));
    }

    ListItem::new(Line::from(spans))
}

impl OverlayView for Picker {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;
        let hints = if self.searchable() {
            action::SEARCHABLE_PICKER_HINTS
        } else {
            action::PICKER_HINTS
        };

        action::PICKER.hint_bar(hints)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let area = clear(frame, area(frame.area()));
        render(self, data.in_flight, data.spinner, frame, area);

        None
    }
}
