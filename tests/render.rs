#[path = "support/home.rs"]
mod home;
mod support;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use home::{clock, open_home, settle_shown};
use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::prelude::*;
use linear_tui::api::{Credential, ImageUrl, TeamId};
use linear_tui::api::{Label, LabelId, Rgb};
use linear_tui::store::Account;
use linear_tui::tui::app::{Activity, App};
use linear_tui::tui::cache::Remote;
use linear_tui::tui::feed::FeedRequest;
use linear_tui::tui::message::{
    Commands, Effect, EncodeImage, FailureTarget, ImageCommand, Message, RequestError,
};
use linear_tui::tui::render::image::EncodeFailure;
use linear_tui::tui::update::{apply, handle_key};
use linear_tui::tui::{render_styled_to_string, render_to_string};
use support::sign_in;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn edit(app: &mut App, field: char) {
    press_key(app, 'e');
    handle_key(app, KeyEvent::new(KeyCode::Char(field), KeyModifiers::NONE));
}

struct Settled {
    frame: String,
    encodes: usize,
}

fn encode_requests(commands: Commands) -> Vec<EncodeImage> {
    match commands {
        Commands::Effects(effects) => effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Image(ImageCommand::Encode(request)) => Some(request),
                Effect::Image(ImageCommand::Fetch { .. })
                | Effect::Api(_)
                | Effect::Store(_)
                | Effect::Platform(_)
                | Effect::LoadPullRequest(_)
                | Effect::CheckAccount(_) => None,
            })
            .collect(),
        Commands::Runtime(_) => Vec::new(),
    }
}

fn settle(app: &mut App, width: u16, height: u16) -> TestResult<Settled> {
    let mut frame = render_to_string(app, width, height);
    let mut encodes = 0;

    for _ in 0..8 {
        let requests = encode_requests(linear_tui::tui::images::after_render(app));

        if requests.is_empty() {
            return Ok(Settled { frame, encodes });
        }

        for EncodeImage { url, request } in requests {
            let size = request.size;
            let encoded =
                linear_tui::tui::render::image::encode(&request.source, size).map(Box::new);
            encodes += 1;

            apply(app, Message::ImageEncoded { url, size, encoded });
        }

        frame = render_to_string(app, width, height);
    }

    Err("images kept asking to be re-encoded and never settled".into())
}

fn settled_frame(app: &mut App, width: u16, height: u16) -> TestResult<String> {
    Ok(settle(app, width, height)?.frame)
}

const TRACE: &str = "https://uploads.linear.app/trace.png";

fn trace_url() -> TestResult<ImageUrl> {
    ImageUrl::parse(TRACE).ok_or_else(|| "the trace url parses".into())
}

async fn deliver(app: &mut App, client: &FixtureClient, url: &ImageUrl) -> TestResult {
    app.workspace.begin_image(url, app.now);

    let bytes = client.image(url).await?;
    let decoded =
        linear_tui::tui::render::image::decode(&bytes).ok_or("the fixture png decodes")?;

    apply(
        app,
        Message::ImageLoaded {
            url: url.clone(),
            image: Box::new(decoded),
        },
    );

    Ok(())
}

fn expand_images(app: &mut App) {
    press_key(app, 't');
}

#[tokio::test]
async fn reactions_overlay_shows_current_and_add_sections() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    press_key(&mut app, '+');
    insta::assert_snapshot!(render_to_string(&mut app, 90, 22));

    Ok(())
}

async fn opened_detail_app(client: &FixtureClient) -> TestResult<App> {
    let mut app = open_home(client).await;
    press_key(&mut app, '\n');

    Ok(app)
}

async fn app_after(client: &FixtureClient, keys: &str) -> TestResult<App> {
    let mut app = open_home(client).await;

    for c in keys.chars() {
        let pressed = handle_key(&mut app, key_event(c));
        linear_tui::tui::run::settle(&mut app, client, pressed).await;
        settle_shown(&mut app, client).await;
    }

    Ok(app)
}

