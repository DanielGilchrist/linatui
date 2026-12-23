use crate::api::display_title;
use std::num::NonZeroU16;

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::Style,
    text::{Line, Span},
    Frame,
};

use super::super::format::{column, fit, width};
use super::super::page::{Page, Sizing};
use super::super::theme::{self, Emphasis};
use super::super::widgets::reaction_chips;
use super::super::{DrawnConversation, Pane};
use super::padded_block;
use crate::api::{
    CommentId, IssueDetail, IssueSummary, NotificationItem, PullRequest, PullRequestState,
    ThreadedComment, Timestamp, User,
};
use crate::github::{Checks, PullDetails};
use crate::tui::action::Action;
use crate::tui::app::{App, Crumb};
use crate::tui::cache::{CacheStatus, Remote};
use crate::tui::focus::{Face, Focus};
use crate::tui::markdown::Rendered;
use crate::tui::panels::Source;
use crate::tui::related::{Position, Related, Relative};
use crate::tui::workspace::LoadedPull;

const SIDE_BY_SIDE: u16 = 116;
const READABLE: usize = 110;
const BAR_ROOM: usize = 60;
const SUMMARY_BAR: usize = 20;
const LONGEST_ROOT: usize = 20;
const WORTHWHILE_TITLE: usize = 16;
const CRUMB: &str = " › ";
const PULL_INDENT: &str = "    ";

struct Subject<'a> {
    issue: Option<&'a IssueSummary>,
    note: Option<&'a NotificationItem>,
    detail: Option<&'a IssueDetail>,
    status: CacheStatus,
    has_related: bool,
}

impl<'a> Subject<'a> {
    fn of(app: &'a App) -> Self {
        Self {
            issue: app.selected_issue(),
            note: app.selected_notification(),
            detail: app.open_detail(),
            status: app.workspace.detail().status(),
            has_related: app.related().is_some_and(|related| !related.is_empty()),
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
        self.note.is_some() || self.waiting() || self.has_related || self.comments() > 0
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
        } else if self.comments() > 0 || self.note.is_some() || !(split || self.has_related) {
            format!("Conversation {}", self.comments())
        } else {
            "Related".into()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Docked,
    Floating,
}

impl Setting {
    fn beside(self, ticket: Rect, conversation: Rect) -> Rect {
        match self {
            Setting::Docked => conversation,
            Setting::Floating => Rect {
                x: ticket.right().saturating_sub(1),
                width: conversation.width + 1,
                ..conversation
            },
        }
    }

    fn on_border(self, mut line: Line<'static>) -> Line<'static> {
        match self {
            Setting::Docked => {}
            Setting::Floating => {
                line.spans.insert(0, Span::raw(" "));
                line.spans.push(Span::raw(" "));
            }
        }

        line
    }
}

pub fn render(app: &mut App, frame: &mut Frame, area: Rect, setting: Setting) {
    let subject = Subject::of(app);
    let split = area.width >= SIDE_BY_SIDE && subject.fills_two_panes();
    let panes: Vec<(Face, Rect)> = if split {
        let [ticket, conversation] =
            Layout::horizontal([Constraint::Percentage(56), Constraint::Percentage(44)])
                .areas(area);

        vec![
            (Face::Ticket, ticket),
            (Face::Conversation, setting.beside(ticket, conversation)),
        ]
    } else {
        vec![(app.facing(), area)]
    };

    let titles = Titles {
        ticket: subject.title(app),
        conversation: subject.conversation_title(app, split),
    };

    let mut pages: Vec<(Face, Rect, Page)> = panes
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
                Face::Ticket => writer.description(wide),
                Face::Conversation => writer.conversation(wide),
            };

            (face, rect, page)
        })
        .collect();

    let shared_edge = pages
        .iter()
        .find(|(face, ..)| split && setting == Setting::Floating && *face == Face::Conversation)
        .map(|&(_, rect, _)| rect);
    let focused = app.focus().face();
    pages.sort_by_key(|(face, ..)| focused == Some(*face));

