mod build;
mod update;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use crossterm::event::{KeyCode, KeyEvent};
use linatui::api::prelude::*;
use linatui::api::{self, fixture::FixtureClient, Client, Credential};
use linatui::store::{Account, StateDir};
use linatui::tui::render::theme::ColourMode;
use linatui::tui::run::Bootstrap;
use linatui::tui::{self, app::App, panels::Source};
use ratatui_image::picker::Picker;

const API_KEY_VARIABLE: &str = "LINEAR_API_KEY";
const EARLIER_NAME: &str = "linear-tui";

#[derive(Parser)]
#[command(author, version = build::THIS.to_string(), about, long_about = None)]
struct Args {
    #[arg(long, global = true)]
    api_key: Option<String>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Print one screen, from made-up data unless --fixture is given")]
    Render(RenderArgs),
    #[command(about = "Save your own tickets as a fixture for render")]
    Record(RecordArgs),
    #[command(about = "Replace this program with the newest published build")]
    Update(update::Wanted),
}

#[derive(Parser)]
struct RenderArgs {
    #[arg(long)]
    fixture: Option<PathBuf>,

    #[arg(
        long,
        help = "What to show: inbox, queue, recent, a ticket, a view or a filter"
    )]
    show: Option<String>,

    #[arg(long, help = "Keys to press first, such as \"jj enter m\"")]
    keys: Option<String>,

    #[arg(long, default_value_t = 160)]
    width: u16,

    #[arg(long, default_value_t = 44)]
    height: u16,

    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Ansi,
}

impl Format {
    fn draw(self, app: &mut App, width: u16, height: u16) -> String {
        match self {
            Format::Text => tui::render_to_string(app, width, height),
            Format::Ansi => tui::render_ansi_to_string(app, width, height),
        }
    }
}

#[derive(Parser)]
struct RecordArgs {
    #[arg(long, default_value = "fixtures/recorded.json")]
    out: PathBuf,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    match args.command {
        Some(Command::Render(render_args)) => headless_render(render_args).await,
        Some(Command::Record(record_args)) => {
            record(&resolve_api_key(&args.api_key)?, record_args).await
        }
        Some(Command::Update(wanted)) => update::run(&wanted),
        None => run_tui(bootstrap(args.api_key)).await,
    }
}

fn resolve_api_key(api_key: &Option<String>) -> Result<String> {
    api_key
        .clone()
        .or_else(|| std::env::var(API_KEY_VARIABLE).ok())
        .ok_or_else(|| anyhow!("Provide an API key via --api-key or {API_KEY_VARIABLE}"))
}

fn bootstrap(api_key: Option<String>) -> Bootstrap {
    match (api_key, std::env::var_os(API_KEY_VARIABLE)) {
        (Some(key), _) => Bootstrap::CommandLine(key),
        (None, Some(_)) => Bootstrap::FirstRun {
            variable: API_KEY_VARIABLE.to_string(),
        },
        (None, None) => Bootstrap::Saved,
    }
}

async fn run_tui(bootstrap: Bootstrap) -> Result<()> {
    let make_client: tui::run::ClientFactory =
        Arc::new(|credential| Arc::new(Client::new(credential)) as Arc<dyn LinearApi>);

    tui::render::theme::init(colour_mode());
    tui::render::image::init(image_picker());

    if let Some(overrides) = theme_overrides()? {
        tui::render::theme::init_overrides(overrides);
    }

    let home = home().ok_or_else(|| anyhow!("Could not resolve a home directory"))?;
    let path = state_base(&home).join(linatui::APP_NAME);
    adopt_state(&path, &earlier_state_dirs(&home))?;

    drop(ratatui::init());
    let mut app = App::new();
    let result = tui::run(&mut app, bootstrap, make_client, StateDir::at(path)).await;

    ratatui::restore();
    result
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
fn state_base(home: &Path) -> PathBuf {
    home.join("Library/Application Support")
}

#[cfg(target_os = "linux")]
fn state_base(home: &Path) -> PathBuf {
    xdg_state_home(home)
}

fn xdg_state_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"))
}

fn earlier_state_dirs(home: &Path) -> [PathBuf; 2] {
    [state_base(home), xdg_state_home(home)].map(|base| base.join(EARLIER_NAME))
}

fn adopt_state(current: &Path, earlier: &[PathBuf]) -> Result<()> {
    if current.exists() {
        return Ok(());
    }

    match earlier.iter().find(|directory| directory.exists()) {
        Some(found) => std::fs::rename(found, current).with_context(|| {
            format!(
                "Could not move {} to {}",
                found.display(),
                current.display()
            )
        }),
        None => Ok(()),
    }
}

fn image_picker() -> Picker {
    Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks())
}

fn colour_mode() -> ColourMode {
    match std::env::var_os("NO_COLOR") {
        Some(value) if !value.is_empty() => ColourMode::Monochrome,
        _ => ColourMode::Ansi,
    }
}

fn theme_overrides() -> Result<Option<linatui::tui::render::theme::Overrides>> {
    let Some(path) = std::env::var_os("LINATUI_THEME").map(PathBuf::from) else {
        return Ok(None);
    };

    let json = std::fs::read_to_string(&path)
        .with_context(|| format!("Could not read theme file {}", path.display()))?;

    let overrides = linatui::tui::render::theme::Overrides::parse(&json)
        .with_context(|| format!("Could not parse theme file {}", path.display()))?;

    Ok(Some(overrides))
}

