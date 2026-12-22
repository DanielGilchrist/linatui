use crate::tui::action::{Action, Guide};
use crate::tui::app::App;
use crate::tui::overlay::Overlay;
use crate::tui::render::surfaces::footer::{FindBar, FindTail};

pub(crate) fn find_bar(app: &App, guide: &Guide) -> Option<FindBar> {
    match app.overlay() {
        Overlay::Find(find) => Some(FindBar::Typing {
            query: find.query.clone(),
            total: app.focused_matches(&find.query).len(),
        }),
        Overlay::None => {
            let query = app.ui.find_query.as_deref()?;
            let matches = app.focused_matches(query);
            let keys = [
                guide.entry(Action::FindNext, "next"),
                guide.entry(Action::FindPrev, "prev"),
                guide.entry(Action::Back, "exit"),
            ]
            .into_iter()
            .flatten()
            .collect();
            let tail = match &app.ui.status {
                Some(status) => FindTail::Status {
                    text: status.to_string(),
                    is_error: status.is_error(),
                },
                None => FindTail::Keys(keys),
            };

            if matches.is_empty() {
                return Some(FindBar::NoMatches {
                    query: query.to_string(),
                    tail,
                });
            }

            let position = app
                .focused_selection()
                .and_then(|selected| matches.iter().position(|&index| index == selected))
                .map(|index| index + 1)
                .unwrap_or(0);

            Some(FindBar::Matches {
                query: query.to_string(),
                tail,
                position,
                total: matches.len(),
            })
        }
        _ => None,
    }
}
