use crate::api::display_title;
use std::num::NonZeroU16;

use ratatui::{
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    Frame,
};

use super::super::format::{column, fit, width};
use super::super::page::{Page, Sizing};
use super::super::theme::{self, Emphasis};
use super::super::widgets::reaction_chips;
use super::super::Pane;
use super::padded_block;
use crate::api::{
    CommentId, IssueDetail, IssueSummary, NotificationItem, PullRequest, PullRequestState,
    SubIssue, ThreadedComment, User,
};
use crate::tui::app::App;
use crate::tui::cache::CacheStatus;
use crate::tui::focus::{Face, Focus};
use crate::tui::markdown::Rendered;
use crate::tui::panels::Source;

const SIDE_BY_SIDE: u16 = 116;
const READABLE: usize = 110;
const BAR_ROOM: usize = 60;

struct Subject<'a> {
    issue: Option<&'a IssueSummary>,
    note: Option<&'a NotificationItem>,
    detail: Option<&'a IssueDetail>,
    status: CacheStatus,
}

impl<'a> Subject<'a> {
    fn of(app: &'a App) -> Self {
        Self {
            issue: app.selected_issue(),
            note: app.selected_notification(),
            detail: app.open_detail(),
            status: app.workspace.detail().status(),
        }
    }

    fn comments(&self) -> usize {
        self.detail.map_or(0, |detail| detail.comments.len())
    }

    fn waiting(&self) -> bool {
        self.issue.is_some()
            && self.detail.is_none()
            && !matches!(self.status, CacheStatus::Failed(_))
    }

    fn fills_two_panes(&self) -> bool {
        self.note.is_some()
            || self.waiting()
            || self.detail.is_some_and(|detail| {
                !detail.comments.is_empty()
                    || !detail.children.is_empty()
                    || !detail.pull_requests.is_empty()
            })
    }

    fn title(&self, app: &App) -> String {
        match (self.issue, self.note) {
            (Some(issue), _) => issue.identifier.clone(),
            (None, Some(_)) => "Message".into(),
            (None, None) => app.workspace.title_of(app.here()),
        }
    }

    fn conversation_title(&self, app: &App, split: bool) -> String {
        if self.issue.is_none() {
            self.title(app)
        } else if self.waiting() {
            "Conversation".into()
        } else if self.comments() > 0 || !split || self.note.is_some() {
            format!("Conversation {}", self.comments())
        } else {
            "Related".into()
        }
    }
}

pub fn render(app: &mut App, frame: &mut Frame, area: Rect) {
    let subject = Subject::of(app);
    let split = area.width >= SIDE_BY_SIDE && subject.fills_two_panes();
    let panes: Vec<(Face, Rect)> = if split {
        let [ticket, conversation] =
            Layout::horizontal([Constraint::Percentage(56), Constraint::Percentage(44)])
                .areas(area);

        vec![(Face::Ticket, ticket), (Face::Conversation, conversation)]
    } else {
        vec![(app.facing(), area)]
    };

    let titles = Titles {
        ticket: subject.title(app),
        conversation: subject.conversation_title(app, split),
    };

    let pages: Vec<(Face, Rect, Page)> = panes
        .into_iter()
        .map(|(face, rect)| {
            let wide = usize::from(rect.width.saturating_sub(4)).min(READABLE);
            let max_rows =
                NonZeroU16::new(rect.height.saturating_sub(3)).unwrap_or(NonZeroU16::MIN);
            let writer = Writer {
                app,
                subject: &subject,
                split,
                sizing: Sizing {
                    max_rows,
                    images: app.workspace.images(),
                    expanded: app.workspace.expanded_images(),
                },
            };

            let page = match face {
                Face::Ticket => writer.ticket(wide),
                Face::Conversation => writer.conversation(wide),
            };

            (face, rect, page)
        })
        .collect();

    for (face, rect, page) in pages {
        measure(app, face, rect, &page);
        draw_pane(app, frame, face, rect, &page, split, &titles);
    }
}

