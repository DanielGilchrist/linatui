use crossterm::event::KeyEvent;
use ratatui::layout::Size;

use super::{ImageInput, ImageView};
use crate::api::{ImageUrl, PullRequest};
use crate::tui::app::App;
use crate::tui::focus::Direction;
use crate::tui::message::{Commands, Effect, Effects, ImageCommand, ImageFailure};
use crate::tui::overlay::Overlay;
use crate::tui::related::Relative;
use crate::tui::render::image::{EncodeFailure, Encoded};
use crate::tui::update::Outcome;

pub(crate) fn toggle_images(app: &mut App) -> Effects {
    let urls = toggle_targets(app);

    if !app.workspace.toggle_images(&urls) {
        return Effects::default();
    }

    urls.into_iter()
        .filter(|url| app.workspace.begin_image(url, app.now))
        .map(|url| Effect::Image(ImageCommand::Fetch { url }))
        .collect()
}

pub(crate) fn open_image_view(app: &mut App) -> Effects {
    let urls = gallery_urls(app);

    match ImageView::open(urls) {
        Some(view) => {
            let effects = access_view_image(app, &view);
            app.set_overlay(Overlay::Image(view));

            effects
        }
        None => Effects::default(),
    }
}

pub(crate) fn access_view_image(app: &mut App, view: &ImageView) -> Effects {
    let url = view.url();

    Effects::when(
        app.workspace.begin_image(url, app.now),
        Effect::Image(ImageCommand::Fetch { url: url.clone() }),
    )
}

fn selected_comment_urls(app: &App, index: usize) -> Vec<ImageUrl> {
    urls_of(
        app.workspace
            .detail_markdown()
            .comment_bodies
            .get(index)
            .into_iter(),
    )
}

fn highlighted_pull(app: &App) -> Option<&PullRequest> {
    match app.highlighted()? {
        Relative::Pull(pull) | Relative::Description(pull) => Some(pull),
        Relative::Ticket(_) => None,
    }
}

fn pull_urls(app: &App, pull: &PullRequest) -> Vec<ImageUrl> {
    urls_of(
        app.workspace
            .description_of(pull)
            .map(|loaded| &loaded.description)
            .into_iter(),
    )
}

pub(crate) fn toggle_targets(app: &App) -> Vec<ImageUrl> {
    if let Some(pull) = highlighted_pull(app) {
        return if app.is_unfolded(Relative::Description(pull)) {
            pull_urls(app, pull)
        } else {
            Vec::new()
        };
    }

    match app.comment_cursor() {
        Some(index) => selected_comment_urls(app, index),
        None => urls_of(std::iter::once(
            &app.workspace.detail_markdown().description,
        )),
    }
}

pub(crate) fn gallery_urls(app: &App) -> Vec<ImageUrl> {
    if let Some(pull) = highlighted_pull(app) {
        return pull_urls(app, pull);
    }

    let rendered = app.workspace.detail_markdown();

    match app.comment_cursor() {
        Some(index) => selected_comment_urls(app, index),
        None => {
            urls_of(std::iter::once(&rendered.description).chain(rendered.comment_bodies.iter()))
        }
    }
}

fn urls_of<'a>(bodies: impl Iterator<Item = &'a crate::tui::markdown::Rendered>) -> Vec<ImageUrl> {
    let mut urls: Vec<ImageUrl> = Vec::new();

    for body in bodies {
        for image in &body.images {
            if !urls.contains(&image.url) {
                urls.push(image.url.clone());
            }
        }
    }

    urls
}

pub(crate) fn apply_image(app: &mut App, mut view: ImageView, key: KeyEvent) -> Outcome {
    let stepped = match ImageInput::from_key(key) {
        Some(ImageInput::Next) => {
            view.step(Direction::Next);
            true
        }
        Some(ImageInput::Prev) => {
            view.step(Direction::Prev);
            true
        }
        Some(ImageInput::Close) => return Outcome::close(),
        None => false,
    };

    if !stepped {
        return Outcome::set(Overlay::Image(view));
    }

    let commands = access_view_image(app, &view);

    Outcome::with(Overlay::Image(view), commands)
}

pub fn after_render(app: &mut App) -> Commands {
    let drawn = std::mem::take(&mut app.ui.drawn.images);

    drawn
        .into_iter()
        .filter_map(|drawn| app.workspace.claim_encode(&drawn))
        .map(|request| Effect::Image(ImageCommand::Encode(request)))
        .collect::<Effects>()
        .into()
}

pub fn commit_loaded(app: &mut App, url: &ImageUrl, image: ::image::DynamicImage) {
    let loaded = crate::tui::render::image::load(image);
    app.workspace.set_image(url, loaded, app.now);
}

pub fn commit_failed(app: &mut App, url: &ImageUrl, reason: &ImageFailure) {
    app.workspace.fail_image(url, reason.to_string());
}

pub fn commit_encoded(
    app: &mut App,
    url: &ImageUrl,
    size: Size,
    encoded: Result<Encoded, EncodeFailure>,
) {
    app.workspace.settle_encode(url, size, encoded);
}
