use std::time::Duration;

use super::{ephemeral_failure, failed, run_effect, ClientFactory, Connection, Runtime};
use crate::api::Credential;
use crate::store::{Account, StateDir};
use crate::tui::accounts::{self, AccountOrigin, CheckOutcome};
use crate::tui::app::App;
use crate::tui::event::Lane;
use crate::tui::message::{FailureTarget, Message};
use crate::tui::status::Status;
use crate::tui::update;

const CHECK_TIMEOUT: Duration = Duration::from_secs(15);

pub(super) fn startup_connection(
    app: &mut App,
    loaded: &crate::store::Accounts,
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

    Some(Connection {
        api: make_client(account.credential.clone()),
        namespace: account.namespace(),
    })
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

pub(super) fn switch_workspace(rt: &mut Runtime, app: &mut App, account: Account) {
    if !app.session.activate(&account.workspace_key) {
        return;
    }

    if let Some(conn) = &rt.conn {
        let cache = crate::store::build_cache(&app.workspace.feeds, &app.workspace.inbox, app.now);
        crate::store::save_feeds(&rt.state, &conn.namespace, &cache);
    }

    rt.generation = rt.generation.next();
    rt.conn = Some(Connection {
        api: (rt.make_client)(account.credential.clone()),
        namespace: account.namespace(),
    });

    app.reset_workspace();

    persist_accounts(&rt.state, app);

    if let Some(conn) = &rt.conn {
        if let Some(cache) = crate::store::load_feeds(&rt.state, &conn.namespace) {
            update::restore_feeds(app, cache);
        }
    }

    for effect in update::initial_commands(app) {
        run_effect(rt, effect);
    }
}

pub(super) fn persist_accounts(state: &StateDir, app: &App) {
    let accounts = app.session.saved_accounts();
    let active = app.session.saved_active().map(str::to_string).or_else(|| {
        crate::store::load_accounts(state)
            .active
            .filter(|key| accounts.iter().any(|a| &a.workspace_key == key))
    });

    crate::store::save_accounts(state, &accounts, active.as_deref());
}

pub(super) fn add_account(rt: &Runtime, credential: Credential, origin: AccountOrigin) {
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
                origin,
            },
            Err(error) => failed(FailureTarget::AddAccount(origin), &error),
        };

        let _ = tx.send((Lane::Host, message));
    });
}

pub(super) fn forget_account(rt: &mut Runtime, app: &mut App, account: &Account, was_active: bool) {
    persist_accounts(&rt.state, app);
    crate::store::forget_workspace(&rt.state, &account.namespace());

    if !was_active {
        return;
    }

    rt.generation = rt.generation.next();
    rt.conn = None;
    app.reset_workspace();
    app.ui.status = Some(Status::WorkspaceRemoved);

    for effect in accounts::open_picker(app) {
        run_effect(rt, effect);
    }
}

pub(super) fn refresh_token(rt: &Runtime, app: &App, workspace_key: String) {
    let Some(refresh_token) = app.session.refresh_token_for(&workspace_key) else {
        let _ = rt
            .tx
            .send((Lane::Host, Message::RefreshFailed { workspace_key }));

        return;
    };

    let tx = rt.tx.clone();

    tokio::spawn(async move {
        let message = match crate::oauth::refresh(&refresh_token).await {
            Ok(token) => Message::TokenRefreshed {
                workspace_key,
                credential: Credential::OAuth(token),
            },
            Err(_) => Message::RefreshFailed { workspace_key },
        };

        let _ = tx.send((Lane::Host, message));
    });
}

pub(super) fn reconnect(rt: &mut Runtime, app: &mut App) {
    let Some(account) = app.session.active_account().cloned() else {
        return;
    };

    rt.generation = rt.generation.next();
    rt.conn = Some(Connection {
        api: (rt.make_client)(account.credential.clone()),
        namespace: account.namespace(),
    });

    persist_accounts(&rt.state, app);

    if rt.conn.is_some() {
        for effect in update::reconnect(app) {
            run_effect(rt, effect);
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
