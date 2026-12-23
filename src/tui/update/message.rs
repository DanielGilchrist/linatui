use crate::api::{
    Credential, IssueDetail, IssueSummary, Label, NotificationItem, NotificationTarget, Page,
    Session, StateOption, TeamId, User,
};
use crate::github::{PullAddress, PullDetails, PullFailure};
use crate::store::Account;
use crate::tui::accounts::{self, AddedBy, AuthState, CheckOutcome};
use crate::tui::app::{App, Spot, Viewpoint};
use crate::tui::cache::Stale;
use crate::tui::comments;
use crate::tui::feed::{access_visible, FeedRequest};
use crate::tui::focus::{Face, Focus, Reveal};
use crate::tui::issue_edit::{stop_assign_picker, LabelResults};
use crate::tui::message::{
    ApiCommand, Commands, Effect, Effects, FailureTarget, Message, RequestError, RuntimeCommand,
};
use crate::tui::problems::{self, Remedy, Report};
use crate::tui::related::Relative;
use crate::tui::status::Status;
use crate::tui::{feed, images, issue_edit};

use crate::tui::message::FeedPayload;

pub(super) const MARKS_LOST: &str = "Your browser sign-in expired, so read marks weren't saved";

enum Transition {
    SessionLoaded(Session),
    FeedApplied {
        request: FeedRequest,
        feed: FeedPayload,
    },
    InboxApplied {
        request: FeedRequest,
        page: Page<NotificationItem>,
    },
    NotificationsMarked(NotificationTarget),
    CustomViewsLoaded(Vec<crate::api::SavedView>),
    TeamsLoaded(Vec<crate::api::Team>),
    ImageLoaded {
        url: crate::api::ImageUrl,
        image: Box<image::DynamicImage>,
    },
    ImageFailed {
        url: crate::api::ImageUrl,
        reason: crate::tui::message::ImageFailure,
    },
    ImageEncoded {
        url: crate::api::ImageUrl,
        size: ratatui::layout::Size,
        encoded: Result<
            Box<crate::tui::render::image::Encoded>,
            crate::tui::render::image::EncodeFailure,
        >,
    },
    DetailLoaded {
        detail: Box<IssueDetail>,
        reveal: Reveal,
    },
    PullRequestLoaded {
        address: PullAddress,
        outcome: Result<Box<PullDetails>, PullFailure>,
    },
    RecentLoaded(Vec<IssueSummary>),
    RecentCleared,
    StatesLoaded {
        team_id: TeamId,
        states: Vec<StateOption>,
    },
    MembersLoaded {
        team_id: TeamId,
        members: Vec<User>,
    },
    UsersFound {
        query: String,
        users: Vec<User>,
    },
    LabelsFound {
        query: String,
        labels: Vec<Label>,
    },
    IssueUpdated {
        id: crate::api::IssueId,
    },
    ReloadDetail {
        id: crate::api::IssueId,
        reveal: Reveal,
        status: Option<Status>,
    },
    AccountAdded {
        account: Box<Account>,
        by: AddedBy,
    },
    LoginSucceeded(Credential),
    TokenRefreshed {
        workspace_key: String,
        refreshed: Credential,
        credential: Credential,
    },
    RefreshFailed {
        workspace_key: String,
        failed: Credential,
    },
    SignInExpired {
        workspace_key: String,
    },
    AccountChecked {
        workspace_key: String,
        credential: Credential,
        outcome: CheckOutcome,
    },
    Failed {
        target: FailureTarget,
        error: RequestError,
    },
}

pub fn apply(app: &mut App, msg: Message) -> Commands {
    let transition = reduce(msg);
    commit(app, transition)
}

