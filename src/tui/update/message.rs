use super::nav::clamp_selection;
use crate::api::{
    Credential, IssueDetail, IssueSummary, Label, NotificationItem, Page, Session, StateOption,
    TeamId, User,
};
use crate::store::Account;
use crate::tui::accounts::{self, AccountOrigin, AuthState, CheckOutcome};
use crate::tui::app::App;
use crate::tui::cache::Stale;
use crate::tui::comments;
use crate::tui::feed::{feed_keep_id, revalidate_focus, FeedKey, FeedRequest};
use crate::tui::focus::{Cursor, DetailView, Focus, LeftPanel, Reveal, Scroll};
use crate::tui::issue_edit::{stop_assign_picker, LabelResults};
use crate::tui::message::{
    ApiCommand, Commands, Effect, Effects, FailureTarget, Message, RequestError, RuntimeCommand,
    StoreCommand,
};
use crate::tui::problems::{self, Remedy, Report};
use crate::tui::status::Status;
use crate::tui::view::ViewKind;
use crate::tui::{feed, images, issue_edit};

enum Transition {
    SessionLoaded(Session),
    FeedApplied {
        key: FeedKey,
        request: FeedRequest,
        page: Page<IssueSummary>,
        keep: Option<crate::api::IssueId>,
    },
    InboxApplied {
        request: FeedRequest,
        page: Page<NotificationItem>,
        active: bool,
        keep: Option<String>,
    },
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
        focused: bool,
        settle: bool,
    },
    RecentLoaded(Vec<IssueSummary>),
    RecentCleared {
        leave_panel: bool,
    },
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
        on_detail: bool,
    },
    ReloadDetail {
        id: crate::api::IssueId,
        reveal: Reveal,
        status: Option<Status>,
        on_detail: bool,
    },
    AccountAdded {
        account: Box<Account>,
        origin: AccountOrigin,
    },
    LoginSucceeded(Credential),
    TokenRefreshed {
        workspace_key: String,
        credential: Credential,
    },
    RefreshFailed {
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
    let transition = reduce(app, msg);
    commit(app, transition)
}

