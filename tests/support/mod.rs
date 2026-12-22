use linear_tui::api::Credential;
use linear_tui::store::Account;
use linear_tui::tui::app::App;

pub fn sign_in(app: &mut App) {
    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Test".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("ws"));
}