fn reduce(msg: Message) -> Transition {
    match msg {
        Message::SessionLoaded(session) => Transition::SessionLoaded(session),
        Message::FeedLoaded { request, feed } => Transition::FeedApplied { request, feed },
        Message::InboxLoaded { request, page } => Transition::InboxApplied { request, page },
        Message::NotificationsMarked(target) => Transition::NotificationsMarked(target),
        Message::CustomViewsLoaded(views) => Transition::CustomViewsLoaded(views),
        Message::TeamsLoaded { teams } => Transition::TeamsLoaded(teams),
        Message::ImageLoaded { url, image } => Transition::ImageLoaded { url, image },
        Message::ImageFailed { url, reason } => Transition::ImageFailed { url, reason },
        Message::ImageEncoded { url, size, encoded } => {
            Transition::ImageEncoded { url, size, encoded }
        }
        Message::DetailLoaded { detail, reveal } => Transition::DetailLoaded { detail, reveal },
        Message::PullRequestLoaded { address, outcome } => {
            Transition::PullRequestLoaded { address, outcome }
        }
        Message::RecentLoaded(issues) => Transition::RecentLoaded(issues),
        Message::RecentCleared => Transition::RecentCleared,
        Message::StatesLoaded { team_id, states } => Transition::StatesLoaded { team_id, states },
        Message::MembersLoaded { team_id, members } => {
            Transition::MembersLoaded { team_id, members }
        }
        Message::UsersFound { query, users } => Transition::UsersFound { query, users },
        Message::LabelsFound { query, labels } => Transition::LabelsFound { query, labels },
        Message::IssueUpdated { id } => Transition::IssueUpdated { id },
        Message::CommentPosted { id } => Transition::ReloadDetail {
            id,
            reveal: Reveal::NewestComment,
            status: Some(Status::CommentPosted),
        },
        Message::CommentEdited { id } => Transition::ReloadDetail {
            id,
            reveal: Reveal::Keep,
            status: Some(Status::CommentEdited),
        },
        Message::CommentDeleted { id } => Transition::ReloadDetail {
            id,
            reveal: Reveal::Keep,
            status: Some(Status::CommentDeleted),
        },
        Message::ReactionToggled { id } => Transition::ReloadDetail {
            id,
            reveal: Reveal::Keep,
            status: None,
        },
        Message::AccountAdded { account, by } => Transition::AccountAdded { account, by },
        Message::LoginSucceeded { credential } => Transition::LoginSucceeded(credential),
        Message::TokenRefreshed {
            workspace_key,
            refreshed,
            credential,
        } => Transition::TokenRefreshed {
            workspace_key,
            refreshed,
            credential,
        },
        Message::RefreshFailed {
            workspace_key,
            failed,
        } => Transition::RefreshFailed {
            workspace_key,
            failed,
        },
        Message::SignInExpired { workspace_key } => Transition::SignInExpired { workspace_key },
        Message::AccountChecked {
            workspace_key,
            credential,
            outcome,
        } => Transition::AccountChecked {
            workspace_key,
            credential,
            outcome,
        },
        Message::Failed { target, error } => Transition::Failed { target, error },
    }
}

