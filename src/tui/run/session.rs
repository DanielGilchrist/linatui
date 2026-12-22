use std::time::Duration;

use super::{
    ephemeral_failure, failed, run_commands, run_effect, save_memory, ClientFactory, Connection,
    Runtime,
};
use crate::api::Credential;
use crate::store::{Account, Accounts, MemoryStore, SavedAccounts, StateDir};
use crate::tui::accounts::{self, AccountOrigin, AddedBy, CheckOutcome};
use crate::tui::app::App;
use crate::tui::event::Lane;
use crate::tui::message::{FailureTarget, Message};
use crate::tui::problems::{self, Remedy, Report};
use crate::tui::status::Status;
use crate::tui::update;

const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

pub(super) fn startup_connection(
    app: &mut App,
    loaded: &Accounts,
    state: &StateDir,
    make_client: &ClientFactory,
) -> Option<Connection> {
    let account = loaded
        .active
        .as_deref()
        .and_then(|key| loaded.accounts.iter().find(|a| a.workspace_key == key))
        .or_else(|| loaded.accounts.first())?;

    if !app.session.activate(&account.workspace_key) {
        return None;
    }

    Some(Connection::open(
        app,
        state,
        make_client(account.credential.clone()),
        account.namespace(),
    ))
}

pub(super) fn dispatch_check(rt: &Runtime, account: Account) {
    let api = (rt.make_client)(account.credential.clone());
    let tx = rt.tx.clone();

    tokio::spawn(async move {
        let outcome = match tokio::time::timeout(CHECK_TIMEOUT, api.session()).await {
            Ok(Ok(_)) => CheckOutcome::Reachable,
            Ok(Err(error)) => CheckOutcome::from_error(&error),
            Err(_) => CheckOutcome::Unreachable,
        };

        let message = Message::AccountChecked {
            workspace_key: account.workspace_key,
            credential: account.credential,
            outcome,
        };

        let _ = tx.send((Lane::Host, message));
    });
}

pub(super) fn switch_workspace(rt: &mut Runtime, app: &mut App, account: &Account) {
    if is_open(rt, app, account) {
        resume(rt, app);
    } else if leave_for(rt, app, account) {
        open_active(rt, app);
    }
}

pub(super) fn open_added_workspace(rt: &mut Runtime, app: &mut App, account: &Account) {
    if is_open(rt, app, account) {
        reconnect(rt, app);
    } else if leave_for(rt, app, account) {
        open_active(rt, app);
    } else {
        persist_accounts(rt, app);
    }
}

fn is_open(rt: &Runtime, app: &App, account: &Account) -> bool {
    app.session.active_workspace() == Some(account.workspace_key.as_str())
        && rt
            .conn
            .as_ref()
            .is_some_and(|conn| conn.namespace == account.namespace())
}

#[must_use]
fn leave_for(rt: &mut Runtime, app: &mut App, account: &Account) -> bool {
    if let Err(error) = save_memory(app, rt) {
        if app.workspace.panels.take_unsaved_warning() {
            let error =
                format!("Still in this workspace, switch again to leave without saving. {error}");
            let _ = rt.tx.send((Lane::Host, ephemeral_failure(error)));

            return false;
        }
    }

    app.session.activate(&account.workspace_key)
}

fn open_active(rt: &mut Runtime, app: &mut App) {
    let left = rt.conn.as_ref().map(|conn| conn.namespace.clone());

    if let Some(namespace) = &left {
        let cache = app.persisted_cache();
        crate::store::save_feeds(&rt.state, namespace, &cache);
    }

    disconnect(rt, app);
    save_accounts(rt, app);

    if let Some(namespace) = left {
        let listed = app
            .session
            .logins()
            .any(|login| login.account().namespace() == namespace);

        if !listed {
            if let Err(error) = rt.accounts.forget_if_removed(&rt.state, &namespace) {
                let _ = rt.tx.send((Lane::Host, ephemeral_failure(error)));
            }
        }
    }

    let Some(account) = app.session.active_account().cloned() else {
        return;
    };

    rt.conn = Some(Connection::open(
        app,
        &rt.state,
        (rt.make_client)(account.credential.clone()),
        account.namespace(),
    ));

    for effect in update::initial_commands(app) {
        run_effect(rt, effect);
    }
}

pub(super) fn forget_if_removed_elsewhere(rt: &Runtime, app: &App) -> Result<(), String> {
    match app.session.active_login() {
        Some(login) if login.was_stored() => rt
            .accounts
            .forget_if_removed(&rt.state, &login.account().namespace()),
        Some(_) | None => Ok(()),
    }
}