async fn headless_render(args: RenderArgs) -> Result<()> {
    tui::render::theme::init(ColourMode::Ansi);
    tui::render::image::init(Picker::halfblocks());

    let api: Arc<dyn LinearApi> = match &args.fixture {
        Some(path) => Arc::new(FixtureClient::from_path(path)?),
        None => Arc::new(FixtureClient::sample()),
    };

    let mut app = App::new();
    let session = api.session().await?;
    app.session.upsert_account(Account {
        workspace_key: session.org_url_key.clone(),
        org_name: session.org_name,
        credential: Credential::PersonalKey(String::new()),
    });
    anyhow::ensure!(
        app.session.activate(&session.org_url_key),
        "The fixture's workspace can't be opened"
    );

    let commands = tui::update::initial_commands(&mut app);
    tui::run::settle(&mut app, api.as_ref(), commands.into()).await;

    if let Some(show) = &args.show {
        let source = Source::parse(show)?;
        app.visit(|panels, left| panels.peek(source, left));
    }

    show_settled(&mut app, api.as_ref()).await;

    let mut output = args.format.draw(&mut app, args.width, args.height);

    for key in presses(args.keys.as_deref().unwrap_or_default()) {
        let commands = tui::update::handle_key(&mut app, key);
        tui::run::settle(&mut app, api.as_ref(), commands).await;
        show_settled(&mut app, api.as_ref()).await;
        output = args.format.draw(&mut app, args.width, args.height);
    }

    print!("{output}");
    Ok(())
}

async fn show_settled(app: &mut App, api: &dyn LinearApi) {
    let listed = tui::update::show_current(app);
    tui::run::settle(app, api, listed).await;

    let shown = tui::update::show_current(app);
    tui::run::settle(app, api, shown).await;
}

fn presses(keys: &str) -> Vec<KeyEvent> {
    keys.split_whitespace()
        .flat_map(|word| match word {
            "enter" => vec![KeyCode::Enter],
            "esc" => vec![KeyCode::Esc],
            "tab" => vec![KeyCode::Tab],
            "space" => vec![KeyCode::Char(' ')],
            word => word.chars().map(KeyCode::Char).collect(),
        })
        .map(KeyEvent::from)
        .collect()
}

async fn record(api_key: &str, args: RecordArgs) -> Result<()> {
    use api::fixture::Fixture;
    use api::IssueFilter;

    let client = Client::new(Credential::PersonalKey(api_key.to_string()));
    let session = client.session().await?;
    let issues = client
        .issues(&IssueFilter::assigned_to_me(), None)
        .await?
        .items;

    let notifications = client.notifications(None).await?.items;
    let saved_views = client.custom_views().await?;

    let mut details = Vec::new();
    for issue in issues.iter().take(5) {
        if let Some(detail) = client.issue_detail(&issue.id.clone().into()).await? {
            details.push(detail);
        }
    }

    let mut saved_view_issues = std::collections::HashMap::new();
    let mut saved_view_preferences = std::collections::HashMap::new();
    for view in &saved_views {
        let loaded = client.custom_view_issues(&view.id, None).await?;
        saved_view_issues.insert(view.id.clone(), loaded.page.items);
        saved_view_preferences.insert(view.id.clone(), loaded.preferences);
    }

    let fixture = Fixture {
        viewer: session.user,
        org_name: session.org_name,
        org_url_key: session.org_url_key,
        notifications,
        saved_views,
        issues,
        saved_view_issues,
        saved_view_preferences,
        details,
    };

    if let Some(parent) = args.out.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::write(&args.out, serde_json::to_string_pretty(&fixture)?)?;
    eprintln!("Wrote fixture to {}", args.out.display());

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_saved_under_the_earlier_name_is_kept() -> Result<()> {
        let home = tempfile::tempdir()?;
        let current = home.path().join("linatui");
        let missing = home.path().join("missing");
        let earlier = home.path().join("linear-tui");
        std::fs::create_dir(&earlier)?;
        std::fs::write(earlier.join("accounts.json"), "logins")?;

        adopt_state(&current, &[missing, earlier.clone()])?;

        assert_eq!(
            std::fs::read_to_string(current.join("accounts.json"))?,
            "logins"
        );
        assert!(!earlier.exists());

        Ok(())
    }

    #[test]
    fn what_is_saved_now_is_never_replaced_by_the_earlier_name() -> Result<()> {
        let home = tempfile::tempdir()?;
        let current = home.path().join("linatui");
        let earlier = home.path().join("linear-tui");
        std::fs::create_dir(&current)?;
        std::fs::create_dir(&earlier)?;
        std::fs::write(current.join("accounts.json"), "now")?;
        std::fs::write(earlier.join("accounts.json"), "before")?;

        adopt_state(&current, std::slice::from_ref(&earlier))?;

        assert_eq!(
            std::fs::read_to_string(current.join("accounts.json"))?,
            "now"
        );
        assert!(earlier.exists());

        Ok(())
    }
}