fn commit(app: &mut App, transition: Transition) -> Commands {
    match transition {
        Transition::SessionLoaded(session) => {
            app.workspace.session.set(session, app.now);
            app.session.authenticated();
            Commands::default()
        }
        Transition::FeedApplied { request, feed } => feed::commit_feed(app, &request, feed),
        Transition::InboxApplied { request, page } => feed::commit_inbox(app, &request, page),
        Transition::NotificationsMarked(target) => {
            let next = app.workspace.confirm_mark(&target);

            Effects::from(
                next.map(|read| Effect::Api(ApiCommand::MarkNotifications { target, read })),
            )
            .into()
        }
        Transition::CustomViewsLoaded(views) => feed::commit_custom_views(app, views),
        Transition::ImageLoaded { url, image } => {
            images::commit_loaded(app, &url, *image);
            Commands::default()
        }
        Transition::ImageFailed { url, reason } => {
            images::commit_failed(app, &url, &reason);
            Commands::default()
        }
        Transition::ImageEncoded { url, size, encoded } => {
            images::commit_encoded(app, &url, size, encoded.map(|encoded| *encoded));
            Commands::default()
        }
        Transition::TeamsLoaded(teams) => {
            feed::commit_teams(app, teams);
            Commands::default()
        }
        Transition::DetailLoaded { detail, reveal } => {
            commit_detail(app, *detail, reveal);
            Commands::default()
        }
        Transition::PullRequestLoaded { address, outcome } => {
            app.workspace
                .settle_pull(&address, outcome.map(|details| *details), app.now);
            Commands::default()
        }
        Transition::RecentLoaded(issues) => {
            app.merge_recent(issues);
            Commands::default()
        }
        Transition::RecentCleared => {
            app.workspace.recently_viewed.clear();
            app.ui.status = Some(Status::RecentCleared);
            Commands::default()
        }
        Transition::StatesLoaded { team_id, states } => {
            issue_edit::commit_states_loaded(app, team_id, states);
            Commands::default()
        }
        Transition::MembersLoaded { team_id, members } => {
            issue_edit::commit_members_loaded(app, team_id, members);
            Commands::default()
        }
        Transition::UsersFound { query, users } => {
            issue_edit::commit_users_found(app, &query, users);
            Commands::default()
        }
        Transition::LabelsFound { query, labels } => {
            issue_edit::commit_labels_found(app, &query, labels);
            Commands::default()
        }
        Transition::IssueUpdated { id } => {
            app.ui.status = Some(Status::IssueUpdated);
            app.workspace.feeds.invalidate_all();
            app.workspace.inbox.mark_stale();
            let mut effects = access_visible(app);
            effects.extend(reload_detail(app, id, Reveal::Keep));

            effects.into()
        }
        Transition::ReloadDetail { id, reveal, status } => {
            if let Some(status) = status {
                app.ui.status = Some(status);
            }

            reload_detail(app, id, reveal).into()
        }
        Transition::AccountAdded { account, by } => accounts::commit_added(app, account, by),
        Transition::LoginSucceeded(credential) => {
            app.ui.status = Some(Status::ConnectingWorkspace);
            Commands::runtime(RuntimeCommand::AddAccount {
                credential,
                by: AddedBy::User,
            })
        }
        Transition::TokenRefreshed {
            workspace_key,
            refreshed,
            credential,
        } => {
            if !app
                .session
                .take_refreshed(&workspace_key, &refreshed, credential)
            {
                return Commands::default();
            }

            if !is_active_workspace(app, &workspace_key) {
                return Commands::runtime(RuntimeCommand::SaveAccounts);
            }

            app.session.authenticated();

            Commands::runtime(RuntimeCommand::Reconnect)
        }
        Transition::RefreshFailed {
            workspace_key,
            failed,
        } => Commands::runtime(RuntimeCommand::RecheckLogin {
            workspace_key,
            failed,
        }),
        Transition::SignInExpired { workspace_key } => {
            if is_active_workspace(app, &workspace_key) {
                app.session.expired();

                let summary = if app.workspace.drop_held_marks() {
                    MARKS_LOST
                } else {
                    "Your browser sign-in expired and could not be refreshed"
                };

                report_sign_in_lost(app, summary);
            }

            Commands::default()
        }
        Transition::AccountChecked {
            workspace_key,
            credential,
            outcome,
        } => {
            accounts::commit_checked(app, &workspace_key, &credential, outcome);

            Commands::default()
        }
        Transition::Failed { target, error } => commit_failure(app, target, error),
    }
}

fn is_active_workspace(app: &App, workspace_key: &str) -> bool {
    app.session.active_workspace() == Some(workspace_key)
}

fn reload_detail(app: &mut App, id: crate::api::IssueId, reveal: Reveal) -> Effects {
    app.workspace.outdate_detail(&id);

    if app.workspace.shown() != Some(&id) {
        let is_related = app.related().is_some_and(|related| {
            related
                .iter()
                .filter_map(Relative::ticket)
                .any(|issue| issue.id == id)
        });

        return is_related
            .then(|| {
                Effect::Api(ApiCommand::LoadDetail {
                    target: id.into(),
                    reveal,
                })
            })
            .into();
    }

    app.workspace
        .begin_detail()
        .map(|target| Effect::Api(ApiCommand::LoadDetail { target, reveal }))
        .into()
}