    let look = Look {
        split,
        setting,
        titles,
    };

    for (face, rect, page) in pages {
        measure(app, face, rect, &page);
        draw_pane(app, frame, face, rect, &page, &look);
    }

    if let Some(conversation) = shared_edge {
        draw_junctions(frame, conversation);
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
            app.ui.drawn.conversation = Some(DrawnConversation {
                pane,
                spots: page.spots.clone(),
            });
        }
    }
}

struct Look {
    split: bool,
    setting: Setting,
    titles: Titles,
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
    room: usize,
) -> Line<'static> {
    let shown = if split || !reachable {
        vec![face]
    } else {
        vec![Face::Ticket, Face::Conversation]
    };
    let mut spans = Vec::new();
    let mut crumbs_at = 0;

    for name in &shown {
        let name = *name;

        if !spans.is_empty() {
            spans.push(Span::styled(" │ ", theme::dim()));
        }

        let way_in = match app.focus() {
            _ if !reachable => None,
            focus if focus.face() == Some(name) => None,
            Focus::List if name == Face::Ticket => Action::EnterMain.keys(app.focus()),
            Focus::Main(_) | Focus::Related | Focus::List => Action::SwapFace.keys(app.focus()),
        };
        let style = if app.focus().face() == Some(name) {
            Emphasis::Focused.title()
        } else if name == face {
            theme::TITLE
        } else {
            theme::dim()
        };

        spans.extend(way_in.map(|key| theme::key(format!("{key} "))));

        if name == Face::Ticket {
            crumbs_at = spans.len();
        }

        spans.push(Span::styled(titles.of(name).to_string(), style));

        if name == Face::Ticket {
            spans.extend(place_among_siblings(app));
        }
    }

    if shown.contains(&Face::Ticket) {
        let taken: usize = spans.iter().map(Span::width).sum();
        let crumbs = crumb_trail(app, room.saturating_sub(taken));
        spans.splice(crumbs_at..crumbs_at, crumbs);
    }

    Line::from(spans)
}

fn crumb_trail(app: &App, room: usize) -> Vec<Span<'static>> {
    let Some(crumbs) = app.crumbs() else {
        return Vec::new();
    };
    let step = |crumb: &Crumb| (crumb.issue.identifier.clone(), crumb.then.joint());
    let mut named: Vec<_> = crumbs.iter().map(step).collect();
    let Some(previous) = named.pop() else {
        return Vec::new();
    };
    let counted = match named.len() {
        0 | 1 => named.clone(),
        more => vec![(format!("{more} more"), CRUMB)],
    };
    let root = (
        fit(&app.workspace.title_of(app.here()), LONGEST_ROOT),
        CRUMB,
    );
    let with_root =
        |steps: &[(String, &'static str)]| [std::slice::from_ref(&root), steps].concat();

    let fitting = [with_root(&named), with_root(&counted), counted, Vec::new()]
        .into_iter()
        .find_map(|steps| {
            let taken: usize = steps
                .iter()
                .chain([&previous])
                .map(|(name, joint)| width(name) + width(joint))
                .sum();

            room.checked_sub(taken).map(|spare| (steps, spare))
        });
    let Some((steps, spare)) = fitting else {
        return Vec::new();
    };
    let (name, joint) = previous;
    let title = app
        .previous_ticket()
        .and_then(|issue| issue.title.as_deref())
        .filter(|_| spare >= WORTHWHILE_TITLE)
        .map(|title| format!(" {}", fit(title, spare - 1)));

    steps
        .into_iter()
        .flat_map(|(name, joint)| [Span::styled(name, theme::dim()), joint_span(joint)])
        .chain([Span::styled(name, theme::TEXT)])
        .chain(title.map(|title| Span::styled(title, theme::TEXT)))
        .chain([joint_span(joint)])
        .collect()
}

fn place_among_siblings(app: &App) -> Option<Span<'static>> {
    let Position { at, of } = app.related()?.alongside?.position();

    Some(Span::styled(format!(" {at} of {of}"), theme::dim()))
}