#[tokio::test]
async fn assigned_to_me_view() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 16));

    Ok(())
}

#[tokio::test]
async fn a_refreshing_session_still_shows_an_error_in_the_footer() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;
    app.session.begin_refresh(app.now);
    app.ui.status = Some(linear_tui::tui::status::Status::Error(
        "linear returned http 500".into(),
    ));

    let output = render_to_string(&mut app, 110, 16);

    assert!(
        output.contains("linear returned http 500"),
        "the error must not be masked by the refreshing banner"
    );
    assert!(!output.contains("Refreshing your session"));

    Ok(())
}

#[tokio::test]
async fn a_first_run_with_no_account_is_not_shown_as_connected() -> TestResult {
    let mut app = App::new();

    let output = render_to_string(&mut app, 84, 16);

    assert!(
        output.contains("Not connected"),
        "a first run with no account must not render as an authenticated session:\n{output}"
    );

    Ok(())
}

#[tokio::test]
async fn issue_detail() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn threaded_comments_and_timestamps() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    insta::assert_snapshot!(render_to_string(&mut app, 90, 46));

    Ok(())
}

#[tokio::test]
async fn comments_mode_scrolls_the_selected_comment_to_the_top() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    press_key(&mut app, 'm');

    insta::assert_snapshot!(render_to_string(&mut app, 90, 20));

    Ok(())
}

#[tokio::test]
async fn loading_placeholder() -> TestResult {
    let mut app = App::new();
    sign_in(&mut app);
    let key = app
        .workspace
        .feed_key(&app.here().show)
        .ok_or("no active feed")?;
    app.workspace
        .feeds
        .get_or_default(&key)
        .begin(&FeedRequest::Refresh);
    insta::assert_snapshot!(render_to_string(&mut app, 110, 10));

    Ok(())
}

#[tokio::test]
async fn help_overlay() -> TestResult {
    let mut app = App::new();
    sign_in(&mut app);
    press_key(&mut app, '?');
    insta::assert_snapshot!(render_to_string(&mut app, 84, 24));

    Ok(())
}

#[tokio::test]
async fn status_picker_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    edit(&mut app, 's');
    let states = client.workflow_states(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states,
        },
    );

    insta::assert_snapshot!(render_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn labels_overlay_lists_and_marks_selected() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    edit(&mut app, 'l');
    apply(
        &mut app,
        Message::LabelsFound {
            query: String::new(),
            labels: vec![
                Label {
                    id: LabelId::from_raw("lbl_oven"),
                    name: "oven".into(),
                    colour: Rgb::parse_hex("#eb5757"),
                },
                Label {
                    id: LabelId::from_raw("lbl_bug"),
                    name: "bug".into(),
                    colour: Rgb::parse_hex("#5e6ad2"),
                },
            ],
        },
    );

    insta::assert_snapshot!(render_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn assign_picker_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    app.workspace.session = Remote::ready(client.session().await?, app.now);

    edit(&mut app, 'a');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn assign_picker_search_results() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    app.workspace.session = Remote::ready(client.session().await?, app.now);

    edit(&mut app, 'a');
    for key in ['/', 'a'] {
        press_key(&mut app, key);
    }

    press_key(&mut app, '\n');

    let users = client.search_users("a").await?;

    apply(
        &mut app,
        Message::UsersFound {
            query: "a".into(),
            users,
        },
    );

    insta::assert_snapshot!(render_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn comment_editor_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    press_key(&mut app, 'c');
    let script = "Checked the damper.\nSpring tension looks off, ordering a replacement.";
    for c in script.chars() {
        let key = match c {
            '\n' => KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            _ => KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE),
        };
        handle_key(&mut app, key);
    }

    insta::assert_snapshot!(render_to_string(&mut app, 90, 22));

    Ok(())
}

#[tokio::test]
async fn mention_autocomplete_popup() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    press_key(&mut app, 'c');
    let members = client.team_members(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members,
        },
    );
    press_key(&mut app, '@');

    insta::assert_snapshot!(render_to_string(&mut app, 90, 24));

    Ok(())
}