fn measure(app: &mut App, face: Face, rect: Rect, page: &Page) {
    let rows = usize::from(rect.height.saturating_sub(2));
    let pane = Pane {
        rows,
        scroll_max: page.lines.len().saturating_sub(rows),
    };

    match face {
        Face::Ticket => {
            app.ui.drawn.ticket = pane;
            app.ui.drawn.ticket_text = page.texts();
        }
        Face::Conversation => {
            app.ui.drawn.conversation = pane;
            app.ui.drawn.comments = page.comments.clone();

            if std::mem::take(&mut app.ui.reading.reveal_comment) {
                reveal_comment(app, rows);
            }

            app.ui.reading.conversation = app.ui.reading.conversation.min(pane.scroll_max);
        }
    }
}

fn reveal_comment(app: &mut App, rows: usize) {
    let Some(&(from, to)) = app
        .focused_selection()
        .and_then(|at| app.ui.drawn.comments.get(at))
    else {
        return;
    };
    let top = app.ui.reading.conversation;

    if to > top + rows {
        app.ui.reading.conversation = from.min(to.saturating_sub(rows));
    } else if from < top {
        app.ui.reading.conversation = from.max(to.saturating_sub(rows));
    }
}

struct Titles {
    ticket: String,
    conversation: String,
}

impl Titles {
    fn of(&self, face: Face) -> &str {
        match face {
            Face::Ticket => &self.ticket,
            Face::Conversation => &self.conversation,
        }
    }
}

fn pane_title(
    app: &App,
    face: Face,
    split: bool,
    titles: &Titles,
    reachable: bool,
) -> Line<'static> {
    let shown = if split || !reachable {
        vec![face]
    } else {
        vec![Face::Ticket, Face::Conversation]
    };
    let mut spans = Vec::new();

    for name in shown {
        if !spans.is_empty() {
            spans.push(Span::styled(" │ ", theme::dim()));
        }

        let way_in = match app.focus() {
            _ if !reachable => None,
            Focus::Main(open) if open == name => None,
            Focus::Main(_) => Some("m "),
            Focus::List if name == app.front() => Some("enter "),
            Focus::List => Some("m "),
        };
        let style = if app.focus() == Focus::Main(name) {
            Emphasis::Focused.title()
        } else if name == face {
            theme::TITLE
        } else {
            theme::dim()
        };

        spans.extend(way_in.map(theme::key));
        spans.push(Span::styled(titles.of(name).to_string(), style));
    }

    Line::from(spans)
}

fn draw_pane(
    app: &mut App,
    frame: &mut Frame,
    face: Face,
    rect: Rect,
    page: &Page,
    split: bool,
    titles: &Titles,
) {
    let focused = app.focus() == Focus::Main(face);
    let (pane, from) = match face {
        Face::Ticket => {
            let pane = app.ui.drawn.ticket;
            (pane, app.ui.reading.ticket.resolve(pane.scroll_max))
        }
        Face::Conversation => (app.ui.drawn.conversation, app.ui.reading.conversation),
    };
    let reachable = app.selected_issue().is_some();
    let mut block = padded_block(Emphasis::of_focus(focused))
        .title(pane_title(app, face, split, titles, reachable));

    if focused {
        let list = fit(&app.workspace.title_of(app.here()), 30);

        block = block.title_bottom(Line::from(vec![
            theme::key("esc"),
            Span::styled(format!(" back to {list}"), theme::dim()),
        ]));
    }

    if pane.scroll_max > 0 {
        let key = match app.focus() {
            Focus::Main(open) if open == face => "j",
            Focus::List if app.facing() == face => "J",
            _ => "",
        };

        block = block.title_bottom(remaining(pane.scroll_max - from, key).right_aligned());
    }

    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let drawn = page.draw(frame, inner, from, app.workspace.images(), app.ui.spinner);
    app.ui.drawn_images.extend(drawn);
}

fn remaining(more: usize, key: &'static str) -> Line<'static> {
    if more == 0 {
        return Line::styled("end", theme::dim());
    }

    Line::from(vec![
        Span::styled(format!("{more} more "), theme::dim()),
        theme::key(key),
        Span::styled("↓", theme::dim()),
    ])
}

struct Writer<'a> {
    app: &'a App,
    subject: &'a Subject<'a>,
    split: bool,
    sizing: Sizing<'a>,
}

