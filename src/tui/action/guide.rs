use std::cell::OnceCell;

use super::{Action, PANEL_KEYS};
use crate::api::{IssueSummary, Order};
use crate::non_empty::NonEmpty;
use crate::tui::app::{App, WayBack};
use crate::tui::focus::{Direction, Face, Focus};
use crate::tui::images::{gallery_urls, toggle_targets};
use crate::tui::panels::{
    arrivals, order_of, unseen, Arrival, Branch, Finished, Limit, Listing, Row, Source,
};
use crate::tui::related::Relative;
use crate::tui::status::Status;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub keys: String,
    pub label: String,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Keys {
    One(Choice),
    Pair {
        label: &'static str,
        both: [Choice; 2],
    },
    Panels(NonEmpty<Choice>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    bound: Keys,
    in_footer: bool,
}

impl Entry {
    fn new(bound: Keys) -> Self {
        Self {
            bound,
            in_footer: false,
        }
    }

    pub fn keys(&self) -> String {
        match &self.bound {
            Keys::One(only) => only.keys.clone(),
            Keys::Pair {
                both: [first, second],
                ..
            } => format!("{} {}", first.keys, second.keys),
            Keys::Panels(_) => {
                let [first, .., last] = PANEL_KEYS;

                format!("{first}-{last}")
            }
        }
    }

    pub fn label(&self) -> &str {
        match &self.bound {
            Keys::One(only) => &only.label,
            Keys::Pair { label, .. } => label,
            Keys::Panels(_) => "the panel with that number",
        }
    }

    pub fn choices(&self) -> Vec<&Choice> {
        match &self.bound {
            Keys::One(only) => vec![only],
            Keys::Pair { both, .. } => both.iter().collect(),
            Keys::Panels(panels) => panels.iter().collect(),
        }
    }

    pub fn in_footer(&self) -> bool {
        self.in_footer
    }

    pub fn reads_like(&self, other: &Entry) -> bool {
        self.keys() == other.keys() && self.label() == other.label()
    }
}

pub struct Here {
    pub name: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Acts,
    NotYet(Status),
    Declines(Status),
    Silent,
    Unused,
}

impl Answer {
    fn is_listed(&self) -> bool {
        match self {
            Answer::Acts | Answer::NotYet(_) => true,
            Answer::Declines(_) | Answer::Silent | Answer::Unused => false,
        }
    }
}

fn acts_if(condition: bool, otherwise: Answer) -> Answer {
    if condition {
        Answer::Acts
    } else {
        otherwise
    }
}

fn prominent(entry: Option<Entry>) -> Option<Entry> {
    entry.map(|entry| Entry {
        in_footer: true,
        ..entry
    })
}

fn other_face(face: Face) -> &'static str {
    match face {
        Face::Ticket => "conversation",
        Face::Conversation => "ticket",
    }
}

struct Selection<'a> {
    listing: Listing<'a>,
    at: Option<usize>,
}

pub struct Guide<'a> {
    app: &'a App,
    selected: OnceCell<Selection<'a>>,
    arrivals: OnceCell<Vec<Arrival>>,
}

impl<'a> Guide<'a> {
    pub fn new(app: &'a App) -> Self {
        Self {
            app,
            selected: OnceCell::new(),
            arrivals: OnceCell::new(),
        }
    }