#[tokio::test]
async fn go_prefix_overlay() -> TestResult {
    let mut app = App::new();
    sign_in(&mut app);
    press_key(&mut app, 'g');
    insta::assert_snapshot!(render_to_string(&mut app, 84, 16));

    Ok(())
}

#[tokio::test]
async fn local_find_bar() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;

    press_key(&mut app, '/');
    for c in "oven".chars() {
        press_key(&mut app, c);
    }

    insta::assert_snapshot!(render_to_string(&mut app, 100, 14));

    Ok(())
}

#[tokio::test]
async fn active_search_bar() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;

    for key in ['/', 'i', 'n', ' ', 'p'] {
        press_key(&mut app, key);
    }
    press_key(&mut app, '\n');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 14));

    Ok(())
}

#[tokio::test]
async fn confirm_dialog() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    edit(&mut app, 's');
    let states = client.workflow_states(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states,
        },
    );
    handle_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    press_key(&mut app, '\n');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn styled_assigned_view() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;
    insta::assert_snapshot!(render_styled_to_string(&mut app, 110, 16));

    Ok(())
}

#[tokio::test]
async fn styled_issue_detail() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    insta::assert_snapshot!(render_styled_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn styled_status_picker_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    edit(&mut app, 's');
    let states = client.workflow_states(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states,
        },
    );
    insta::assert_snapshot!(render_styled_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn styled_local_find_bar() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = open_home(&client).await;
    press_key(&mut app, '/');
    for c in "oven".chars() {
        press_key(&mut app, c);
    }
    insta::assert_snapshot!(render_styled_to_string(&mut app, 100, 14));

    Ok(())
}

#[tokio::test]
async fn styled_help_overlay() -> TestResult {
    let mut app = App::new();
    sign_in(&mut app);
    press_key(&mut app, '?');
    insta::assert_snapshot!(render_styled_to_string(&mut app, 84, 24));

    Ok(())
}

#[tokio::test]
async fn styled_comment_editor_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    press_key(&mut app, 'c');
    let members = client.team_members(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members,
        },
    );
    press_key(&mut app, '@');
    insta::assert_snapshot!(render_styled_to_string(&mut app, 90, 24));

    Ok(())
}

#[tokio::test]
async fn styled_reactions_overlay() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;
    press_key(&mut app, '+');
    insta::assert_snapshot!(render_styled_to_string(&mut app, 90, 22));

    Ok(())
}

#[tokio::test]
async fn styled_workspaces_overlay() -> TestResult {
    let mut app = App::new();
    sign_in(&mut app);
    press_key(&mut app, 'w');
    insta::assert_snapshot!(render_styled_to_string(&mut app, 84, 20));

    Ok(())
}

#[tokio::test]
async fn styled_mention_autocomplete_popup() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    press_key(&mut app, 'c');
    let members = client.team_members(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members,
        },
    );
    press_key(&mut app, '@');

    insta::assert_snapshot!(render_styled_to_string(&mut app, 90, 24));

    Ok(())
}

#[tokio::test]
async fn styled_confirm_dialog() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    edit(&mut app, 's');
    let states = client.workflow_states(&TeamId::from_raw("t_pizza")).await?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states,
        },
    );
    handle_key(&mut app, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    press_key(&mut app, '\n');

    insta::assert_snapshot!(render_styled_to_string(&mut app, 100, 20));

    Ok(())
}

#[tokio::test]
async fn only_label_chips_may_carry_raw_rgb() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "2T").await?;

    let frame = render_styled_to_string(&mut app, 110, 30);

    assert!(
        !frame.contains("Rgb("),
        "a surface with no label chips must carry no raw colour"
    );

    Ok(())
}

#[tokio::test]
async fn an_image_is_collapsed_to_one_row_by_default() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(
        "Before the shot\n\n![oven trace](https://uploads.linear.app/trace.png)\n\nAfter the shot"
            .into(),
    );
    app.workspace.set_detail(detail, app.now);

    insta::assert_snapshot!(render_to_string(&mut app, 90, 24));

    Ok(())
}