fn disconnect(rt: &mut Runtime, app: &mut App) {
    rt.generation = rt.generation.next();
    rt.conn = None;
    app.reset_workspace();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenCredential {
    Unchanged,
    Replaced,
}

pub(super) fn persist_accounts(rt: &mut Runtime, app: &mut App) {
    match save_accounts(rt, app) {
        OpenCredential::Unchanged => {}
        OpenCredential::Replaced => resume(rt, app),
    }
}

fn save_accounts(rt: &mut Runtime, app: &mut App) -> OpenCredential {
    match rt.accounts.save(&app.session.kept_logins()) {
        Ok(SavedAccounts {
            accounts,
            complaint,
        }) => {
            let open = take_stored(rt, app, accounts);

            if let Some(complaint) = complaint {
                report_unread_logins(app, complaint);
            }

            open
        }
        Err(reason) => {
            report_accounts_problem(app, "Your logins couldn't be saved", reason);

            OpenCredential::Unchanged
        }
    }
}

fn take_stored(rt: &mut Runtime, app: &mut App, accounts: Vec<Account>) -> OpenCredential {
    let before = app.session.active_login().cloned();

    for effect in accounts::relist(app, accounts) {
        run_effect(rt, effect);
    }

    let (Some(before), Some(now)) = (before, app.session.active_login().cloned()) else {
        return OpenCredential::Unchanged;
    };

    if before != now {
        put_files_back(rt, app);
    }

    if before.origin() == AccountOrigin::Saved && now.origin() == AccountOrigin::RemovedElsewhere {
        let summary = format!(
            "{} was removed in another running copy. It stays open here until you leave",
            now.account().org_name
        );
        problems::report(app, Report::new(summary), Remedy::None);
    }

    if before.account().credential == now.account().credential {
        OpenCredential::Unchanged
    } else {
        OpenCredential::Replaced
    }
}

fn put_files_back(rt: &mut Runtime, app: &mut App) {
    let Some(conn) = &mut rt.conn else {
        return;
    };
    let panels = &mut app.workspace.panels;

    if let MemoryStore::Writable(file) = &mut conn.memory {
        if file.start_over_if_gone() {
            panels.note_unsaved();
        }
    }

    if let Err(error) = conn.setup.put_back_if_gone(panels.setup()) {
        let _ = rt.tx.send((Lane::Host, ephemeral_failure(error)));
    }
}

fn resume(rt: &mut Runtime, app: &mut App) {
    let (Some(conn), Some(account)) = (&mut rt.conn, app.session.active_account()) else {
        return;
    };

    conn.api = (rt.make_client)(account.credential.clone());
    rt.generation = rt.generation.next();
    app.session.authenticated();

    for effect in update::reconnect(app) {
        run_effect(rt, effect);
    }
}

pub(super) fn report_unread_logins(app: &mut App, complaint: String) {
    report_accounts_problem(app, "Your saved logins couldn't be read", complaint);
}

fn report_accounts_problem(app: &mut App, summary: &str, detail: String) {
    problems::report(app, Report::new(summary).with_detail(detail), Remedy::None);
}

pub(super) fn add_account(rt: &Runtime, credential: Credential, by: AddedBy) {
    let api = (rt.make_client)(credential.clone());
    let tx = rt.tx.clone();

    tokio::spawn(async move {
        let message = match api.session().await {
            Ok(session) => Message::AccountAdded {
                account: Box::new(Account {
                    workspace_key: session.org_url_key,
                    org_name: session.org_name,
                    credential,
                }),
                by,
            },
            Err(error) => failed(FailureTarget::AddAccount(by), &error),
        };

        let _ = tx.send((Lane::Host, message));
    });
}

pub(super) fn forget_account(rt: &mut Runtime, app: &mut App, account: &Account, was_active: bool) {
    crate::store::forget_workspace(&rt.state, &account.namespace());

    if !was_active {
        persist_accounts(rt, app);
        return;
    }

    disconnect(rt, app);
    app.ui.status = Some(Status::WorkspaceRemoved);
    save_accounts(rt, app);

    for effect in accounts::open_picker(app) {
        run_effect(rt, effect);
    }
}

pub(super) fn refresh_token(rt: &Runtime, app: &App, workspace_key: String) {
    let Some(held) = app
        .session
        .account(&workspace_key)
        .map(|account| account.credential.clone())
    else {
        return;
    };
    let Some(refresh_token) = app.session.refresh_token_for(&workspace_key) else {
        let _ = rt.tx.send((
            Lane::Host,
            Message::RefreshFailed {
                workspace_key,
                failed: held,
            },
        ));

        return;
    };

    let tx = rt.tx.clone();

    tokio::spawn(async move {
        let message = match crate::oauth::refresh(&refresh_token).await {
            Ok(token) => Message::TokenRefreshed {
                workspace_key,
                refreshed: held,
                credential: Credential::OAuth(token),
            },
            Err(_) => Message::RefreshFailed {
                workspace_key,
                failed: held,
            },
        };

        let _ = tx.send((Lane::Host, message));
    });
}

pub(super) fn reconnect(rt: &mut Runtime, app: &mut App) {
    let Some(account) = app.session.active_account().cloned() else {
        return;
    };

    if is_open(rt, app, &account) {
        save_accounts(rt, app);
        resume(rt, app);
    } else {
        switch_workspace(rt, app, &account);
    }
}

pub(super) fn recheck_login(
    rt: &mut Runtime,
    app: &mut App,
    workspace_key: String,
    failed: &Credential,
) {
    if app
        .session
        .active_account()
        .is_none_or(|open| open.workspace_key != workspace_key || &open.credential != failed)
    {
        return;
    }

    match rt.accounts.changed_elsewhere(&workspace_key) {
        Some(stored) if &stored.credential != failed => {
            app.session
                .set_credential(&workspace_key, stored.credential);
            reconnect(rt, app);
        }
        Some(_) | None => {
            let commands = update::apply(app, Message::SignInExpired { workspace_key });
            run_commands(rt, app, commands);
        }
    }
}

pub(super) fn begin_login(rt: &Runtime) {
    let tx = rt.tx.clone();
    let platform = rt.platform;

    tokio::spawn(async move {
        let message = match crate::oauth::login(platform).await {
            Ok(credential) => Message::LoginSucceeded { credential },
            Err(error) => ephemeral_failure(error.to_string()),
        };

        let _ = tx.send((Lane::Host, message));
    });
}