    fn selection(&self) -> &Selection<'a> {
        self.selected.get_or_init(|| {
            let listing = self.app.listing();
            let at = listing.locate(&self.app.workspace.panels, &self.app.here().show);

            Selection { listing, at }
        })
    }

    fn row(&self) -> Option<&Row<'a>> {
        let Selection { listing, at } = self.selection();

        listing.rows.get((*at)?)
    }

    fn issue(&self) -> Option<&'a IssueSummary> {
        match self.app.highlighted() {
            Some(relative) => relative.ticket(),
            None => self.app.held_issue().or_else(|| self.row()?.issue()),
        }
    }

    pub fn arrivals(&self) -> &[Arrival] {
        self.arrivals.get_or_init(|| arrivals(&self.app.workspace))
    }

    fn choice(&self, action: Action, label: impl Into<String>) -> Option<Choice> {
        if !self.answer(action).is_listed() {
            return None;
        }

        Some(Choice {
            keys: action.keys(self.app.focus())?,
            label: label.into(),
            action,
        })
    }

    pub fn entry(&self, action: Action, label: impl Into<String>) -> Option<Entry> {
        self.choice(action, label)
            .map(|only| Entry::new(Keys::One(only)))
    }

    fn pair(
        &self,
        label: &'static str,
        [first, second]: [(Action, &'static str); 2],
    ) -> Option<Entry> {
        let both = [
            self.choice(first.0, first.1)?,
            self.choice(second.0, second.1)?,
        ];

        Some(Entry::new(Keys::Pair { label, both }))
    }

    fn panels(&self) -> Option<Entry> {
        let panels = (0..self.app.workspace.panels.count())
            .filter_map(|panel| {
                self.choice(Action::JumpToPanel(panel), format!("panel {}", panel + 1))
            })
            .collect();

        NonEmpty::from_vec(panels).map(|panels| Entry::new(Keys::Panels(panels)))
    }

    fn queue_label(&self) -> &'static str {
        let queued = self
            .issue()
            .is_some_and(|issue| self.app.workspace.panels.memory().is_queued(&issue.id));

        if queued {
            "take off queue"
        } else {
            "queue"
        }
    }

    fn way_back(&self) -> Option<Entry> {
        let app = self.app;
        let label = match app.way_back()? {
            WayBack::StopFinding => "stop finding".into(),
            WayBack::PreviousTicket | WayBack::LeaveMain => {
                format!("back to {}", app.behind_name())
            }
            WayBack::Unzoom => "leave full screen".into(),
            WayBack::ClosePeek => "close it".into(),
        };

        self.entry(Action::Back, label)
    }

    pub fn here(&self) -> Here {
        match self.app.focus() {
            Focus::Main(face) => self.in_main(face),
            Focus::Related => self.in_related(),
            Focus::List => self.in_list(),
        }
    }

    fn in_main(&self, face: Face) -> Here {
        let app = self.app;
        let identifier = self
            .issue()
            .map_or_else(|| "This".to_string(), |issue| issue.identifier.clone());
        let talking = face == Face::Conversation && app.has_comments();
        let moves = if talking {
            self.pair(
                "next / previous comment",
                [
                    (Action::SelectNext, "next comment"),
                    (Action::SelectPrev, "previous comment"),
                ],
            )
        } else {
            self.pair(
                "scroll",
                [
                    (Action::SelectNext, "scroll down"),
                    (Action::SelectPrev, "scroll up"),
                ],
            )
        };
        let react = self.entry(Action::React, "react");
        let (early_react, late_react) = if talking {
            (prominent(react), None)
        } else {
            (None, react)
        };

        let entries = [
            prominent(self.way_back()),
            prominent(moves),
            prominent(self.entry(Action::Reply, "reply")),
            early_react,
            prominent(self.entry(Action::SwapFace, self.swap_label(face))),
            prominent(self.entry(Action::Comment, "comment")),
            self.entry(Action::ToggleQueued, self.queue_label()),
            self.entry(Action::EditComment, "edit your comment"),
            self.entry(Action::DeleteComment, "delete your comment"),
            self.entry(Action::Edit, "edit status, priority…"),
            late_react,
            self.entry(Action::Reload, "reload"),
            self.entry(Action::OpenInBrowser, "open in browser"),
            self.entry(Action::YankUrl, "copy link"),
            self.entry(Action::ToggleImages, "show / hide images"),
            self.entry(Action::ViewImage, "view images full size"),
        ];

        Here {
            name: match face {
                Face::Ticket => identifier,
                Face::Conversation => format!("{identifier} conversation"),
            },
            entries: entries.into_iter().flatten().collect(),
        }
    }

    fn swap_label(&self, face: Face) -> &'static str {
        if face == Face::Ticket && self.app.shows_only_related() {
            "related"
        } else {
            other_face(face)
        }
    }

    fn in_related(&self) -> Here {
        let target = self
            .app
            .highlighted()
            .map_or_else(|| "this".to_string(), Relative::name);
        let open = self
            .app
            .held_issue()
            .map_or("This", |issue| issue.identifier.as_str());
        let highlighted = self.app.highlighted();
        let enter = match highlighted {
            Some(folds @ (Relative::Pull(_) | Relative::Description(_))) => {
                if self.app.is_unfolded(folds) {
                    "hide"
                } else {
                    "show"
                }
            }
            Some(Relative::Ticket(_)) | None => "open",
        };
        let linked = highlighted.map_or_else(|| "this".to_string(), Relative::link_name);
        let links = [
            self.entry(Action::OpenInBrowser, format!("open {linked} in browser")),
            self.entry(Action::YankUrl, format!("copy link to {linked}")),
        ];
        let ([early_browser, early_copy], [browser, copy]) = match highlighted {
            Some(Relative::Pull(_) | Relative::Description(_)) => {
                (links.map(prominent), [None, None])
            }
            Some(Relative::Ticket(_)) | None => ([None, None], links),
        };
        let entries = [
            prominent(self.way_back()),
            prominent(self.pair(
                "move",
                [
                    (Action::SelectNext, "next"),
                    (Action::SelectPrev, "previous"),
                ],
            )),
            prominent(self.entry(Action::EnterMain, format!("{enter} {target}"))),
            early_browser,
            early_copy,
            prominent(self.entry(
                Action::ToggleQueued,
                format!("{} {target}", self.queue_label()),
            )),
            prominent(self.entry(Action::Edit, format!("edit {target}"))),
            prominent(self.entry(Action::SwapFace, other_face(Face::Conversation))),
            self.entry(Action::Comment, format!("comment on {target}")),
            browser,
            copy,
            self.entry(Action::Reload, "reload"),
        ];

        Here {
            name: format!("{open} related"),
            entries: entries.into_iter().flatten().collect(),
        }
    }

    fn in_list(&self) -> Here {
        let app = self.app;
        let close = self
            .way_back()
            .filter(|_| app.way_back() == Some(WayBack::ClosePeek));
        let (inbox_done, issue_done) = match self.row() {
            Some(Row::Notification { unread, .. }) => {
                let label = if *unread {
                    "done, next unread"
                } else {
                    "mark as unread"
                };

                (self.entry(Action::ToggleDone, label), None)
            }
            Some(Row::Issue(_)) => (
                None,
                self.entry(Action::ToggleDone, "mark its messages as read"),
            ),
            Some(Row::Heading { .. }) | None => (None, None),
        };
        let reorder = self.pair(
            "reorder",
            [
                (Action::QueueEarlier, "move up the queue"),
                (Action::QueueLater, "move down the queue"),
            ],
        );

        let entries = [
            prominent(self.entry(Action::KeepTab, "keep this tab")),
            prominent(close),
            prominent(self.entry(Action::EnterMain, "read")),
            prominent(inbox_done),
            prominent(reorder),
            self.entry(Action::ClearRecent, "clear all"),
            prominent(self.entry(Action::ToggleQueued, self.queue_label())),
            prominent(self.entry(Action::SwapFace, other_face(Face::Ticket))),
            prominent(self.entry(Action::Edit, "edit status, priority…")),
            self.entry(Action::Comment, "comment"),
            self.entry(Action::OpenInBrowser, "open in browser"),
            self.entry(Action::YankUrl, "copy link"),
            prominent(self.entry(Action::Fold, "fold")),
            prominent(self.entry(Action::Unfold, "unfold")),
            issue_done,
            self.entry(Action::ToggleClosed, "show / hide finished"),
            self.entry(Action::Display, "change grouping, sorting"),
            self.entry(Action::SeeAll, "mark all here as seen"),
            self.entry(Action::Reload, "reload"),
        ];

        Here {
            name: app.workspace.title_of(app.here()),
            entries: entries.into_iter().flatten().collect(),
        }
    }

    pub fn getting_around(&self) -> Vec<Entry> {
        [
            self.panels(),
            self.entry(Action::NextPanel, "next panel on the left"),
            self.pair(
                "previous / next tab",
                [
                    (Action::PrevTab, "previous tab"),
                    (Action::NextTab, "next tab"),
                ],
            ),
            self.entry(Action::EnterMain, "into the main panel")
                .filter(|_| self.app.focus() == Focus::List),
            self.way_back(),
            self.entry(Action::SwapFace, "flip ticket / conversation"),
            self.pair(
                "scroll it from the list",
                [
                    (Action::ScrollMainDown, "scroll the main panel down"),
                    (Action::ScrollMainUp, "scroll the main panel up"),
                ],
            ),
            self.entry(Action::GoToNew, "next new thing"),
            self.entry(Action::Open, "open any ticket or view"),
            self.entry(Action::BrowseRecent, "recently viewed"),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    pub fn anywhere(&self) -> Vec<Entry> {
        [
            self.entry(Action::ToggleZoom, "full screen on / off"),
            self.entry(Action::SetUp, "set up tabs and panels"),
            self.entry(Action::Find, "find here"),
            self.entry(Action::Search, "search every ticket"),
            self.entry(Action::Workspaces, "workspaces"),
            self.entry(Action::Problems, "problems"),
            self.entry(Action::Quit, "quit"),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn reorder(&self, direction: Direction) -> Answer {
        let app = self.app;

        if app.here().show != Source::Queue {
            return Answer::Unused;
        }

        let Selection { listing, at } = self.selection();

        match order_of(&app.workspace, app.here()) {
            Order::Listed if listing.selectable() < 2 => Answer::Unused,
            Order::Listed => {
                let step = |direction| match at {
                    Some(at) => listing.issues_to_swap(*at, direction).map(|_| ()),
                    None => Err(Limit::Queue),
                };
                let refusal = |limit| match limit {
                    Limit::Group => Status::AtGroupEdge(direction),
                    Limit::Queue => Status::AtQueueEdge(direction),
                };

                match step(direction) {
                    Ok(()) => Answer::Acts,
                    Err(limit) if step(direction.reversed()).is_ok() => {
                        Answer::NotYet(refusal(limit))
                    }
                    Err(limit) => Answer::Declines(refusal(limit)),
                }
            }
            order @ (Order::Priority(_) | Order::Title | Order::Updated(_)) => {
                Answer::Declines(Status::QueueSorted(order.sort_by()))
            }
        }
    }

    fn own_comment(&self) -> Answer {
        match self.app.selected_comment() {
            Some(comment) => acts_if(comment.is_mine, Answer::Declines(Status::NotYourComment)),
            None => Answer::Declines(Status::NoComments),
        }
    }

    pub fn answer(&self, action: Action) -> Answer {
        use Answer::{Acts, Declines, NotYet, Silent, Unused};

        let app = self.app;
        let source = &app.here().show;
        let panels = &app.workspace.panels;
        let has_issue = || self.issue().is_some();
        let branch = || match self.row() {
            Some(Row::Issue(row)) => row.branch,
            Some(Row::Heading { .. } | Row::Notification { .. }) | None => None,
        };

        match action {
            Action::Quit
            | Action::Help
            | Action::SelectNext
            | Action::SelectPrev
            | Action::HalfPageDown
            | Action::HalfPageUp
            | Action::JumpToTop
            | Action::JumpToBottom
            | Action::ToggleZoom
            | Action::GoPrefix
            | Action::Open
            | Action::SetUp
            | Action::Search
            | Action::Reload
            | Action::Workspaces
            | Action::Problems => Acts,
            Action::NextPanel | Action::PrevPanel => acts_if(panels.count() > 1, Unused),
            Action::JumpToPanel(panel) => {
                acts_if(panel < panels.count(), Declines(Status::NoPanel(panel + 1)))
            }
            Action::NextTab | Action::PrevTab => {
                acts_if(panels.tabs(panels.current()).len() > 1, Unused)
            }
            Action::EnterMain => acts_if(
                app.focus() == Focus::Related || (app.focus() == Focus::List && has_issue()),
                Unused,
            ),
            Action::ScrollMainDown | Action::ScrollMainUp
                if app.focus() != Focus::List || !has_issue() =>
            {
                Unused
            }
            Action::ScrollMainDown | Action::ScrollMainUp => {
                acts_if(app.shows_both(), Declines(Status::MainHidden))
            }
            Action::SwapFace => acts_if(has_issue() || app.focus() == Focus::Related, Unused),
            Action::Back => acts_if(app.way_back().is_some(), Silent),
            Action::KeepTab => acts_if(panels.is_peeking(), Unused),
            Action::GoToNew => acts_if(!self.arrivals().is_empty(), NotYet(Status::NothingNew)),
            Action::SeeAll if source.is_feed_of_issues() => acts_if(
                unseen(&app.workspace, source) > 0,
                NotYet(Status::NothingNew),
            ),
            Action::SeeAll => Unused,
            Action::ToggleDone => match self.row() {
                Some(Row::Notification { .. }) => Acts,
                Some(Row::Issue(row)) => acts_if(
                    app.workspace.is_unread(&row.issue.id),
                    Declines(Status::NothingUnread),
                ),
                Some(Row::Heading { .. }) | None => Declines(Status::NeedHighlightedIssue),
            },
            Action::QueueEarlier => self.reorder(Direction::Prev),
            Action::QueueLater => self.reorder(Direction::Next),
            Action::Fold => acts_if(matches!(branch(), Some(Branch { open: true, .. })), Unused),
            Action::Unfold => acts_if(matches!(branch(), Some(Branch { open: false, .. })), Unused),
            Action::ToggleClosed => match self.selection().listing.finished {
                Finished::Always | Finished::Hidden(0) => Unused,
                Finished::Shown | Finished::Hidden(_) => Acts,
            },
            Action::Display | Action::CycleGroup | Action::CycleSort => match source {
                Source::Inbox | Source::Queue | Source::Tree(_) => Unused,
                Source::Recent | Source::View(_) | Source::Search(_) | Source::Filter(_) => Acts,
            },
            Action::Find => {
                let has_text = match app.focus() {
                    Focus::List => !self.selection().listing.rows.is_empty(),
                    Focus::Main(_) | Focus::Related => !app.focused_row_texts().is_empty(),
                };

                acts_if(has_text, Declines(Status::NothingToSearch))
            }
            Action::FindNext | Action::FindPrev => match app.ui.find_query.as_deref() {
                Some(query) => acts_if(!app.focused_matches(query).is_empty(), Silent),
                None => Declines(Status::NoActiveSearch),
            },
            Action::BrowseRecent => acts_if(!app.workspace.recently_viewed.is_empty(), Unused),
            Action::ClearRecent => acts_if(
                *source == Source::Recent && !app.workspace.recently_viewed.is_empty(),
                Unused,
            ),
            Action::OpenInBrowser | Action::YankUrl => acts_if(
                app.target_url().is_some(),
                Declines(Status::NeedHighlightedIssue),
            ),
            Action::ToggleQueued
            | Action::Edit
            | Action::SetStatus
            | Action::Assign
            | Action::SetPriority
            | Action::SetLabels
            | Action::Comment => acts_if(
                has_issue(),
                Declines(match app.highlighted() {
                    Some(Relative::Pull(_) | Relative::Description(_)) => Status::NotATicket,
                    Some(Relative::Ticket(_)) | None => Status::NeedHighlightedIssue,
                }),
            ),
            Action::Reply => acts_if(
                app.selected_comment().is_some(),
                Declines(Status::NoComments),
            ),
            Action::EditComment | Action::DeleteComment => self.own_comment(),
            Action::React => acts_if(
                app.open_detail().is_some()
                    && app.focus() != Focus::Related
                    && (app.focus() != Focus::Main(Face::Conversation)
                        || app.selected_comment().is_some()),
                Unused,
            ),
            Action::ViewImage => acts_if(!gallery_urls(app).is_empty(), Declines(Status::NoImages)),
            Action::ToggleImages => {
                acts_if(!toggle_targets(app).is_empty(), Declines(Status::NoImages))
            }
        }
    }
}