#[tokio::test]
async fn a_partly_visible_image_is_clipped_rather_than_hidden() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description =
        Some("Before the shot\n\n![oven trace](https://uploads.linear.app/trace.png)".into());
    app.workspace.set_detail(detail, app.now);

    expand_images(&mut app);

    let roomy = render_to_string(&mut app, 90, 24);
    let cramped = render_to_string(&mut app, 90, 15);

    assert!(
        roomy.contains("┌oven trace"),
        "the box is drawn when it fits"
    );
    assert!(
        cramped.contains("┌oven trace"),
        "a box with room for a few rows is clipped, not hidden"
    );

    Ok(())
}

#[tokio::test]
async fn a_sliver_of_an_image_still_renders() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description =
        Some("Before the shot\n\n![oven trace](https://uploads.linear.app/trace.png)".into());
    app.workspace.set_detail(detail, app.now);

    expand_images(&mut app);

    let frame = render_to_string(&mut app, 90, 16);

    assert!(
        frame.contains("┌oven trace"),
        "even a couple of rows renders rather than vanishing"
    );

    Ok(())
}

#[tokio::test]
async fn a_loaded_image_draws_pixels_into_the_reserved_box() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!("Before the shot\n\n![oven trace]({url})"));
    app.workspace.set_detail(detail, app.now);

    expand_images(&mut app);

    let placeholder = render_to_string(&mut app, 90, 24);
    assert!(
        placeholder.contains("┌oven trace"),
        "an unloaded image shows the reserved box"
    );

    deliver(&mut app, &client, &url).await?;

    let first = render_to_string(&mut app, 90, 24);

    assert!(
        first.contains("Loading image"),
        "the first frame after the bytes land shows the loader, got:\n{first}"
    );
    let drawn = settled_frame(&mut app, 90, 24)?;

    assert!(
        !drawn.contains("┌oven trace"),
        "a loaded image replaces the placeholder box"
    );
    assert!(
        drawn.contains('\u{2580}'),
        "halfblocks paint the reserved rows, got:\n{drawn}"
    );

    Ok(())
}

#[tokio::test]
async fn scrolling_past_an_image_does_not_re_encode_it() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!(
        "{}\n\n![oven trace]({url})\n\n{}",
        "filler ".repeat(40),
        "tail ".repeat(80)
    ));
    app.workspace.set_detail(detail, app.now);

    deliver(&mut app, &client, &url).await?;

    expand_images(&mut app);
    let first = settle(&mut app, 90, 20)?.encodes;

    assert_eq!(first, 1, "the first settled frame encodes once");

    let mut extra = 0;

    for _ in 0..12 {
        press_key(&mut app, 'j');
        extra += settle(&mut app, 90, 20)?.encodes;
    }

    assert_eq!(extra, 0, "clipping must not re-encode while scrolling");

    Ok(())
}

#[tokio::test]
async fn an_image_scrolled_half_off_the_top_still_encodes_once() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!(
        "{}\n\n![oven trace]({url})\n\n{}",
        "filler ".repeat(30),
        "tail ".repeat(120)
    ));
    app.workspace.set_detail(detail, app.now);

    deliver(&mut app, &client, &url).await?;

    expand_images(&mut app);
    let first = settle(&mut app, 90, 20)?.encodes;

    assert_eq!(first, 1, "the first settled frame encodes once");

    let mut extra = 0;

    for _ in 0..30 {
        press_key(&mut app, 'j');
        extra += settle(&mut app, 90, 20)?.encodes;
    }

    assert_eq!(
        extra, 0,
        "slicing must hold the encode stable while the image scrolls off the top"
    );

    Ok(())
}