impl Writer<'_> {
    fn ticket(&self, width: usize) -> Page {
        let mut page = Page::new(width);

        let Some(issue) = self.subject.issue else {
            self.nothing_selected(&mut page);
            return page;
        };

        self.header(&mut page, issue);

        let Some(detail) = self.subject.detail else {
            self.not_loaded(&mut page);
            return page;
        };

        if !self.split {
            self.latest_comment(&mut page, detail);
            self.pull_requests(&mut page, detail);
            self.sub_issues(&mut page, detail);
        }

        let description = &self.app.workspace.detail_markdown().description;

        if description.lines.is_empty() {
            page.push(Span::styled("No description.", theme::dim()));
        } else {
            page.push_rendered(description, &[], &self.sizing);
        }

        if let Some(chips) = reaction_chips(&detail.reactions) {
            page.blank();
            page.push(chips);
        }

        if !self.split || self.subject.note.is_some() {
            page.blank();
            self.surroundings(&mut page, detail);
        }

        page
    }

    fn conversation(&self, width: usize) -> Page {
        let mut page = Page::new(width);

        if self.subject.issue.is_none() && self.subject.note.is_none() {
            self.nothing_selected(&mut page);
            return page;
        }

        if let (true, Some(detail)) = (self.split, self.subject.detail) {
            if self.subject.note.is_none() {
                self.sub_issues(&mut page, detail);
            }

            self.pull_requests(&mut page, detail);

            if self.subject.note.is_none() {
                self.surroundings(&mut page, detail);
            }

            let talks = !detail.comments.is_empty() || self.subject.note.is_some();

            if !page.is_empty() && talks {
                page.section("Conversation");
            } else if !talks {
                return page;
            }
        }

        self.threads(&mut page);

        page
    }

    fn nothing_selected(&self, page: &mut Page) {
        if let Some(note) = self.subject.note {
            page.push_wrapped(Line::styled(note.title.clone(), theme::TITLE), &[]);
            page.blank();
            page.push_wrapped(Line::from(note.what.clone()), &[]);

            return;
        }

        let source = &self.app.here().show;
        let name = self.app.workspace.title_of(self.app.here());
        page.push(Span::styled(name, theme::TITLE));
        page.blank();

        if *source == Source::Queue {
            page.push("Your own shortlist, in the order you want to do it.");
            page.blank();

            for (keys, label) in [
                ("space", "add or remove the ticket you're on"),
                ("< >", "reorder"),
                (".", "show or hide finished tickets"),
            ] {
                page.push(vec![theme::key(column(keys, 8)), Span::raw(label)]);
            }
        } else if self.app.workspace.status_of(source) == CacheStatus::Ready {
            page.push(Span::styled("Nothing to show here.", theme::dim()));
        }
    }

    fn not_loaded(&self, page: &mut Page) {
        match &self.subject.status {
            CacheStatus::Failed(_) => page.push(Span::styled(
                "Failed to load  ·  r to retry",
                theme::error(),
            )),
            _ => page.push(Span::styled(
                format!("{}  Loading…", self.app.ui.spinner),
                theme::dim(),
            )),
        }
    }

    fn person(user: &User) -> String {
        if user.is_me {
            "you".into()
        } else {
            user.display_name.clone()
        }
    }

    fn header(&self, page: &mut Page, issue: &IssueSummary) {
        if let Some(parent) = &issue.parent {
            let title = parent.title.as_deref().unwrap_or(&parent.identifier);
            page.push(Span::styled(fit(title, page.width), theme::dim()));
        }

        page.push_wrapped(
            Line::styled(
                display_title(issue.title.as_deref()).to_string(),
                theme::TITLE,
            ),
            &[],
        );

        let separator = || Span::styled(" · ", theme::dim());
        let mut meta = vec![
            theme::state_glyph(&issue.state),
            Span::styled(
                format!(" {}", issue.state.name),
                theme::state(issue.state.state_type),
            ),
            separator(),
        ];

        if issue.priority != crate::api::Priority::None {
            meta.push(theme::priority_mark(issue.priority));
            meta.push(Span::raw(issue.priority.label()));
            meta.push(separator());
        }

        meta.push(Span::raw(
            issue
                .assignee
                .as_ref()
                .map_or_else(|| "unassigned".to_string(), Self::person),
        ));
        let updated_at = self.app.open_detail().map_or(issue.updated_at, |detail| {
            detail.updated_at.max(issue.updated_at)
        });
        meta.push(Span::styled(
            format!(" · updated {}", updated_at.humanise(self.app.now)),
            theme::dim(),
        ));

        for label in &issue.labels {
            meta.push(Span::raw("  "));
            meta.push(Span::styled(
                format!(" {} ", label.name),
                theme::label_chip(label.colour),
            ));
        }

        page.push_wrapped(Line::from(meta), &[]);
        page.blank();
    }

    fn latest_comment(&self, page: &mut Page, detail: &IssueDetail) {
        let Some(comment) = detail
            .comments
            .iter()
            .max_by_key(|comment| comment.created_at)
        else {
            return;
        };

        let text = comment
            .body
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .replace(['*', '`'], "");
        let author = comment.author.as_deref().unwrap_or("unknown");
        let lead = format!("{author} {}  ", comment.created_at.humanise(self.app.now));
        let room = page.width.saturating_sub(width(&lead) + 6);

        page.push(vec![
            Span::styled("┃ ", theme::unread()),
            Span::styled(lead, theme::TITLE),
            Span::styled(fit(&text, room), theme::dim()),
            Span::raw("  "),
            theme::key("m"),
        ]);
        page.blank();
    }

    fn pull_requests(&self, page: &mut Page, detail: &IssueDetail) {
        if detail.pull_requests.is_empty() {
            return;
        }

        page.section("Pull requests");

        let mut pulls: Vec<&PullRequest> = detail.pull_requests.iter().collect();
        pulls.sort_by_key(|pull| match pull.state {
            Some(PullRequestState::Open | PullRequestState::Draft) | None => 0,
            Some(PullRequestState::Merged) => 1,
            Some(PullRequestState::Closed) => 2,
        });

        for pull in pulls {
            let (label, style, title_style) = match pull.state {
                Some(PullRequestState::Open) => ("open", theme::done(), theme::TEXT),
                Some(PullRequestState::Draft) => ("draft", theme::dim(), theme::TEXT),
                Some(PullRequestState::Merged) => ("merged", theme::merged(), theme::TEXT),
                Some(PullRequestState::Closed) => ("closed", theme::dim(), theme::dim()),
                None => ("linked", theme::dim(), theme::TEXT),
            };
            let prefix = format!("[{}] ", detail.identifier);
            let title = pull.title.trim_start_matches(&prefix);

            page.push(vec![
                Span::styled(column(label, 9), style),
                Span::styled(fit(title, page.width.saturating_sub(9)), title_style),
            ]);
        }

        page.blank();
    }

    fn sub_issues(&self, page: &mut Page, detail: &IssueDetail) {
        if detail.children.is_empty() {
            return;
        }

        let total = detail.children.len();
        let done = detail
            .children
            .iter()
            .filter(|child| child.state.state_type.is_closed())
            .count();
        let bar = page.width.min(BAR_ROOM).saturating_sub(10);
        let filled = (bar * done).checked_div(total).unwrap_or(0);

        page.section("Sub-issues");
        page.push(vec![
            Span::styled("█".repeat(filled), theme::done()),
            Span::styled("░".repeat(bar - filled), theme::dim()),
            Span::raw(format!(" {done} of {total}")),
        ]);

        let mut children: Vec<&SubIssue> = detail.children.iter().collect();
        children.sort_by_key(|child| {
            let mine = child.assignee.as_ref().is_some_and(|user| user.is_me);

            (
                child.state.state_type.is_closed(),
                !mine,
                child.priority.rank(),
            )
        });

        for child in children {
            let who = child
                .assignee
                .as_ref()
                .map_or_else(String::new, Self::person);
            let style = if child.state.state_type.is_closed() {
                theme::dim()
            } else {
                theme::TEXT
            };
            let title = display_title(child.title.as_deref());

            page.push(vec![
                theme::priority_mark(child.priority),
                theme::state_glyph(&child.state),
                Span::raw(" "),
                Span::styled(column(&child.identifier, 12), theme::dim()),
                Span::styled(column(title, page.width.saturating_sub(26)), style),
                Span::styled(format!(" {}", fit(&who, 9)), theme::dim()),
            ]);
        }

        page.blank();
    }

    fn surroundings(&self, page: &mut Page, detail: &IssueDetail) {
        if let Some(parent) = &detail.parent {
            let title = display_title(parent.title.as_deref());

            page.section("Part of");
            page.push(vec![
                Span::styled(format!("{}  ", parent.identifier), theme::dim()),
                Span::raw(fit(
                    title,
                    page.width.saturating_sub(width(&parent.identifier) + 2),
                )),
            ]);
            page.blank();
        }

        let mentioned = self.mentioned(detail);

        if mentioned.is_empty() {
            return;
        }

        page.section("Mentions");

        for issue in mentioned {
            let title = display_title(issue.title.as_deref());

            page.push(vec![
                theme::state_glyph(&issue.state),
                Span::raw(" "),
                Span::styled(column(&issue.identifier, 13), theme::dim()),
                Span::raw(fit(title, page.width.saturating_sub(15))),
            ]);
        }

        page.blank();
    }

    fn mentioned(&self, detail: &IssueDetail) -> Vec<&IssueSummary> {
        let mut found: Vec<&IssueSummary> = Vec::new();
        let words = detail
            .description
            .as_deref()
            .unwrap_or_default()
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter(|word| word.contains('-') && *word != detail.identifier);

        for word in words {
            let is_child = detail.children.iter().any(|child| child.identifier == word);
            let is_listed = found.iter().any(|issue| issue.identifier == word);

            if is_child || is_listed {
                continue;
            }

            found.extend(
                self.app
                    .workspace
                    .known_issues()
                    .find(|issue| issue.identifier == word),
            );
        }

        found
    }

    fn threads(&self, page: &mut Page) {
        let lead = self.app.lead_comment();
        let threaded = self
            .subject
            .detail
            .map(IssueDetail::threaded_comments)
            .unwrap_or_default();
        let led = lead.is_some_and(|lead| threaded.iter().any(|entry| entry.comment.id == *lead));

        if let (Some(note), false) = (self.subject.note, led) {
            page.push_wrapped(
                Line::from(note.what.clone()),
                &[Span::styled("┃ ", theme::unread())],
            );
            page.push(Span::styled(
                format!("  {}", note.created_at.humanise(self.app.now)),
                theme::dim(),
            ));
            page.blank();
        }

        if self.subject.issue.is_some() && self.subject.detail.is_none() {
            self.not_loaded(page);
            return;
        }

        let selected = self.app.comment_cursor();
        let bodies = &self.app.workspace.detail_markdown().comment_bodies;

        for index in self.app.conversation() {
            let (Some(entry), Some(body)) = (threaded.get(index), bodies.get(index)) else {
                continue;
            };

            if entry.depth == 0 && !page.comments.is_empty() {
                page.blank();
            }

            let from = page.lines.len();
            self.comment(page, entry, body, selected == Some(index), lead);
            page.comments.push((from, page.lines.len()));
        }

        if threaded.is_empty() && self.subject.note.is_none() {
            page.push(Span::styled("No comments yet.", theme::dim()));
        }
    }

    fn comment(
        &self,
        page: &mut Page,
        entry: &ThreadedComment<'_>,
        body: &Rendered,
        selected: bool,
        lead: Option<&CommentId>,
    ) {
        let comment = entry.comment;
        let is_lead = lead == Some(&comment.id);
        let style = if selected {
            theme::accent()
        } else if is_lead {
            theme::unread()
        } else {
            theme::dim()
        };
        let glyph = if selected { "█ " } else { "┃ " };
        let rail = [Span::styled(
            format!("{}{glyph}", "  ".repeat(entry.depth)),
            style,
        )];
        let author_style = if is_lead {
            theme::unread_count()
        } else {
            theme::TITLE
        };

        let mut header = rail.to_vec();
        header.push(Span::styled(
            comment.author.clone().unwrap_or_else(|| "unknown".into()),
            author_style,
        ));
        header.push(Span::styled(
            format!("  {}", comment.created_at.humanise(self.app.now)),
            theme::dim(),
        ));

        if is_lead {
            header.push(Span::styled("  this message", theme::unread()));
        }

        page.push(header);
        page.push_rendered(body, &rail, &self.sizing);

        if let Some(chips) = reaction_chips(&comment.reactions) {
            page.push_wrapped(chips, &rail);
        }
    }
}