fn joint_span(joint: &'static str) -> Span<'static> {
    Span::styled(joint, theme::dim())
}

fn draw_junctions(frame: &mut Frame, conversation: Rect) {
    for (y, junction) in [
        (conversation.top(), "┬"),
        (conversation.bottom().saturating_sub(1), "┴"),
    ] {
        if let Some(cell) = frame.buffer_mut().cell_mut((conversation.x, y)) {
            cell.set_symbol(junction);
        }
    }
}

fn pull_state(state: Option<PullRequestState>) -> (&'static str, Style, Style) {
    match state {
        Some(PullRequestState::Open) => ("open", theme::done(), theme::TEXT),
        Some(PullRequestState::Draft) => ("draft", theme::dim(), theme::TEXT),
        Some(PullRequestState::Merged) => ("merged", theme::merged(), theme::TEXT),
        Some(PullRequestState::Closed) => ("closed", theme::dim(), theme::dim()),
        None => ("linked", theme::dim(), theme::TEXT),
    }
}

fn check_facts(checks: &Checks) -> Vec<Line<'static>> {
    let decided = checks.passed + checks.failed.len();
    let mut lines = Vec::new();

    if !checks.failed.is_empty() {
        lines.push(Line::styled(
            format!(
                "{} of {decided} checks failed: {}",
                checks.failed.len(),
                checks.failed.join(", ")
            ),
            theme::error(),
        ));
    } else if checks.passed > 0 {
        lines.push(Line::styled(
            format!("{} passed", counted(checks.passed, "check")),
            theme::done(),
        ));
    }

    if checks.running > 0 {
        lines.push(Line::styled(
            format!("{} running", counted(checks.running, "check")),
            theme::TEXT,
        ));
    }

    lines
}

fn pull_facts(details: &PullDetails) -> Vec<Line<'static>> {
    let plain = |text: String| Line::styled(text, theme::TEXT);
    let mut lines = vec![plain(format!(
        "{} · {} → {}",
        details.author, details.head, details.base
    ))];
    lines.push(Line::from(vec![
        Span::styled(
            format!("{} changed ", counted(details.changed_files, "file")),
            theme::TEXT,
        ),
        Span::styled(format!("+{}", details.additions), theme::done()),
        Span::styled(format!(" -{}", details.deletions), theme::error()),
    ]));

    match &details.checks {
        Ok(checks) => lines.extend(check_facts(checks)),
        Err(_) => lines.push(Line::styled("Couldn't read the checks", theme::dim())),
    }

    for (what, people, style) in [
        (
            "changes requested by",
            &details.changes_requested_by,
            theme::error(),
        ),
        ("approved by", &details.approved_by, theme::done()),
        ("waiting on", &details.waiting_on, theme::TEXT),
    ] {
        if !people.is_empty() {
            lines.push(Line::styled(format!("{what} {}", people.join(", ")), style));
        }
    }

    if details.has_conflicts {
        lines.push(Line::styled(
            format!("conflicts with {}", details.base),
            theme::error(),
        ));
    }

    lines
}

fn fold_marker(is_unfolded: bool) -> Span<'static> {
    Span::styled(if is_unfolded { "▾ " } else { "▸ " }, theme::dim())
}

fn counted(count: usize, thing: &str) -> String {
    match count {
        1 => format!("1 {thing}"),
        _ => format!("{count} {thing}s"),
    }
}

