use crossterm::event::KeyEvent;

use super::{ReactionInput, Reactions};
use crate::api::{IssueId, Reaction, ReactionTarget};
use crate::tui::app::App;
use crate::tui::focus::{DetailView, Direction};
use crate::tui::message::{ApiCommand, Effect, Effects};
use crate::tui::overlay::{Input, InputPurpose, Overlay};
use crate::tui::status::Status;
use crate::tui::update::{Outcome, Report};

pub(crate) fn open_reactions(app: &mut App) -> Effects {
    let Some(detail) = app.open_detail() else {
        return Effects::default();
    };
    let detail_id = detail.id.clone();
    let Some(view) = app.focus().detail().map(|focus| focus.view) else {
        return Effects::default();
    };

    let selection = match view {
        DetailView::Comments { .. } => {
            let Some(selected) = app.comment_cursor() else {
                return Effects::default();
            };
            detail.threaded_comments().get(selected).map(|threaded| {
                (
                    ReactionTarget::Comment(threaded.comment.id.clone()),
                    threaded.comment.reactions.clone(),
                )
            })
        }
        DetailView::Reading { .. } => Some((
            ReactionTarget::Issue(detail.id.clone()),
            detail.reactions.clone(),
        )),
    };

    let Some((target, reactions)) = selection else {
        return Effects::default();
    };

    app.set_overlay(Overlay::Reactions(Reactions::new(
        detail_id, target, &reactions,
    )));

    Effects::default()
}

pub(crate) fn toggle_reaction(
    app: &App,
    issue_id: &IssueId,
    target: ReactionTarget,
    emoji: &str,
) -> Report {
    let Some(detail) = app.open_detail().filter(|detail| &detail.id == issue_id) else {
        return Report::status(Status::NeedHighlightedIssue);
    };
    let issue_id = issue_id.clone();

    let reactions: &[Reaction] = match &target {
        ReactionTarget::Issue(_) => &detail.reactions,
        ReactionTarget::Comment(comment_id) => detail
            .comments
            .iter()
            .find(|comment| &comment.id == comment_id)
            .map_or(&[], |comment| comment.reactions.as_slice()),
    };

    let mine = reactions
        .iter()
        .find(|reaction| reaction.mine && reaction.emoji == emoji);

    let command = match mine {
        Some(reaction) => Effect::Api(ApiCommand::DeleteReaction {
            issue_id,
            reaction_id: reaction.id.clone(),
        }),
        None => Effect::Api(ApiCommand::CreateReaction {
            issue_id,
            target,
            emoji: emoji.to_string(),
        }),
    };

    Effects::one(command).into()
}

pub(crate) fn apply_reactions(app: &mut App, mut reactions: Reactions, key: KeyEvent) -> Outcome {
    let Some(input) = ReactionInput::from_key(key) else {
        return Outcome::set(Overlay::Reactions(reactions));
    };

    match input {
        ReactionInput::Left => {
            reactions.move_horizontal(Direction::Prev);
            Outcome::set(Overlay::Reactions(reactions))
        }
        ReactionInput::Right => {
            reactions.move_horizontal(Direction::Next);
            Outcome::set(Overlay::Reactions(reactions))
        }
        ReactionInput::Up => {
            reactions.move_vertical(Direction::Prev);
            Outcome::set(Overlay::Reactions(reactions))
        }
        ReactionInput::Down => {
            reactions.move_vertical(Direction::Next);
            Outcome::set(Overlay::Reactions(reactions))
        }
        ReactionInput::Toggle => match reactions.selected_name().map(str::to_string) {
            Some(name) => {
                toggle_reaction(app, &reactions.issue_id, reactions.target, &name).into_dismiss()
            }
            None => Outcome::close(),
        },
        ReactionInput::Custom => Outcome::set(Overlay::Input(Input::new(
            InputPurpose::CustomReaction {
                issue_id: reactions.issue_id,
                target: reactions.target,
            },
            "React with an emoji",
        ))),
        ReactionInput::Cancel => Outcome::set_reporting(Overlay::None, Status::Cancelled),
    }
}
