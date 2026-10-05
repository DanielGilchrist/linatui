use crossterm::event::KeyEvent;

use super::{Problem, ProblemsView, Remedy, Report};
use crate::tui::accounts::{self, Workspaces};
use crate::tui::action::ProblemsInput;
use crate::tui::app::App;
use crate::tui::focus::{navigate_list, Direction};
use crate::tui::message::{Effect, PlatformCommand};
use crate::tui::overlay::Overlay;
use crate::tui::status::Status;
use crate::tui::update::{Outcome, StatusEdit};

pub fn open(app: &mut App) {
    app.ui.problems.mark_read();
    app.set_overlay(Overlay::Problems(ProblemsView::new()));
}

pub fn record(app: &mut App, problem: Problem) {
    app.ui.status = Some(Status::Error(problem.report().summary.clone()));
    app.ui.problems.record(problem);

    if let Some(view) = app.problems_view_mut() {
        view.follow_new_entry();
    }
}

pub fn report(app: &mut App, report: Report, remedy: Remedy) {
    let problem = Problem::new(report, app.session.active_label(), remedy, app.now);
    record(app, problem);
}

pub(crate) fn apply(app: &mut App, mut view: ProblemsView, key: KeyEvent) -> Outcome {
    let Some(input) = ProblemsInput::from_key(key) else {
        return Outcome::set(Overlay::Problems(view));
    };

    let len = app.ui.problems.len();

    let selected = view
        .state
        .selected()
        .and_then(|index| app.ui.problems.get(index));

    match input {
        ProblemsInput::Next => {
            navigate_list(&mut view.state, len, Direction::Next);
            Outcome::set(Overlay::Problems(view))
        }
        ProblemsInput::Prev => {
            navigate_list(&mut view.state, len, Direction::Prev);
            Outcome::set(Overlay::Problems(view))
        }
        ProblemsInput::Close => Outcome::close(),
        ProblemsInput::Act => match selected.map(|problem| problem.remedy()) {
            Some(Remedy::Workspaces) => {
                if let Some(index) = view.state.selected() {
                    app.ui.problems.remove(index);
                }

                let overlay = Overlay::Workspaces(Workspaces::new(&app.session));

                Outcome::with(overlay, accounts::request_checks(app))
            }
            Some(Remedy::None) | None => Outcome::set(Overlay::Problems(view)),
        },
        ProblemsInput::Dismiss => {
            if let Some(index) = view.state.selected() {
                app.ui.problems.remove(index);
            }

            view.clamp(app.ui.problems.len());

            Outcome::set(Overlay::Problems(view))
        }
        ProblemsInput::Copy => match selected.map(problem_text) {
            Some(text) => Outcome::Set {
                overlay: Overlay::Problems(view),
                commands: Effect::Platform(PlatformCommand::CopyToClipboard(text)).into(),
                status: StatusEdit::Set(Status::CopiedDetails),
            },
            None => Outcome::set(Overlay::Problems(view)),
        },
        ProblemsInput::Clear => {
            app.ui.problems.clear();
            Outcome::set_reporting(
                Overlay::Problems(ProblemsView::new()),
                Status::ProblemsCleared,
            )
        }
    }
}

fn problem_text(problem: &Problem) -> String {
    match &problem.report().detail {
        Some(detail) => format!("{}\n\n{detail}", problem.headline()),
        None => problem.headline(),
    }
}
