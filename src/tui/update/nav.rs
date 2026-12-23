use ratatui::widgets::ListState;

use crate::tui::app::{App, Settling, WayBack, Zoom};
use crate::tui::feed::load_more_here;
use crate::tui::focus::{Direction, Edge, Face, Focus, Reveal};
use crate::tui::message::{ApiCommand, Effect, Effects, StoreCommand};
use crate::tui::panels::update::close_peek;
use crate::tui::related::Relative;

pub(crate) const PEEK_SCROLL: usize = 3;

pub(crate) fn clamp_selection(state: &mut ListState, len: usize) {
    let selected = state.selected().unwrap_or(0);

    state.select(Some(selected.min(len.saturating_sub(1))));
}

pub(crate) fn enter(app: &mut App, face: Face) -> Effects {
    let was_reading = app.focus() != Focus::List;

    if !app.enter_main(face) {
        return Effects::default();
    }

    app.ui.find_query = None;

    if was_reading {
        return Effects::default();
    }

    arrive(app)
}

pub(crate) fn enter_main(app: &mut App) -> Effects {
    match app.highlighted() {
        Some(Relative::Pull(_) | Relative::Description(_)) => {
            app.toggle_highlighted();

            return access_pulls(app);
        }
        Some(Relative::Ticket(_)) => {
            app.open_highlighted();
        }
        None => return enter(app, Face::Ticket),
    }

    app.ui.find_query = None;

    arrive(app)
}

fn access_pulls(app: &mut App) -> Effects {
    app.unfolded_pulls()
        .into_iter()
        .filter(|address| app.workspace.begin_pull(address, app.now))
        .map(Effect::LoadPullRequest)
        .collect()
}

fn arrive(app: &mut App) -> Effects {
    let mut effects = access_detail(app);

    if let Some(issue) = app.selected_issue().cloned() {
        app.record_recent(issue);
        effects.push(Effect::Store(StoreCommand::SaveRecent(
            app.workspace.recently_viewed.clone(),
        )));
    }

    effects
}

pub(crate) fn swap_face(app: &mut App) -> Effects {
    enter(app, app.swapped())
}

pub(crate) fn back(app: &mut App) -> Effects {
    match app.way_back() {
        Some(WayBack::StopFinding) => app.ui.find_query = None,
        Some(WayBack::PreviousTicket) => {
            app.return_to_previous();

            return access_detail(app);
        }
        Some(WayBack::LeaveMain) => {
            app.leave_main();
        }
        Some(WayBack::Unzoom) => app.ui.zoom = Zoom::Normal,
        Some(WayBack::ClosePeek) => return close_peek(app),
        None => {}
    }

    Effects::default()
}

pub(crate) fn move_selection(app: &mut App, direction: Direction) -> Effects {
    app.step_selection(direction);

    more_when_listing(app)
}

pub(crate) fn scroll_half(app: &mut App, direction: Direction) -> Effects {
    app.scroll_half_page(direction);

    more_when_listing(app)
}

pub(crate) fn jump_edge(app: &mut App, edge: Edge) -> Effects {
    app.jump_to_edge(edge);

    more_when_listing(app)
}

fn more_when_listing(app: &mut App) -> Effects {
    match app.focus() {
        Focus::List => load_more_here(app),
        Focus::Main(_) | Focus::Related => Effects::default(),
    }
}

pub(crate) fn access_detail(app: &mut App) -> Effects {
    app.follow_selection();
    app.ui.settling = Settling::Settled;

    app.workspace
        .begin_detail_access(app.now)
        .map(|target| {
            Effect::Api(ApiCommand::LoadDetail {
                target,
                reveal: Reveal::Keep,
            })
        })
        .into()
}
