use crossterm::event::{KeyCode, KeyEvent};

use super::{is_editor_submit, Compose, ComposeRecovery, Editor, EditorInput};
use crate::api::{Comment, IssueId, TeamId};
use crate::tui::app::App;
use crate::tui::cache::Remote;
use crate::tui::focus::Direction;
use crate::tui::issue_edit::access_members;
use crate::tui::message::{ApiCommand, Effect, Effects};
use crate::tui::overlay::{Confirm, Overlay};
use crate::tui::status::Status;
use crate::tui::update::input::is_plain;
use crate::tui::update::Outcome;

fn picked<T>(app: &App, read: impl FnOnce(&Comment) -> T) -> Option<(IssueId, TeamId, T)> {
    let detail = app.open_detail()?;
    let comment = app.selected_comment()?;

    Some((detail.id.clone(), detail.team_id.clone(), read(comment)))
}

pub(crate) fn open_reply_editor(app: &mut App) -> Effects {
    let Some((issue_id, team_id, parent_id)) = picked(app, Comment::reply_parent) else {
        return Effects::default();
    };

    open_editor(app, issue_id, Compose::Reply { parent_id }, team_id, None)
}

pub(crate) fn open_edit_editor(app: &mut App) -> Effects {
    let own = picked(app, |comment| (comment.id.clone(), comment.body.clone()));
    let Some((issue_id, team_id, (comment_id, body))) = own else {
        return Effects::default();
    };

    open_editor(
        app,
        issue_id,
        Compose::Edit { comment_id },
        team_id,
        Some(&body),
    )
}

pub(crate) fn open_delete_comment(app: &mut App) {
    let Some((issue_id, _, comment_id)) = picked(app, |comment| comment.id.clone()) else {
        return;
    };

    app.set_overlay(Overlay::Confirm(Confirm {
        message: "Delete this comment?".into(),
        command: Effect::Api(ApiCommand::DeleteComment {
            issue_id,
            comment_id,
        }),
    }));
}

pub(crate) fn open_comment_input(app: &mut App) -> Effects {
    let Some(target) = app.action_target() else {
        return Effects::default();
    };

    open_editor(app, target.id, Compose::Comment, target.team_id, None)
}

pub(crate) fn place_editor(
    app: &mut App,
    issue_id: IssueId,
    compose: Compose,
    team_id: &TeamId,
    seed: Option<&str>,
) {
    let mut editor = match seed {
        Some(body) => Editor::seeded(issue_id, team_id.clone(), compose, body),
        None => Editor::new(issue_id, team_id.clone(), compose),
    };
    editor.set_members(
        app.workspace
            .members
            .get(team_id)
            .and_then(Remote::value)
            .cloned()
            .unwrap_or_default(),
    );
    app.set_overlay(Overlay::Editor(editor));
}

pub(crate) fn open_editor(
    app: &mut App,
    issue_id: IssueId,
    compose: Compose,
    team_id: TeamId,
    seed: Option<&str>,
) -> Effects {
    place_editor(app, issue_id, compose, &team_id, seed);

    access_members(app, &team_id)
}

pub(crate) fn apply_editor(editor: Editor, key: KeyEvent) -> Outcome {
    if is_editor_submit(key) {
        return submit_editor(editor);
    }

    if editor.mention().is_some() {
        apply_mention(editor, key)
    } else {
        edit(editor, key)
    }
}

pub(crate) fn edit(mut editor: Editor, key: KeyEvent) -> Outcome {
    match EditorInput::from_key(key) {
        Some(EditorInput::Cancel) => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        Some(EditorInput::Newline) => {
            editor.newline();
            Outcome::set(Overlay::Editor(editor))
        }
        Some(EditorInput::Erase) => {
            editor.backspace();
            Outcome::set(Overlay::Editor(editor))
        }
        Some(EditorInput::MoveLeft) => {
            editor.move_left();
            Outcome::set(Overlay::Editor(editor))
        }
        Some(EditorInput::MoveRight) => {
            editor.move_right();
            Outcome::set(Overlay::Editor(editor))
        }
        Some(EditorInput::MoveUp) => {
            editor.move_up();
            Outcome::set(Overlay::Editor(editor))
        }
        Some(EditorInput::MoveDown) => {
            editor.move_down();
            Outcome::set(Overlay::Editor(editor))
        }
        None => match key.code {
            KeyCode::Char('@') if is_plain(key) && editor.at_word_boundary() => {
                editor.open_mention();
                Outcome::set(Overlay::Editor(editor))
            }
            KeyCode::Char(c) if is_plain(key) => {
                editor.insert_char(c);
                Outcome::set(Overlay::Editor(editor))
            }
            _ => Outcome::set(Overlay::Editor(editor)),
        },
    }
}

pub(crate) fn apply_mention(mut editor: Editor, key: KeyEvent) -> Outcome {
    match key.code {
        KeyCode::Up => editor.mention_move(Direction::Prev),
        KeyCode::Down => editor.mention_move(Direction::Next),
        KeyCode::Enter => editor.accept_mention(),
        KeyCode::Esc | KeyCode::Left | KeyCode::Right => editor.close_mention(),
        KeyCode::Backspace => editor.mention_backspace(),
        KeyCode::Char(c) if is_plain(key) => editor.mention_type(c),
        _ => {}
    }

    Outcome::set(Overlay::Editor(editor))
}

pub(crate) fn submit_editor(editor: Editor) -> Outcome {
    if editor.is_empty() {
        return Outcome::close();
    }

    let body = editor.text();
    let issue_id = editor.issue_id;
    let team_id = editor.target_team;

    let (command, status) = match editor.compose {
        Compose::Comment => (
            Effect::Api(ApiCommand::CreateComment {
                issue_id,
                team_id,
                body,
                parent_id: None,
            }),
            Status::PostingComment,
        ),
        Compose::Reply { parent_id } => (
            Effect::Api(ApiCommand::CreateComment {
                issue_id,
                team_id,
                body,
                parent_id: Some(parent_id),
            }),
            Status::PostingComment,
        ),
        Compose::Edit { comment_id } => (
            Effect::Api(ApiCommand::UpdateComment {
                issue_id,
                team_id,
                comment_id,
                body,
            }),
            Status::SavingComment,
        ),
    };

    Outcome::dismiss_reporting(command, status)
}

pub(crate) fn recoverable(app: &App, recovery: ComposeRecovery) -> Option<ComposeRecovery> {
    matches!(app.overlay(), Overlay::None).then_some(recovery)
}

pub(crate) fn recover_compose(app: &mut App, recovery: ComposeRecovery) -> Effects {
    let Some(recovery) = recoverable(app, recovery) else {
        return Effects::default();
    };

    let ComposeRecovery {
        issue_id,
        team_id,
        compose,
        body,
    } = recovery;

    open_editor(app, issue_id, compose, team_id, Some(&body))
}

pub(crate) fn reopen_compose_cached(app: &mut App, recovery: ComposeRecovery) {
    let Some(recovery) = recoverable(app, recovery) else {
        return;
    };

    let ComposeRecovery {
        issue_id,
        team_id,
        compose,
        body,
    } = recovery;

    place_editor(app, issue_id, compose, &team_id, Some(&body));
}
