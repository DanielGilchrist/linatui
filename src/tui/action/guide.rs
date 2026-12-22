use super::Action;
use crate::tui::app::App;
use crate::tui::focus::{Face, Focus};
use crate::tui::panels::{Branch, Row, Source};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub keys: &'static str,
    pub label: String,
    pub action: Action,
    pub in_footer: bool,
}

pub struct Here {
    pub name: String,
    pub entries: Vec<Entry>,
}

fn entry(keys: &'static str, label: impl Into<String>, action: Action) -> Entry {
    Entry {
        keys,
        label: label.into(),
        action,
        in_footer: false,
    }
}

fn prominent(keys: &'static str, label: impl Into<String>, action: Action) -> Entry {
    Entry {
        in_footer: true,
        ..entry(keys, label, action)
    }
}

fn other_face(face: Face) -> &'static str {
    match face {
        Face::Ticket => "conversation",
        Face::Conversation => "ticket",
    }
}

fn queue_label(app: &App) -> &'static str {
    let queued = app
        .selected_issue()
        .is_some_and(|issue| app.workspace.panels.memory().is_queued(&issue.id));

    if queued {
        "take off queue"
    } else {
        "queue"
    }
}

pub fn here(app: &App) -> Here {
    match app.focus() {
        Focus::Main(face) => in_main(app, face),
        Focus::List => in_list(app),
    }
}

fn in_main(app: &App, face: Face) -> Here {
    let list = app.workspace.title_of(app.here());
    let identifier = app
        .selected_issue()
        .map_or_else(|| "This".to_string(), |issue| issue.identifier.clone());
    let talking = face == Face::Conversation && app.has_comments();
    let mut entries = vec![prominent("esc", format!("back to {list}"), Action::Back)];

    if talking {
        entries.extend([
            prominent("j k", "next / previous comment", Action::SelectNext),
            prominent("r", "reply", Action::Reply),
            prominent("+", "react", Action::React),
        ]);
    } else {
        entries.push(prominent("j k", "scroll", Action::SelectNext));
    }

    entries.extend([
        prominent("m", other_face(face), Action::SwapFace),
        prominent("c", "comment", Action::Comment),
        entry("space", queue_label(app), Action::ToggleQueued),
    ]);

    if talking {
        entries.extend([
            entry("e", "edit your comment", Action::EditComment),
            entry("d", "delete your comment", Action::DeleteComment),
        ]);
    } else {
        entries.push(entry("e", "edit status, priority…", Action::Edit));
    }

    if face == Face::Ticket {
        entries.push(entry("+", "react", Action::React));
        entries.push(entry("r", "reload", Action::Reload));
    }

    entries.extend([
        entry("o", "open in browser", Action::OpenInBrowser),
        entry("y", "copy link", Action::YankUrl),
        entry("t", "show / hide images", Action::ToggleImages),
        entry("I", "view images full size", Action::ViewImage),
    ]);

    Here {
        name: match face {
            Face::Ticket => identifier,
            Face::Conversation => format!("{identifier} conversation"),
        },
        entries,
    }
}

fn in_list(app: &App) -> Here {
    let source = &app.here().show;
    let mut entries = Vec::new();

    if app.workspace.panels.is_peeking() {
        entries.extend([
            prominent("p", "keep this tab", Action::KeepTab),
            prominent("esc", "close it", Action::Back),
        ]);
    }

    if app.selected_issue().is_some() {
        entries.push(prominent("enter", "read", Action::EnterMain));
    }

    match source {
        Source::Inbox => {
            entries.push(prominent("u", "done, next unread", Action::ToggleDone));
        }
        Source::Queue => entries.push(prominent("< >", "reorder", Action::QueueLater)),
        Source::Recent => entries.push(entry("x", "clear all", Action::ClearRecent)),
        _ => {}
    }

    if app.selected_issue().is_some() {
        entries.extend([
            prominent("space", queue_label(app), Action::ToggleQueued),
            prominent("m", other_face(app.front()), Action::SwapFace),
            prominent("e", "edit status, priority…", Action::Edit),
            entry("c", "comment", Action::Comment),
            entry("o", "open in browser", Action::OpenInBrowser),
            entry("y", "copy link", Action::YankUrl),
        ]);
    }

    match app.selected_row() {
        Some(Row::Issue(row)) => {
            match row.branch {
                Some(Branch { open: true, .. }) => {
                    entries.push(prominent("-", "fold", Action::Fold));
                }
                Some(Branch { open: false, .. }) => {
                    entries.push(prominent("=", "unfold", Action::Unfold));
                }
                None => {}
            }

            if app.workspace.is_unread(&row.issue.id) {
                entries.push(entry("u", "mark its messages as read", Action::ToggleDone));
            }
        }
        Some(Row::Heading { .. } | Row::Notification { .. }) | None => {}
    }

    if app.listing().hidden > 0 || app.workspace.panels.shows_closed(source) {
        entries.push(entry(".", "show / hide finished", Action::ToggleClosed));
    }

    if can_arrange(source) {
        entries.push(entry("v", "change grouping, sorting", Action::Display));
    }

    if source.is_feed_of_issues() {
        entries.push(entry("U", "mark all here as seen", Action::SeeAll));
    }

    entries.push(entry("r", "reload", Action::Reload));

    Here {
        name: app.workspace.title_of(app.here()),
        entries,
    }
}

fn can_arrange(source: &Source) -> bool {
    !matches!(source, Source::Inbox | Source::Queue | Source::Tree(_))
}

pub fn getting_around() -> Vec<Entry> {
    vec![
        entry(
            "1 2 3",
            "the panel with that number",
            Action::JumpToPanel(0),
        ),
        entry("tab", "next panel on the left", Action::NextPanel),
        entry("[ ]", "previous / next tab", Action::NextTab),
        entry("enter", "into the main panel", Action::EnterMain),
        entry("esc", "back to the list", Action::Back),
        entry("m", "flip ticket / conversation", Action::SwapFace),
        entry("J K", "scroll it from the list", Action::ScrollMainDown),
        entry("a", "next new thing", Action::GoToNew),
        entry("go", "open any ticket or view", Action::Open),
        entry("ctrl-o", "recently viewed", Action::BrowseRecent),
    ]
}

pub fn anywhere() -> Vec<Entry> {
    vec![
        entry("z", "full screen on / off", Action::ToggleZoom),
        entry("T", "set up tabs and panels", Action::SetUp),
        entry("/", "find here", Action::Find),
        entry("gs", "search every ticket", Action::Search),
        entry("w", "workspaces", Action::Workspaces),
        entry("!", "problems", Action::Problems),
        entry("q", "quit", Action::Quit),
    ]
}

pub fn applies(app: &App, action: Action) -> bool {
    let source = &app.here().show;
    let branch = || match app.selected_row() {
        Some(Row::Issue(row)) => row.branch,
        _ => None,
    };

    match action {
        Action::Fold => branch().is_some_and(|branch| branch.open),
        Action::Unfold => branch().is_some_and(|branch| !branch.open),
        Action::QueueEarlier | Action::QueueLater => *source == Source::Queue,
        Action::ClearRecent => *source == Source::Recent,
        Action::KeepTab => app.workspace.panels.is_peeking(),
        Action::Display => can_arrange(source),
        Action::ToggleClosed => *source != Source::Inbox,
        _ => true,
    }
}