fn draw_pane(app: &mut App, frame: &mut Frame, face: Face, rect: Rect, page: &Page, look: &Look) {
    let focused = app.focus().face() == Some(face);
    let pane = app.ui.drawn.pane(face);
    let from = match face {
        Face::Ticket => app.ui.reading.ticket.resolve(pane.scroll_max),
        Face::Conversation => app.conversation_top(),
    };
    let reachable = app.selected_issue().is_some();
    let setting = look.setting;
    let title = pane_title(
        app,
        face,
        look.split,
        &look.titles,
        reachable,
        usize::from(rect.width.saturating_sub(5)),
    );
    let mut block = padded_block(Emphasis::of_focus(focused)).title(setting.on_border(title));

    if focused {
        let list = fit(&app.behind_name(), 30);

        let back = Action::Back.keys(app.focus()).unwrap_or_default();

        block = block.title_bottom(setting.on_border(Line::from(vec![
            theme::key(back),
            Span::styled(format!(" back to {list}"), theme::dim()),
        ])));
    }

    if pane.scroll_max > 0 {
        let key = match app.focus() {
            focus if focus.face() == Some(face) => Action::SelectNext.keys(app.focus()),
            Focus::List if app.facing() == face => Action::ScrollMainDown.keys(app.focus()),
            _ => None,
        };

        let more = setting.on_border(remaining(pane.scroll_max - from, key));

        block = block.title_bottom(more.right_aligned());
    }

    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let drawn = page.draw(frame, inner, from, app.workspace.images(), app.ui.spinner);
    app.ui.drawn.images.extend(drawn);
}