#[tokio::test]
async fn a_pending_encode_is_requested_once_across_frames() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!("Before the shot\n\n![oven trace]({url})"));
    app.workspace.set_detail(detail, app.now);

    deliver(&mut app, &client, &url).await?;
    expand_images(&mut app);

    let requests =
        |app: &mut App| encode_requests(linear_tui::tui::images::after_render(app)).len();

    render_to_string(&mut app, 90, 24);
    assert_eq!(requests(&mut app), 1);
    assert_eq!(
        app.activity(),
        Some(Activity::Images),
        "the spinner ticks while the encode runs"
    );

    render_to_string(&mut app, 90, 24);
    assert_eq!(
        requests(&mut app),
        0,
        "a frame drawn while the encode is in flight must not queue another"
    );

    Ok(())
}

#[tokio::test]
async fn a_failed_encode_shows_an_error_and_stops_asking() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!("Before the shot\n\n![oven trace]({url})"));
    app.workspace.set_detail(detail, app.now);

    deliver(&mut app, &client, &url).await?;
    expand_images(&mut app);

    render_to_string(&mut app, 90, 24);
    let size = encode_requests(linear_tui::tui::images::after_render(&mut app))
        .first()
        .map(|job| job.request.size)
        .ok_or("an encode request")?;

    apply(
        &mut app,
        Message::ImageEncoded {
            url: url.clone(),
            size,
            encoded: Err(EncodeFailure::Unsupported),
        },
    );

    let frame = render_to_string(&mut app, 90, 24);

    assert!(
        frame.contains("Could not render this image"),
        "got:\n{frame}"
    );
    assert_eq!(
        app.activity(),
        None,
        "a failed encode must not spin forever"
    );
    assert!(
        linear_tui::tui::images::after_render(&mut app).is_empty(),
        "a failed size is not retried every frame"
    );

    Ok(())
}

#[tokio::test]
async fn an_image_shown_inline_and_in_the_gallery_keeps_both_encodings() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!("Before the shot\n\n![oven trace]({url})"));
    app.workspace.set_detail(detail, app.now);

    deliver(&mut app, &client, &url).await?;
    expand_images(&mut app);
    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('I'), KeyModifiers::SHIFT),
    );

    let first = settle(&mut app, 90, 24)?.encodes;

    assert_eq!(first, 2, "one encoding for the pane, one for the gallery");

    let mut extra = 0;

    for _ in 0..5 {
        extra += settle(&mut app, 90, 24)?.encodes;
    }

    assert_eq!(
        extra, 0,
        "two sizes on screen at once must not evict each other"
    );

    Ok(())
}

#[tokio::test]
async fn the_gallery_says_so_when_its_image_leaves_the_issue() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = opened_detail_app(&client).await?;

    let url = trace_url()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    let original = detail.description.clone();
    detail.description = Some(format!("Before the shot\n\n![oven trace]({url})"));
    app.workspace.set_detail(detail.clone(), app.now);

    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('I'), KeyModifiers::SHIFT),
    );

    detail.description = original;
    app.workspace.set_detail(detail, app.now);

    let frame = render_to_string(&mut app, 90, 24);

    assert!(
        frame.contains("Image not loaded"),
        "a pruned image must not spin forever, got:\n{frame}"
    );
    assert!(
        frame.contains("esc/q/I close"),
        "the close keys come from the keymap, got:\n{frame}"
    );

    Ok(())
}

fn key_event(c: char) -> KeyEvent {
    let code = match c {
        '\n' => KeyCode::Enter,
        '\t' => KeyCode::Tab,
        '\u{1b}' => KeyCode::Esc,
        _ => KeyCode::Char(c),
    };

    KeyEvent::new(code, KeyModifiers::NONE)
}

fn press_key(app: &mut App, c: char) {
    handle_key(app, key_event(c));
}

