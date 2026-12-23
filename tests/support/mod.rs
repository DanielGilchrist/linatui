use linatui::api::Credential;
use linatui::store::Account;
use linatui::tui::app::App;

pub fn sign_in(app: &mut App) {
    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Test".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("ws"));
}