fn reduce(app: &App, msg: Message) -> Transition {
    match msg {
        Message::SessionLoaded(session) => Transition::SessionLoaded(session),
        Message::FeedLoaded { key, request, page } => {
            let keep = feed_keep_id(app, &key);
            Transition::FeedApplied {
                key,
                request,
                page,
                keep,
            }
        }
        Message::InboxLoaded { request, page } => {
            let active = matches!(app.active_view().kind, ViewKind::Inbox);
            let keep = active
                .then(|| app.selected_notification().map(|n| n.grouping_key.clone()))
                .flatten();
            Transition::InboxApplied {
                request,
                page,
                active,
                keep,
            }
        }
        Message::CustomViewsLoaded(views) => Transition::CustomViewsLoaded(views),
        Message::TeamsLoaded { teams } => Transition::TeamsLoaded(teams),
        Message::ImageLoaded { url, image } => Transition::ImageLoaded { url, image },
        Message::ImageFailed { url, reason } => Transition::ImageFailed { url, reason },
        Message::ImageEncoded { url, size, encoded } => {
            Transition::ImageEncoded { url, size, encoded }
        }
        Message::DetailLoaded { detail, reveal } => {
            let focused = app
                .focus()
                .detail()
                .is_some_and(|focus| focus.issue.matches_detail(&detail));
            let revalidates = app
                .workspace
                .detail()
                .value()
                .is_some_and(|current| current.id == detail.id);

            Transition::DetailLoaded {
                detail,
                reveal,
                focused,
                settle: focused || revalidates,
            }
        }
        Message::RecentLoaded(issues) => Transition::RecentLoaded(issues),
        Message::RecentCleared => Transition::RecentCleared {
            leave_panel: app.focus().left() == LeftPanel::Recent,
        },
        Message::StatesLoaded { team_id, states } => Transition::StatesLoaded { team_id, states },
        Message::MembersLoaded { team_id, members } => {
            Transition::MembersLoaded { team_id, members }
        }
        Message::UsersFound { query, users } => Transition::UsersFound { query, users },
        Message::LabelsFound { query, labels } => Transition::LabelsFound { query, labels },
        Message::IssueUpdated { id } => Transition::IssueUpdated {
            on_detail: focused_on_issue(app, &id),
            id,
        },
        Message::CommentPosted { id } => {
            let reveal = match app.focus() {
                Focus::Detail(detail) if detail.view.is_comments() => Reveal::NewestComment,
                Focus::Detail(_)
                | Focus::MyWork
                | Focus::Recent
                | Focus::SavedViews
                | Focus::Teams
                | Focus::View(_) => Reveal::Bottom,
            };
            Transition::ReloadDetail {
                on_detail: focused_on_issue(app, &id),
                id,
                reveal,
                status: Some(Status::CommentPosted),
            }
        }
        Message::CommentEdited { id } => Transition::ReloadDetail {
            on_detail: focused_on_issue(app, &id),
            id,
            reveal: Reveal::Top,
            status: Some(Status::CommentEdited),
        },
        Message::CommentDeleted { id } => Transition::ReloadDetail {
            on_detail: focused_on_issue(app, &id),
            id,
            reveal: Reveal::Top,
            status: Some(Status::CommentDeleted),
        },
        Message::ReactionToggled { id } => Transition::ReloadDetail {
            on_detail: focused_on_issue(app, &id),
            id,
            reveal: Reveal::Keep,
            status: None,
        },
        Message::AccountAdded { account, origin } => Transition::AccountAdded { account, origin },
        Message::LoginSucceeded { credential } => Transition::LoginSucceeded(credential),
        Message::TokenRefreshed {
            workspace_key,
            credential,
        } => Transition::TokenRefreshed {
            workspace_key,
            credential,
        },
        Message::RefreshFailed { workspace_key } => Transition::RefreshFailed { workspace_key },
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

fn focused_on_issue(app: &App, id: &crate::api::IssueId) -> bool {
    app.focus()
        .detail()
        .is_some_and(|detail| detail.issue.matches_id(id))
}

fn commit(app: &mut App, transition: Transition) -> Commands {
    match transition {
        Transition::SessionLoaded(session) => {
            app.workspace.session.set(session, app.now);
            app.session.authenticated();
            Commands::default()
        }
        Transition::FeedApplied {
            key,
            request,
            page,
            keep,
        } => feed::commit_feed(app, &key, &request, page, keep),
        Transition::InboxApplied {
            request,
            page,
            active,
            keep,
        } => feed::commit_inbox(app, &request, page, active, keep),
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
        Transition::DetailLoaded {
            detail,
            reveal,
            focused,
            settle,
        } => commit_detail(app, *detail, reveal, focused, settle),
        Transition::RecentLoaded(issues) => {
            app.merge_recent(issues);

            let len = app.workspace.recently_viewed.len();
            clamp_selection(&mut app.workspace.recent_state, len);

            Commands::default()
        }
        Transition::RecentCleared { leave_panel } => {
            app.workspace.recently_viewed.clear();
            app.workspace.recent_state.select(Some(0));
            app.ui.status = Some(Status::RecentCleared);

            if leave_panel {
                app.focus_my_work();
            }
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
        Transition::IssueUpdated { id, on_detail } => {
            app.ui.status = Some(Status::IssueUpdated);
            app.workspace.feeds.invalidate_all();
            app.workspace.inbox.mark_stale();
            let mut refresh = revalidate_focus(app);

            if on_detail {
                app.workspace.begin_detail();

                refresh.push(Effect::Api(ApiCommand::LoadDetail {
                    target: id.into(),
                    reveal: Reveal::Top,
                }));
            }

            refresh.into()
        }
        Transition::ReloadDetail {
            id,
            reveal,
            status,
            on_detail,
        } => {
            if let Some(status) = status {
                app.ui.status = Some(status);
            }

            if !on_detail {
                return Commands::default();
            }

            app.workspace.begin_detail();

            Commands::from(Effect::Api(ApiCommand::LoadDetail {
                target: id.into(),
                reveal,
            }))
        }
        Transition::AccountAdded { account, origin } => {
            accounts::commit_added(app, account, origin)
        }
        Transition::LoginSucceeded(credential) => {
            app.ui.status = Some(Status::ConnectingWorkspace);
            Commands::runtime(RuntimeCommand::AddAccount {
                credential,
                origin: AccountOrigin::Saved,
            })
        }
        Transition::TokenRefreshed {
            workspace_key,
            credential,
        } => {
            app.session.set_credential(&workspace_key, credential);

            if !is_active_workspace(app, &workspace_key) {
                return Commands::default();
            }

            app.session.authenticated();

            Commands::runtime(RuntimeCommand::Reconnect)
        }
        Transition::RefreshFailed { workspace_key } => {
            if is_active_workspace(app, &workspace_key) {
                app.session.expired();
                problems::report(
                    app,
                    Report::new("Your browser sign-in expired and could not be refreshed")
                        .with_detail("Sign in with the browser again from the workspaces picker."),
                    Remedy::Workspaces,
                );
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

fn commit_detail(
    app: &mut App,
    detail: IssueDetail,
    reveal: Reveal,
    focused: bool,
    settle: bool,
) -> Commands {
    if !settle {
        return Commands::default();
    }

    let id = detail.id.clone();

    app.workspace.set_detail(detail, app.now);
    app.clear_transient_status();

    if !focused {
        return Commands::default();
    }

    app.refocus_detail_issue(id.into());

    let Some(detail) = app.workspace.detail().value() else {
        return Commands::default();
    };
    let summary = IssueSummary::from_detail(detail);
    let len = detail.thread_len();
    let newest = match reveal {
        Reveal::NewestComment => comments::newest_comment_index(detail),
        Reveal::Keep | Reveal::Top | Reveal::Bottom => None,
    };

    if let Some(view) = app.focus().detail().map(|focus| focus.view) {
        app.set_detail_view(revealed_view(view, reveal, len, newest));
    }

    app.record_recent(summary);

    let mut effects = Effects::default();
    effects.push(Effect::Store(StoreCommand::SaveRecent(
        app.workspace.recently_viewed.clone(),
    )));

    effects.into()
}

fn revealed_view(
    view: DetailView,
    reveal: Reveal,
    len: usize,
    newest: Option<usize>,
) -> DetailView {
    match view {
        DetailView::Reading { scroll } => DetailView::Reading {
            scroll: match reveal {
                Reveal::Keep => scroll,
                Reveal::Top | Reveal::NewestComment => Scroll::Top,
                Reveal::Bottom => Scroll::Bottom,
            },
        },
        DetailView::Comments { at } if len > 0 => {
            let index = newest.unwrap_or(at.index()).min(len - 1);

            DetailView::Comments {
                at: Cursor::new(index, len).unwrap_or(at),
            }
        }
        DetailView::Comments { .. } => DetailView::reading(),
    }
}

fn commit_failure(app: &mut App, target: FailureTarget, error: RequestError) -> Commands {
    if let FailureTarget::AddAccount(origin) = target {
        return accounts::commit_add_failure(app, origin, error);
    }

    let (report, remedy, command) = match error {
        RequestError::Unauthorised(report) => (report, Remedy::Workspaces, reauthenticate(app)),
        RequestError::Other(report) => (report, Remedy::None, Commands::default()),
    };
    let summary = report.summary.clone();

    match target {
        FailureTarget::Session => app.workspace.session.fail(summary),
        FailureTarget::Feed(key) => app.workspace.feeds.get_or_default(&key).fail(summary),
        FailureTarget::Inbox => app.workspace.inbox.fail(summary),
        FailureTarget::CustomViews => app.workspace.saved_views.views.fail(summary),
        FailureTarget::Teams => app.workspace.teams.teams.fail(summary),
        FailureTarget::Detail => app.workspace.fail_detail(summary),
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