fn several_accounts() -> App {
    let mut app = App::new();
    app.now = clock();
    app.session.upsert_account(Account {
        workspace_key: "silph-co".into(),
        org_name: "Silph Co".into(),
        credential: Credential::EnvVar("SILPH_API_KEY".into()),
    });
    app.session.upsert_account(Account {
        workspace_key: "pallet-lab".into(),
        org_name: "Pallet Lab".into(),
        credential: Credential::OAuth(linear_tui::api::OAuthToken::new("token".into(), None, None)),
    });
    app.session.add_command_line_account(Account {
        workspace_key: "team-rocket".into(),
        org_name: "Team Rocket".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("silph-co"));

    app
}

fn reject(app: &mut App) {
    apply(
        app,
        Message::Failed {
            target: FailureTarget::Session,
            error: RequestError::Unauthorised(
                linear_tui::tui::problems::Report::new("Linear rejected the key in $SILPH_API_KEY")
                    .with_detail("HTTP 401\n\n{\n  \"errors\": [\n    {\n      \"message\": \"Authentication required, not authenticated\"\n    }\n  ]\n}"),
            ),
        },
    );
}

#[test]
fn workspaces_overlay_lists_saved_and_command_line_accounts() {
    let mut app = several_accounts();
    press_key(&mut app, 'w');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 22));
}

#[test]
fn workspaces_overlay_marks_an_open_workspace_removed_elsewhere() {
    let mut app = several_accounts();
    app.session.set_accounts(Vec::new());
    press_key(&mut app, 'w');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 22));

    press_key(&mut app, 'd');
    assert_eq!(
        app.ui.status,
        Some(linear_tui::tui::status::Status::AlreadyRemoved)
    );
}

#[test]
fn workspaces_overlay_marks_a_rejected_workspace() {
    let mut app = several_accounts();
    reject(&mut app);
    press_key(&mut app, 'w');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 22));
}

#[test]
fn workspaces_overlay_confirms_a_removal_inline() {
    let mut app = several_accounts();
    press_key(&mut app, 'w');
    press_key(&mut app, 'j');
    press_key(&mut app, 'd');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 22));
}

#[test]
fn a_rejected_workspace_shows_why_in_the_footer() {
    let mut app = several_accounts();
    reject(&mut app);

    insta::assert_snapshot!(render_to_string(&mut app, 100, 8));
}

#[test]
fn problems_overlay_shows_the_full_detail() {
    let mut app = several_accounts();
    reject(&mut app);
    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Teams,
            error: RequestError::Other("Couldn't reach Linear".into()),
        },
    );
    press_key(&mut app, '!');
    press_key(&mut app, 'j');

    insta::assert_snapshot!(render_to_string(&mut app, 100, 26));
}

#[test]
fn problems_overlay_when_nothing_went_wrong() {
    let mut app = several_accounts();
    press_key(&mut app, '!');

    insta::assert_snapshot!(render_to_string(&mut app, 80, 14));
}

#[test]
fn workspaces_overlay_shows_each_accounts_checked_status() {
    use linear_tui::tui::accounts::CheckOutcome;

    let mut app = several_accounts();
    app.session.upsert_account(Account {
        workspace_key: "missingno".into(),
        org_name: "MissingNo".into(),
        credential: Credential::PersonalKey("stale".into()),
    });
    press_key(&mut app, 'w');

    let outcomes = [
        (
            "team-rocket",
            Credential::PersonalKey("k".into()),
            CheckOutcome::Reachable,
        ),
        (
            "missingno",
            Credential::PersonalKey("stale".into()),
            CheckOutcome::Rejected,
        ),
        (
            "pallet-lab",
            Credential::OAuth(linear_tui::api::OAuthToken::new("token".into(), None, None)),
            CheckOutcome::Unreachable,
        ),
    ];

    for (key, credential, outcome) in outcomes {
        apply(
            &mut app,
            Message::AccountChecked {
                workspace_key: key.into(),
                credential,
                outcome,
            },
        );
    }

    insta::assert_snapshot!(render_to_string(&mut app, 100, 22));
}

#[tokio::test]
async fn wide_shows_ticket_and_conversation_side_by_side() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 160, 40));

    Ok(())
}

#[tokio::test]
async fn inbox_leads_with_the_comment_that_notified_you() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "3").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 40));

    Ok(())
}