fn remaining(more: usize, key: Option<String>) -> Line<'static> {
    if more == 0 {
        return Line::styled("end", theme::dim());
    }

    Line::from(vec![
        Span::styled(format!("{more} more "), theme::dim()),
        theme::key(key.unwrap_or_default()),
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
    fn description(&self, width: usize) -> Page {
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
            self.related_summary(&mut page);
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

        page
    }

    fn conversation(&self, width: usize) -> Page {
        let mut page = Page::new(width);

        if self.subject.issue.is_none() && self.subject.note.is_none() {
            self.nothing_selected(&mut page);
            return page;
        }

        let is_message = self.subject.note.is_some();

        if let Some(detail) = self.subject.detail {
            if !is_message {
                self.all_related(&mut page, detail);
            }

            let talks = !detail.comments.is_empty() || is_message;

            if !page.is_empty() && talks {
                page.section("Conversation");
            } else if !page.is_empty() {
                return page;
            }
        }

        self.threads(&mut page);

        if let (true, true, Some(detail)) =
            (is_message, self.subject.has_related, self.subject.detail)
        {
            page.blank();
            self.all_related(&mut page, detail);
        }

        page
    }

    fn all_related(&self, page: &mut Page, detail: &IssueDetail) {
        self.sub_issues(page);
        self.pull_requests(page, detail);
        self.surroundings(page);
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
        let came_from = self.app.previous_ticket().map(|previous| &previous.id);

        if let Some(parent) = issue
            .parent
            .as_ref()
            .filter(|parent| came_from != Some(&parent.id))
        {
            let lead = format!("Sub-issue of {} ", parent.identifier);
            let room = page.width.saturating_sub(width(&lead));

            page.push(vec![
                Span::styled(lead, theme::section()),
                Span::styled(
                    fit(parent.title.as_deref().unwrap_or_default(), room),
                    theme::dim(),
                ),
            ]);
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
        let Some(related) = self
            .app
            .related()
            .filter(|related| !related.pulls.is_empty())
        else {
            return;
        };

        page.section("Pull requests");

        for pull in related.pulls {
            let (label, style, title_style) = pull_state(self.known_state(pull));
            let prefix = format!("[{}] ", detail.identifier);
            let title = pull.title.trim_start_matches(&prefix);
            let name = format!("{} ", pull.name());
            let room = page.width.saturating_sub(11 + width(&name));
            let is_unfolded = self.app.is_unfolded(Relative::Pull(pull));
            let from = page.lines.len();

            self.highlight_from_here(page, Relative::Pull(pull));
            page.push(vec![
                fold_marker(is_unfolded),
                Span::styled(column(label, 9), style),
                Span::styled(name, theme::dim()),
                Span::styled(fit(title, room), title_style),
            ]);

            if is_unfolded {
                let cut_off = (width(title) > room).then_some(title);
                self.pull_details(page, pull, cut_off);
            }

            page.spots.push((from, page.lines.len()));

            if is_unfolded {
                self.pull_description(page, pull);
            }
        }

        page.blank();
    }

    fn pull_description(&self, page: &mut Page, pull: &PullRequest) {
        let Some(loaded) = self.app.workspace.description_of(pull) else {
            return;
        };
        let row = Relative::Description(pull);
        let is_unfolded = self.app.is_unfolded(row);
        let from = page.lines.len();

        self.highlight_from_here(page, row);
        page.push(vec![
            Span::raw(PULL_INDENT),
            fold_marker(is_unfolded),
            Span::styled("Description", theme::section()),
        ]);

        if is_unfolded {
            page.push_rendered(&loaded.description, &[Span::raw(PULL_INDENT)], &self.sizing);
        }

        page.spots.push((from, page.lines.len()));
    }

    fn loaded_pull(&self, pull: &PullRequest) -> Option<&Remote<LoadedPull>> {
        self.app.workspace.pull(&pull.on_github()?)
    }

    fn known_state(&self, pull: &PullRequest) -> Option<PullRequestState> {
        self.loaded_pull(pull)
            .and_then(Remote::value)
            .map(|loaded| loaded.details.state)
            .or(pull.state)
    }

    fn pull_details(&self, page: &mut Page, pull: &PullRequest, cut_off: Option<&str>) {
        let cell = self.loaded_pull(pull);
        let indent = [Span::raw(PULL_INDENT)];
        let when = |verb: &str, at: Option<Timestamp>| {
            at.map(|at| format!("{verb} {}", at.humanise(self.app.now)))
        };
        let loaded = cell.and_then(Remote::value);
        let dates: Vec<String> = [
            when("linked", pull.linked_at),
            when(
                "updated",
                loaded
                    .map(|loaded| loaded.details.updated_at)
                    .or(pull.updated_at),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        let facts = [
            pull.repository().map(str::to_string),
            pull.subtitle.clone(),
            (!dates.is_empty()).then(|| dates.join(" · ")),
        ];

        if let Some(title) = cut_off {
            page.push_wrapped(Line::styled(title.to_string(), theme::TITLE), &indent);
        }

        for fact in facts.into_iter().flatten() {
            page.push_wrapped(Line::styled(fact, theme::dim()), &indent);
        }

        if let Some(loaded) = loaded {
            for line in pull_facts(&loaded.details) {
                page.push_wrapped(line, &indent);
            }
        }

        match cell.map(Remote::status) {
            Some(CacheStatus::Loading) => {
                page.push_wrapped(Line::styled("Loading from GitHub…", theme::dim()), &indent);
            }
            Some(CacheStatus::Failed(reason)) => {
                page.push_wrapped(Line::styled(reason, theme::dim()), &indent);
            }
            Some(CacheStatus::Idle | CacheStatus::Revalidating | CacheStatus::Ready) | None => {}
        }

        let mut keys = Vec::new();

        for (action, label) in [
            (Action::OpenInBrowser, "open in browser"),
            (Action::YankUrl, "copy link"),
        ] {
            if let Some(key) = action.keys(Focus::Related) {
                keys.push(theme::key(key));
                keys.push(Span::raw(format!(" {label}   ")));
            }
        }

        page.push_wrapped(Line::from(keys), &indent);
    }

    fn highlight_from_here(&self, page: &mut Page, relative: Relative) {
        let row = page.lines.len();

        if self
            .app
            .highlighted()
            .is_some_and(|highlighted| highlighted.spot() == relative.spot())
        {
            page.highlighted = Some(row);
        }
    }

    fn progress(related: &Related, bar: usize) -> [Span<'static>; 3] {
        let total = related.sub_issues.len();
        let done = related
            .sub_issues
            .iter()
            .filter(|child| child.state.state_type.is_closed())
            .count();
        let filled = (bar * done).checked_div(total).unwrap_or(0);

        [
            Span::styled("█".repeat(filled), theme::done()),
            Span::styled("░".repeat(bar - filled), theme::dim()),
            Span::raw(format!(" {done} of {total}")),
        ]
    }

    fn related_summary(&self, page: &mut Page) {
        let Some(related) = self.app.related().filter(|related| !related.is_empty()) else {
            return;
        };
        let way_in = || [Span::raw("  "), theme::key("m")];

        if !related.sub_issues.is_empty() {
            let mut line = vec![Span::styled("Sub-issues  ", theme::section())];
            line.extend(Self::progress(&related, SUMMARY_BAR));
            line.extend(way_in());
            page.push(line);
        }

        if !related.pulls.is_empty() {
            let mut line = vec![Span::styled("Pull requests  ", theme::section())];

            for pull in &related.pulls {
                let (label, style, _) = pull_state(self.known_state(pull));
                line.push(Span::raw(format!("{} ", pull.name())));
                line.push(Span::styled(format!("{label}  "), style));
            }

            line.push(theme::key("m"));
            page.push_wrapped(Line::from(line), &[]);
        }

        if related.sub_issues.is_empty() && related.pulls.is_empty() {
            let names: Vec<String> = related.iter().map(Relative::name).collect();
            let mut line = vec![
                Span::styled("Related  ", theme::section()),
                Span::raw(fit(&names.join(", "), page.width.saturating_sub(12))),
            ];
            line.extend(way_in());
            page.push(line);
        }

        page.blank();
    }

    fn sub_issues(&self, page: &mut Page) {
        let Some(related) = self
            .app
            .related()
            .filter(|related| !related.sub_issues.is_empty())
        else {
            return;
        };
        let bar = page.width.min(BAR_ROOM).saturating_sub(10);

        page.section("Sub-issues");
        page.push(Self::progress(&related, bar).to_vec());

        for child in related.sub_issues {
            self.ticket(page, child);
        }

        page.blank();
    }

    fn surroundings(&self, page: &mut Page) {
        let Some(related) = self.app.related() else {
            return;
        };

        if let Some(parent) = related.parent {
            page.section("Part of");
            self.ticket(page, parent);
            page.blank();
        }

        if let Some(alongside) = related.alongside {
            page.section("Alongside");

            for issue in alongside.before {
                self.ticket(page, issue);
            }

            page.push(self.ticket_row(
                page.width,
                alongside.open,
                Span::styled("› ", theme::accent()),
            ));

            for issue in alongside.after {
                self.ticket(page, issue);
            }

            page.blank();
        }

        if !related.mentions.is_empty() {
            page.section("Mentions");

            for issue in related.mentions {
                self.ticket(page, issue);
            }

            page.blank();
        }
    }

    fn ticket(&self, page: &mut Page, issue: &IssueSummary) {
        let row = page.lines.len();
        self.highlight_from_here(page, Relative::Ticket(issue));
        page.spots.push((row, row + 1));
        page.push(self.ticket_row(page.width, issue, theme::priority_mark(issue.priority)));
    }

    fn ticket_row(
        &self,
        width: usize,
        issue: &IssueSummary,
        lead: Span<'static>,
    ) -> Vec<Span<'static>> {
        let who = issue
            .assignee
            .as_ref()
            .map_or_else(String::new, Self::person);
        let style = if issue.state.state_type.is_closed() {
            theme::dim()
        } else {
            theme::TEXT
        };
        let title = display_title(issue.title.as_deref());

        vec![
            lead,
            theme::state_glyph(&issue.state),
            Span::raw(" "),
            Span::styled(column(&issue.identifier, 12), theme::dim()),
            Span::styled(column(title, width.saturating_sub(26)), style),
            Span::styled(format!(" {}", fit(&who, 9)), theme::dim()),
        ]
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

        for (position, index) in self.app.conversation().into_iter().enumerate() {
            let (Some(entry), Some(body)) = (threaded.get(index), bodies.get(index)) else {
                continue;
            };

            if entry.depth == 0 && position > 0 {
                page.blank();
            }

            let from = page.lines.len();
            self.comment(page, entry, body, selected == Some(index), lead);
            page.spots.push((from, page.lines.len()));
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