fn commit_detail(app: &mut App, detail: IssueDetail, reveal: Reveal) {
    let newest = comments::newest_comment(&detail).cloned();
    let near = app.whereabouts().near;

    if !app.workspace.set_detail(detail, app.now) {
        return;
    }

    app.ui.drawn.conversation = None;
    app.clear_transient_status();

    if reveal == Reveal::NewestComment {
        app.ui.reading.spot = newest.map(Spot::Comment);
        app.ui.reading.conversation = Viewpoint::Revealing { near };

        if app.focus() == Focus::Main(Face::Ticket) {
            app.enter_main(Face::Conversation);
        }
    }
}

fn commit_failure(app: &mut App, target: FailureTarget, error: RequestError) -> Commands {
    if let FailureTarget::AddAccount(by) = target {
        return accounts::commit_add_failure(app, by, error);
    }

    let expired = matches!(error, RequestError::Unauthorised(_));
    let (report, remedy, command) = match error {
        RequestError::Unauthorised(report) => (report, Remedy::Workspaces, reauthenticate(app)),
        RequestError::Other(report) => (report, Remedy::None, Commands::default()),
    };
    let summary = report.summary.clone();

    match target {
        FailureTarget::Session => app.workspace.session.fail(summary),
        FailureTarget::Feed(key) => app.workspace.feeds.get_or_default(&key).fail(summary),
        FailureTarget::Inbox => app.workspace.fail_inbox(summary),
        FailureTarget::MarkNotifications(target) => match app.session.auth() {
            AuthState::Refreshing { .. } if expired => app.workspace.hold_mark(&target),
            AuthState::Refreshing { .. }
            | AuthState::Authenticated
            | AuthState::Unauthenticated => app.workspace.fail_mark(&target),
        },
        FailureTarget::CustomViews => app.workspace.saved_views.fail(summary),
        FailureTarget::Teams => app.workspace.teams.fail(summary),
        FailureTarget::Detail(target) => app.workspace.fail_detail(&target, summary),
        FailureTarget::States { team_id } => {
            app.workspace.states.get_or_default(&team_id).fail(summary);
        }
        FailureTarget::Members { team_id } => {
            app.workspace.members.get_or_default(&team_id).fail(summary);
        }
        FailureTarget::UserSearch => stop_assign_picker(app.picker_mut()),
        FailureTarget::LabelSearch => {
            if let Some(overlay) = app.labels_mut() {
                overlay.results = LabelResults::Loaded(Vec::new());
            }
        }
        FailureTarget::Compose(recovery) => {
            report_failure(app, report, remedy);

            if command.is_empty() {
                return comments::recover_compose(app, *recovery).into();
            }

            comments::reopen_compose_cached(app, *recovery);

            return command;
        }
        FailureTarget::AddAccount(_) | FailureTarget::Ephemeral => {}
    }

    report_failure(app, report, remedy);

    command
}

pub(super) fn report_sign_in_lost(app: &mut App, summary: &str) {
    problems::report(
        app,
        Report::new(summary)
            .with_detail("Sign in with the browser again from the workspaces picker."),
        Remedy::Workspaces,
    );
}

fn report_failure(app: &mut App, report: Report, remedy: Remedy) {
    let refreshing = matches!(app.session.auth(), AuthState::Refreshing { .. });

    if remedy == Remedy::Workspaces && refreshing {
        return;
    }

    problems::report(app, report, remedy);
}

fn refreshable(app: &App) -> Option<String> {
    app.session.active_refresh_token()?;

    app.session.active_workspace().map(str::to_string)
}

fn reauthenticate(app: &mut App) -> Commands {
    match app.session.auth() {
        AuthState::Authenticated => match refreshable(app) {
            Some(workspace_key) => {
                app.session.begin_refresh(app.now);
                Commands::runtime(RuntimeCommand::RefreshToken { workspace_key })
            }
            None => {
                app.session.expired();
                Commands::default()
            }
        },
        AuthState::Refreshing { .. } | AuthState::Unauthenticated => Commands::default(),
    }
}