#[tokio::test]
async fn the_way_back_is_written_on_the_panel() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "3\n").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 90, 30));

    Ok(())
}

#[tokio::test]
async fn a_filtered_tab_is_temporary() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "goassignee:nobody\n").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn the_open_picker_lists_what_matches() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "gokit").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 100, 26));

    Ok(())
}

#[tokio::test]
async fn the_open_picker_explains_a_bad_filter() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "gocolour:red").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 100, 26));

    Ok(())
}

#[tokio::test]
async fn the_setup_menu() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "T").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 100, 30));

    Ok(())
}

#[tokio::test]
async fn grouped_by_priority() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "vg").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn zoomed() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "z").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn the_queue() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "j 2").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 110, 26));

    Ok(())
}

#[tokio::test]
async fn searching_the_help() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "?queue").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 84, 24));

    Ok(())
}

#[tokio::test]
async fn short_and_narrow_shows_only_the_ticket() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "\n").await?;
    insta::assert_snapshot!(render_to_string(&mut app, 60, 20));

    Ok(())
}

#[tokio::test]
async fn styled_inbox() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "3").await?;
    insta::assert_snapshot!(render_styled_to_string(&mut app, 110, 30));

    Ok(())
}

#[tokio::test]
async fn styled_wide_conversation() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "m").await?;
    insta::assert_snapshot!(render_styled_to_string(&mut app, 160, 30));

    Ok(())
}

#[tokio::test]
async fn styled_setup_menu() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = app_after(&client, "T").await?;
    insta::assert_snapshot!(render_styled_to_string(&mut app, 100, 30));

    Ok(())
}

#[tokio::test]
async fn nothing_panics_at_any_size() -> TestResult {
    let client = FixtureClient::sample();
    let sizes = [
        (1, 1),
        (12, 3),
        (40, 12),
        (60, 20),
        (80, 24),
        (84, 50),
        (116, 40),
        (300, 90),
    ];

    for keys in [
        "", "3", "\n", "T", "go", "?", "?que", "mjjk", "]jz", "\nz", "3m", "w", "!", "\nc", "+",
        "g",
    ] {
        let mut app = app_after(&client, keys).await?;

        for (width, height) in sizes {
            render_to_string(&mut app, width, height);
        }
    }

    Ok(())
}

#[tokio::test]
async fn panels_stay_put_when_tabs_and_focus_change() -> TestResult {
    let client = FixtureClient::sample();
    let mut borders = Vec::new();

    for keys in ["", "]", "2", "3"] {
        let mut app = app_after(&client, keys).await?;
        let frame = render_to_string(&mut app, 160, 44);
        let rows: Vec<usize> = frame
            .lines()
            .enumerate()
            .filter(|(_, line)| line.starts_with('╭'))
            .map(|(row, _)| row)
            .collect();

        borders.push(rows);
    }

    assert!(
        borders.windows(2).all(|pair| pair.first() == pair.last()),
        "{borders:?}"
    );

    Ok(())
}

#[tokio::test]
async fn a_ticket_opened_from_another_floats_over_the_rest() -> TestResult {
    let client = FixtureClient::from_path("fixtures/dans-donuts.json")?;
    let mut app = app_after(&client, "jjmggj\n").await?;

    insta::assert_snapshot!(render_to_string(&mut app, 173, 18));

    Ok(())
}

#[tokio::test]
async fn text_in_the_floating_window_is_not_greyed_with_what_is_behind_it() -> TestResult {
    let client = FixtureClient::from_path("fixtures/dans-donuts.json")?;
    let mut app = app_after(&client, "jjmggj\n").await?;
    let frame = render_styled_to_string(&mut app, 173, 18);
    let greyed = |text: &str| {
        frame
            .lines()
            .find(|line| line.starts_with("    [") && line.contains(text))
            .map(|line| line.contains("DarkGray"))
    };

    assert_eq!(greyed("Crumb is heavier"), Some(false));
    assert_eq!(greyed("My cycle"), Some(true));

    Ok(())
}
