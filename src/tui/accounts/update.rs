use crossterm::event::KeyEvent;

use super::{
    AccountOrigin, AddedBy, CheckOutcome, RemoveInput, WorkspaceRow, Workspaces, WorkspacesInput,
    WorkspacesMode,
};
use crate::api::Credential;
use crate::store::Account;
use crate::tui::app::App;
use crate::tui::focus::{navigate_list, Direction};
use crate::tui::message::{Commands, Effect, Effects, RequestError, RuntimeCommand};
use crate::tui::overlay::{Input, InputPurpose, Overlay};
use crate::tui::problems::{self, Problem, Remedy, Report};
use crate::tui::status::Status;
use crate::tui::update::{Outcome, StatusEdit};

#[must_use]
pub fn open_picker(app: &mut App) -> Effects {
    app.set_overlay(Overlay::Workspaces(Workspaces::new(&app.session)));

    request_checks(app)
}

pub fn request_checks(app: &mut App) -> Effects {
    app.session
        .request_checks(app.now)
        .into_iter()
        .map(|account| Effect::CheckAccount(Box::new(account)))
        .collect()
}

#[must_use]
pub fn relist(app: &mut App, saved: Vec<Account>) -> Effects {
    app.session.set_accounts(saved);

    match app.take_overlay() {
        Overlay::Workspaces(workspaces) => {
            app.set_overlay(Overlay::Workspaces(workspaces.relisted(&app.session)));

            request_checks(app)
        }
        overlay => {
            app.set_overlay(overlay);

            Effects::default()
        }
    }
}

pub fn commit_added(app: &mut App, account: Box<Account>, by: AddedBy) -> Commands {
    app.session.add_account((*account).clone(), by);

    Commands::runtime(RuntimeCommand::OpenAddedWorkspace(account))
}

pub fn commit_checked(
    app: &mut App,
    workspace_key: &str,
    credential: &Credential,
    outcome: CheckOutcome,
) {
    app.session
        .settle_check(workspace_key, credential, outcome, app.now);
}

pub fn commit_add_failure(app: &mut App, by: AddedBy, error: RequestError) -> Commands {
    let report = match error {
        RequestError::Unauthorised(report) | RequestError::Other(report) => report,
    };
    let action = match by {
        AddedBy::User | AddedBy::FirstRun => "Couldn't add workspace",
        AddedBy::CommandLine => "Couldn't connect with --api-key",
    };
    let report = Report {
        summary: format!("{action}: {}", report.summary),
        detail: report.detail,
    };

    problems::record(app, Problem::new(report, None, Remedy::Workspaces, app.now));

    if app.session.active_workspace().is_none() && matches!(app.overlay(), Overlay::None) {
        return open_picker(app).into();
    }

    Commands::default()
}

pub(crate) fn apply_picker(app: &mut App, workspaces: Workspaces, key: KeyEvent) -> Outcome {
    match workspaces.removing().map(str::to_string) {
        Some(removing) => confirm_removal(app, workspaces, removing, key),
        None => browse_workspaces(app, workspaces, key),
    }
}

fn browse_workspaces(app: &mut App, mut workspaces: Workspaces, key: KeyEvent) -> Outcome {
    let Some(input) = WorkspacesInput::from_key(key) else {
        return Outcome::set(Overlay::Workspaces(workspaces));
    };

    let len = workspaces.rows.len();

    match input {
        WorkspacesInput::Next => {
            navigate_list(&mut workspaces.state, len, Direction::Next);
            Outcome::set(Overlay::Workspaces(workspaces))
        }
        WorkspacesInput::Prev => {
            navigate_list(&mut workspaces.state, len, Direction::Prev);
            Outcome::set(Overlay::Workspaces(workspaces))
        }
        WorkspacesInput::Cancel => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        WorkspacesInput::Remove => match workspaces.selected() {
            Some(WorkspaceRow::Account {
                key,
                origin: AccountOrigin::Saved,
                ..
            }) => {
                workspaces.mode = WorkspacesMode::ConfirmRemove { key: key.clone() };
                Outcome::set(Overlay::Workspaces(workspaces))
            }
            Some(WorkspaceRow::Account {
                origin: AccountOrigin::CommandLine,
                ..
            }) => Outcome::set_reporting(Overlay::Workspaces(workspaces), Status::NotSaved),
            Some(WorkspaceRow::Account {
                origin: AccountOrigin::RemovedElsewhere,
                ..
            }) => Outcome::set_reporting(Overlay::Workspaces(workspaces), Status::AlreadyRemoved),
            Some(WorkspaceRow::AddBrowser | WorkspaceRow::AddKey | WorkspaceRow::AddEnvVar)
            | None => Outcome::set(Overlay::Workspaces(workspaces)),
        },
        WorkspacesInput::Accept => match workspaces.selected() {
            Some(WorkspaceRow::Account { key, .. }) => {
                let key = key.clone();
                let account = app.session.account(&key).cloned();

                match account {
                    Some(account) => Outcome::dismiss(Commands::runtime(
                        RuntimeCommand::SwitchWorkspace(Box::new(account)),
                    )),
                    None => Outcome::close(),
                }
            }
            Some(WorkspaceRow::AddBrowser) => Outcome::dismiss_reporting(
                Commands::runtime(RuntimeCommand::BeginLogin),
                Status::AwaitingBrowser,
            ),
            Some(WorkspaceRow::AddKey) => Outcome::set(Overlay::Input(Input::new(
                InputPurpose::AddWorkspaceKey,
                "Paste a Linear API key",
            ))),
            Some(WorkspaceRow::AddEnvVar) => Outcome::set(Overlay::Input(Input::new(
                InputPurpose::AddWorkspaceEnvVar,
                "Environment variable name",
            ))),
            None => Outcome::close(),
        },
    }
}

fn confirm_removal(
    app: &mut App,
    mut workspaces: Workspaces,
    removing: String,
    key: KeyEvent,
) -> Outcome {
    match RemoveInput::from_key(key) {
        None => Outcome::set(Overlay::Workspaces(workspaces)),
        Some(RemoveInput::Keep) => {
            workspaces.mode = WorkspacesMode::Browsing;
            Outcome::set(Overlay::Workspaces(workspaces))
        }
        Some(RemoveInput::Confirm) => {
            let index = workspaces.state.selected().unwrap_or(0);

            let Some(removal) = app.session.remove_account(&removing) else {
                return Outcome::set(Overlay::Workspaces(Workspaces::new(&app.session)));
            };

            let rebuilt = Workspaces::new(&app.session).reselect(index);

            Outcome::Set {
                overlay: Box::new(Overlay::Workspaces(rebuilt)),
                commands: Commands::runtime(RuntimeCommand::ForgetAccount {
                    account: Box::new(removal.account),
                    was_active: removal.was_active,
                }),
                status: StatusEdit::Set(Status::WorkspaceRemoved),
            }
        }
    }
}
