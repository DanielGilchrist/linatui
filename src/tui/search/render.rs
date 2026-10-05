use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::ListItem,
    Frame,
};

use super::Search;
use crate::api::IssueSummary;
use crate::tui::app::App;
use crate::tui::cache::CacheStatus;
use crate::tui::feed::{Feed, FeedKey};
use crate::tui::overlay::Overlay;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::surfaces::footer::FindBar;
use crate::tui::render::theme::{self, Emphasis};
use crate::tui::render::widgets::{loading_more_row, placeholder, PlaceholderText, StyledList};
use crate::tui::render::{clear, OverlayData, OverlayView};
use crate::tui::spinner::Spinner;
use crate::tui::{action, layout};

pub struct SearchFeed<'a> {
    pub results: &'a [IssueSummary],
    pub status: Option<CacheStatus>,
    pub appending: bool,
}

fn area(frame_area: Rect) -> Rect {
    layout::centred_rect(frame_area, 60, 60)
}

fn render(search: &mut Search, feed: SearchFeed, spinner: Spinner, frame: &mut Frame, area: Rect) {
    let SearchFeed {
        results,
        status,
        appending,
    } = feed;

    let mut rows: Vec<ListItem> = results.iter().map(result_row).collect();

    if appending && !results.is_empty() {
        rows.push(loading_more_row(spinner));
    }

    let placeholder = placeholder(
        status,
        PlaceholderText {
            empty: "No matches",
            loading: "Searching…",
            failed: "Search failed  ·  esc to close",
        },
        spinner,
    );

    let title = format!("Search  {}", search.query);
    let selected = search.state.selected();
    let total = results.len();

    let list = StyledList::new(&title)
        .items(rows)
        .emphasis(Emphasis::Focused)
        .state(&mut search.state)
        .position(selected, total)
        .placeholder(placeholder);

    frame.render_widget(list, area);
}

fn result_row(issue: &IssueSummary) -> ListItem<'static> {
    ListItem::new(Line::from(vec![
        Span::styled(issue.identifier.clone(), theme::dim()),
        Span::raw("  "),
        Span::styled(
            issue.title.clone().unwrap_or_else(|| "Untitled".into()),
            theme::TEXT,
        ),
    ]))
}

impl OverlayView for Search {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;

        action::PICKER.hint_bar(action::PICKER_HINTS)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let feed = data.feeds.get(&FeedKey::Search(self.query.clone()));
        let feed_data = SearchFeed {
            results: feed.map_or(&[], |feed| feed.items()),
            status: feed.map(Feed::status),
            appending: feed.is_some_and(|feed| feed.appending()),
        };
        let area = clear(frame, area(frame.area()));
        render(self, feed_data, data.spinner, frame, area);

        None
    }
}

pub(crate) fn find_bar(app: &App) -> Option<FindBar> {
    match app.overlay() {
        Overlay::Find(find) => Some(FindBar::Typing {
            query: find.query.clone(),
            total: app.focused_matches(&find.query).len(),
        }),
        Overlay::None => {
            let query = app.ui.find_query.as_deref()?;
            let matches = app.focused_matches(query);

            if matches.is_empty() {
                return Some(FindBar::NoMatches {
                    query: query.to_string(),
                });
            }

            let position = app
                .focused_selection()
                .and_then(|selected| matches.iter().position(|&index| index == selected))
                .map(|index| index + 1)
                .unwrap_or(0);

            Some(FindBar::Matches {
                query: query.to_string(),
                position,
                total: matches.len(),
            })
        }
        _ => None,
    }
}
