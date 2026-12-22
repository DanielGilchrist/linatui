use crate::tui::app::App;
use crate::tui::overlay::Overlay;
use crate::tui::render::surfaces::footer::FindBar;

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
