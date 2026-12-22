use super::accounts::SessionState;
use super::cache::Remote;
use super::comments::{conversation_order, Editor};
use super::focus::{scrolled, Direction, Edge, Face, Focus, Scroll};
use super::message::{Commands, RuntimeCommand};
use super::overlay::{Confirm, Input, Overlay, Prefix};
use super::panels::{listing, Listing, Place, Row, RowKey, Source, Tab};
use super::problems::{Problems, ProblemsView};
use super::render::image::DrawnImage;
use super::render::Drawn;
use super::spinner::Spinner;
use super::status::Status;
use super::workspace::WorkspaceData;
use crate::api::{
    CommentId, IssueDetail, IssueId, IssueSummary, NotificationItem, Page, TeamId, Timestamp,
};
use crate::store::PersistedCache;
use crate::tui::feed::{FeedKey, FeedRequest};
use crate::tui::issue_edit::{AssignOptions, Labels, Picker, PickerKind, SearchPhase};
use crate::tui::search::Find;

pub const SCROLL_STEP: usize = 1;
pub const RECENT_CAP: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Overlay,
    Images,
    AccountChecks,
    Focus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    Normal,
    Full,
}

impl Zoom {
    pub fn toggle(self) -> Self {
        match self {
            Zoom::Normal => Zoom::Full,
            Zoom::Full => Zoom::Normal,
        }
    }
}

pub struct FocusedIssue {
    pub id: IssueId,
    pub identifier: String,
    pub team_id: TeamId,
    pub url: String,
    pub branch_name: String,
}

impl FocusedIssue {
    fn from_summary(issue: &IssueSummary) -> Self {
        Self {
            id: issue.id.clone(),
            identifier: issue.identifier.clone(),
            team_id: issue.team_id.clone(),
            url: issue.url.clone(),
            branch_name: issue.branch_name.clone(),
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Reading {
    pub ticket: Scroll,
    pub conversation: usize,
    pub comment: Option<CommentId>,
    pub reveal_comment: bool,
}

pub struct Ui {
    pub zoom: Zoom,
    focus: Focus,
    held: Option<IssueSummary>,
    pub reading: Reading,
    pub drawn: Drawn,
    pub settling: Option<u8>,
    pub window_focused: bool,
    pub polled_at: Timestamp,
    pub status: Option<Status>,
    pub problems: Problems,
    pub spinner: Spinner,
    overlay: Overlay,
    pub find_query: Option<String>,
    pub drawn_images: Vec<DrawnImage>,
}

pub struct App {
    pub ui: Ui,
    pub workspace: WorkspaceData,
    pub session: SessionState,
    pub now: Timestamp,
    pub should_quit: bool,
}

impl App {
    pub fn new() -> Self {
        let now = Timestamp::now();

        Self {
            ui: Ui {
                zoom: Zoom::Normal,
                focus: Focus::List,
                held: None,
                reading: Reading::default(),
                drawn: Drawn::default(),
                settling: None,
                window_focused: true,
                polled_at: now,
                status: None,
                problems: Problems::default(),
                spinner: Spinner::default(),
                overlay: Overlay::None,
                find_query: None,
                drawn_images: Vec::new(),
            },
            workspace: WorkspaceData::new(),
            session: SessionState::default(),
            now,
            should_quit: false,
        }
    }

    pub fn overlay(&self) -> &Overlay {
        &self.ui.overlay
    }

    pub fn set_overlay(&mut self, overlay: Overlay) {
        self.ui.overlay = overlay;
    }

    pub fn take_overlay(&mut self) -> Overlay {
        std::mem::take(&mut self.ui.overlay)
    }

    pub fn picker_mut(&mut self) -> Option<&mut Picker> {
        match &mut self.ui.overlay {
            Overlay::Picker(picker) => Some(picker),
            _ => None,
        }
    }

    pub fn editor_mut(&mut self) -> Option<&mut Editor> {
        match &mut self.ui.overlay {
            Overlay::Editor(editor) => Some(editor),
            _ => None,
        }
    }

    pub fn problems_view_mut(&mut self) -> Option<&mut ProblemsView> {
        match &mut self.ui.overlay {
            Overlay::Problems(view) => Some(view),
            _ => None,
        }
    }

    pub fn labels_mut(&mut self) -> Option<&mut Labels> {
        match &mut self.ui.overlay {
            Overlay::Labels(labels) => Some(labels),
            _ => None,
        }
    }

    pub fn apply_feed(
        &mut self,
        key: &FeedKey,
        request: &FeedRequest,
        page: Page<IssueSummary>,
    ) -> bool {
        self.workspace
            .feeds
            .get_or_default(key)
            .apply(request, page, self.now)
    }

    pub fn apply_inbox(&mut self, request: &FeedRequest, page: Page<NotificationItem>) -> bool {
        self.workspace.inbox.apply(request, page, self.now)
    }

    pub fn persisted_cache(&self) -> PersistedCache {
        crate::store::build_cache(&self.workspace, self.now)
    }

    pub fn reset_workspace(&mut self) {
        self.workspace = WorkspaceData::new();

        let Ui {
            zoom,
            focus,
            held,
            reading,
            drawn,
            settling,
            window_focused: _,
            polled_at,
            status,
            problems: _,
            spinner: _,
            overlay,
            find_query,
            drawn_images,
        } = &mut self.ui;

        *zoom = Zoom::Normal;
        *focus = Focus::List;
        *held = None;
        *reading = Reading::default();
        *drawn = Drawn::default();
        *settling = None;
        *polled_at = self.now;
        *status = None;
        *overlay = Overlay::None;
        *find_query = None;
        drawn_images.clear();
    }

    pub fn maybe_refresh_token(&mut self) -> Commands {
        match self.session.begin_due_refresh(self.now) {
            Some(workspace_key) => {
                Commands::runtime(RuntimeCommand::RefreshToken { workspace_key })
            }
            None => Commands::default(),
        }
    }

    pub fn expire_stuck_refresh(&mut self) -> bool {
        self.session.expire_stuck_refresh(self.now)
    }

    pub fn picker(&self) -> Option<&Picker> {
        match &self.ui.overlay {
            Overlay::Picker(picker) => Some(picker),
            _ => None,
        }
    }

    pub fn confirm(&self) -> Option<&Confirm> {
        match &self.ui.overlay {
            Overlay::Confirm(confirm) => Some(confirm),
            _ => None,
        }
    }

    pub fn prefix(&self) -> Option<&Prefix> {
        match &self.ui.overlay {
            Overlay::Prefix(prefix) => Some(prefix),
            _ => None,
        }
    }

    pub fn input(&self) -> Option<&Input> {
        match &self.ui.overlay {
            Overlay::Input(input) => Some(input),
            _ => None,
        }
    }

    pub fn editor(&self) -> Option<&Editor> {
        match &self.ui.overlay {
            Overlay::Editor(editor) => Some(editor),
            _ => None,
        }
    }

    pub fn labels(&self) -> Option<&Labels> {
        match &self.ui.overlay {
            Overlay::Labels(labels) => Some(labels),
            _ => None,
        }
    }

    pub fn find(&self) -> Option<&Find> {
        match &self.ui.overlay {
            Overlay::Find(find) => Some(find),
            _ => None,
        }
    }

    pub fn overlay_in_flight(&self) -> bool {
        match &self.ui.overlay {
            Overlay::Picker(picker) => self.picker_in_flight(picker),
            Overlay::Labels(labels) => labels.results.is_loading(),
            Overlay::None
            | Overlay::Confirm(_)
            | Overlay::Help(_)
            | Overlay::Prefix(_)
            | Overlay::Input(_)
            | Overlay::Editor(_)
            | Overlay::Open(_)
            | Overlay::Setup(_)
            | Overlay::Find(_)
            | Overlay::Reactions(_)
            | Overlay::Workspaces(_)
            | Overlay::Problems(_)
            | Overlay::Image(_) => false,
        }
    }

    fn picker_in_flight(&self, picker: &Picker) -> bool {
        match &picker.kind {
            PickerKind::Status => self
                .workspace
                .states
                .get(&picker.target_team)
                .is_some_and(Remote::in_flight),
            PickerKind::Assign(AssignOptions::Suggested) => self
                .workspace
                .members
                .get(&picker.target_team)
                .is_some_and(Remote::in_flight),
            PickerKind::Assign(AssignOptions::Matching { phase, .. }) => {
                *phase == SearchPhase::InFlight
            }
            PickerKind::Priority => false,
        }
    }

    pub fn cancel_overlay_in_flight(&mut self) {
        match &mut self.ui.overlay {
            Overlay::Picker(picker) => picker.settle_search(),
            Overlay::Labels(labels) => labels.settle(),
            Overlay::None
            | Overlay::Confirm(_)
            | Overlay::Help(_)
            | Overlay::Prefix(_)
            | Overlay::Input(_)
            | Overlay::Editor(_)
            | Overlay::Open(_)
            | Overlay::Setup(_)
            | Overlay::Find(_)
            | Overlay::Reactions(_)
            | Overlay::Workspaces(_)
            | Overlay::Problems(_)
            | Overlay::Image(_) => {}
        }
    }

    pub fn activity(&self) -> Option<Activity> {
        [
            self.overlay_in_flight().then_some(Activity::Overlay),
            self.workspace
                .images_in_flight()
                .then_some(Activity::Images),
            self.session
                .checks_in_flight()
                .then_some(Activity::AccountChecks),
            self.focus_in_flight().then_some(Activity::Focus),
        ]
        .into_iter()
        .flatten()
        .next()
    }

    fn focus_in_flight(&self) -> bool {
        self.workspace.detail().in_flight()
            || self.workspace.status_of(&self.here().show).in_flight()
    }

    pub fn focus(&self) -> Focus {
        self.ui.focus
    }

    pub fn here(&self) -> &Tab {
        self.workspace.panels.here()
    }

    pub fn listing(&self) -> Listing<'_> {
        listing(&self.workspace, self.here())
    }

    pub fn front(&self) -> Face {
        match self.here().show {
            Source::Inbox => Face::Conversation,
            _ => Face::Ticket,
        }
    }

    pub fn facing(&self) -> Face {
        match self.ui.focus {
            Focus::List => self.front(),
            Focus::Main(face) => face,
        }
    }

    pub fn enter_main(&mut self, face: Face) -> bool {
        if self.ui.focus == Focus::List {
            let Some(issue) = self.selected_issue().cloned() else {
                return false;
            };

            self.ui.held = Some(issue);
        }

        self.ui.focus = Focus::Main(face);
        self.ui.reading.reveal_comment = face == Face::Conversation;

        true
    }

    pub fn leave_main(&mut self) {
        self.ui.focus = Focus::List;
        self.ui.held = None;
        self.ui.zoom = Zoom::Normal;
    }

    pub fn selected_row(&self) -> Option<Row<'_>> {
        let listing = self.listing();
        let at = listing.locate(&self.workspace.panels, &self.here().show)?;

        listing.rows.into_iter().nth(at)
    }

    fn listed_issue(&self) -> Option<&IssueSummary> {
        match self.selected_row()? {
            Row::Heading { .. } => None,
            Row::Issue(row) => Some(row.issue),
            Row::Notification { item, .. } => item.issue.as_ref(),
        }
    }

    pub fn selected_issue(&self) -> Option<&IssueSummary> {
        match &self.ui.held {
            Some(held) => Some(held),
            None => self.listed_issue(),
        }
    }

    pub fn selected_notification(&self) -> Option<&NotificationItem> {
        if self.here().show != Source::Inbox {
            return None;
        }

        match &self.ui.held {
            Some(held) => self.listing().rows.into_iter().find_map(|row| match row {
                Row::Notification { item, .. }
                    if item.issue.as_ref().is_some_and(|issue| issue.id == held.id) =>
                {
                    Some(item)
                }
                _ => None,
            }),
            None => match self.selected_row()? {
                Row::Notification { item, .. } => Some(item),
                _ => None,
            },
        }
    }

    pub fn lead_comment(&self) -> Option<&CommentId> {
        self.selected_notification()?.comment_id.as_ref()
    }

    pub fn follow_selection(&mut self) {
        if self.ui.focus == Focus::List {
            self.anchor();
        }

        self.refresh_held();

        let shown = self.selected_issue().map(|issue| issue.id.clone());

        if shown.as_ref() != self.workspace.shown() {
            self.ui.reading = Reading::default();
            self.ui.settling = shown.is_some().then_some(0);
            self.workspace.show(shown);
        }
    }

    fn anchor(&mut self) {
        let source = self.here().show.clone();
        let listing = self.listing();
        let Some(index) = listing.locate(&self.workspace.panels, &source) else {
            return;
        };
        let Some(row) = listing.key_at(index) else {
            return;
        };
        let viewed = match listing.rows.get(index) {
            Some(Row::Issue(row)) => Some(row.issue.id.clone()),
            _ => None,
        };
        let place = Place { row, index };

        if self.workspace.panels.memory().places.get(&source) != Some(&place) {
            self.workspace
                .panels
                .memory_mut()
                .places
                .insert(source, place);
        }

        if let Some(id) = viewed {
            if !self.workspace.panels.memory().has_seen(&id) {
                self.workspace.panels.memory_mut().see(id, self.now);
            }
        }
    }

    fn refresh_held(&mut self) {
        let Some(held) = &self.ui.held else {
            return;
        };

        let newest = self
            .workspace
            .known_issues()
            .chain(self.listed_issue())
            .filter(|issue| issue.id == held.id)
            .cloned()
            .chain(
                self.workspace
                    .detail()
                    .value()
                    .filter(|detail| detail.id == held.id)
                    .map(IssueSummary::from_detail),
            )
            .max_by_key(|issue| issue.updated_at);

        if let Some(newest) = newest.filter(|newest| newest.updated_at >= held.updated_at) {
            self.ui.held = Some(newest);
        }
    }

    pub fn open_detail(&self) -> Option<&IssueDetail> {
        let id = self.workspace.shown()?;

        self.workspace
            .detail()
            .value()
            .filter(|detail| detail.id == *id)
    }

    pub fn has_comments(&self) -> bool {
        self.open_detail()
            .is_some_and(|detail| !detail.comments.is_empty())
    }

    pub fn conversation(&self) -> Vec<usize> {
        self.open_detail()
            .map(|detail| conversation_order(detail, self.lead_comment()))
            .unwrap_or_default()
    }

    fn comment_id_at(&self, threaded: usize) -> Option<CommentId> {
        self.open_detail()?
            .threaded_comments()
            .get(threaded)
            .map(|entry| entry.comment.id.clone())
    }

    pub(crate) fn conversation_position(&self) -> usize {
        let Some(detail) = self.open_detail() else {
            return 0;
        };
        let threaded = detail.threaded_comments();

        self.conversation()
            .iter()
            .position(|&index| {
                threaded.get(index).map(|entry| &entry.comment.id)
                    == self.ui.reading.comment.as_ref()
            })
            .unwrap_or(0)
    }

    pub fn comment_cursor(&self) -> Option<usize> {
        if self.ui.focus != Focus::Main(Face::Conversation) {
            return None;
        }

        self.conversation()
            .get(self.conversation_position())
            .copied()
    }

    pub(crate) fn keep_comment_position(&mut self, position: usize) {
        let Some(chosen) = &self.ui.reading.comment else {
            return;
        };
        let survives = self
            .open_detail()
            .is_some_and(|detail| detail.comments.iter().any(|comment| comment.id == *chosen));

        if !survives {
            let last = self.conversation().len().saturating_sub(1);
            self.ui.reading.comment = None;
            self.select_comment(position.min(last));
        }
    }

    fn select_comment(&mut self, position: usize) {
        let chosen = self
            .conversation()
            .get(position)
            .and_then(|&threaded| self.comment_id_at(threaded));

        if chosen.is_some() {
            self.ui.reading.comment = chosen;
            self.ui.reading.reveal_comment = true;
        }
    }

    pub fn put_cursor(&mut self, source: &Source, row: RowKey, index: usize) {
        self.workspace
            .panels
            .memory_mut()
            .places
            .insert(source.clone(), Place { row, index });
    }

    fn select_row(&mut self, index: usize) {
        if let Some(key) = self.listing().key_at(index) {
            let source = self.here().show.clone();
            self.put_cursor(&source, key, index);
        }
    }

    fn step_rows(&mut self, direction: Direction, steps: usize) {
        let listing = self.listing();
        let Some(from) = listing.locate(&self.workspace.panels, &self.here().show) else {
            return;
        };
        let stops: Vec<usize> = (0..listing.rows.len())
            .filter(|&index| listing.key_at(index).is_some())
            .collect();
        let at = stops.iter().position(|&index| index == from).unwrap_or(0);
        let to = match direction {
            Direction::Next => (at + steps).min(stops.len().saturating_sub(1)),
            Direction::Prev => at.saturating_sub(steps),
        };

        if let Some(&index) = stops.get(to) {
            self.select_row(index);
        }
    }

    pub fn scroll_face(&mut self, face: Face, direction: Direction, step: usize) {
        match face {
            Face::Ticket => {
                self.ui.reading.ticket = scrolled(
                    self.ui.reading.ticket,
                    step,
                    direction,
                    self.ui.drawn.ticket.scroll_max,
                );
            }
            Face::Conversation => {
                let max = self.ui.drawn.conversation.scroll_max;
                let from = self.ui.reading.conversation.min(max);

                self.ui.reading.conversation = match direction {
                    Direction::Next => (from + step).min(max),
                    Direction::Prev => from.saturating_sub(step),
                };
            }
        }
    }

    fn step_comment(&mut self, direction: Direction) {
        let Some(count) = std::num::NonZeroUsize::new(self.conversation().len()) else {
            return self.scroll_face(Face::Conversation, direction, SCROLL_STEP);
        };
        let at = self.conversation_position();
        let rows = self.ui.drawn.conversation.rows;
        let top = self.ui.reading.conversation;
        let half = (rows / 2).max(1);

        if let Some(&(from, to)) = self.ui.drawn.comments.get(at) {
            let below = to.saturating_sub(top + rows);
            let above = top.saturating_sub(from);

            match direction {
                Direction::Next if rows > 0 && below > 0 => {
                    return self.scroll_face(Face::Conversation, direction, half.min(below));
                }
                Direction::Prev if above > 0 => {
                    return self.scroll_face(Face::Conversation, direction, half.min(above));
                }
                _ => {}
            }
        }

        match direction {
            Direction::Next if at + 1 < count.get() => self.select_comment(at + 1),
            Direction::Next => {}
            Direction::Prev if at > 0 => self.select_comment(at - 1),
            Direction::Prev => self.ui.reading.conversation = 0,
        }
    }

    pub fn step_selection(&mut self, direction: Direction) {
        match self.ui.focus {
            Focus::List => self.step_rows(direction, 1),
            Focus::Main(Face::Ticket) => self.scroll_face(Face::Ticket, direction, SCROLL_STEP),
            Focus::Main(Face::Conversation) => self.step_comment(direction),
        }
    }

    pub fn scroll_half_page(&mut self, direction: Direction) {
        let half = |rows: usize| (rows / 2).max(1);

        match self.ui.focus {
            Focus::List => self.step_rows(direction, half(self.ui.drawn.list_rows)),
            Focus::Main(face) => {
                let rows = self.ui.drawn.pane(face).rows;
                self.scroll_face(face, direction, half(rows));
            }
        }
    }

    pub fn jump_to_edge(&mut self, edge: Edge) {
        match (self.ui.focus, edge) {
            (Focus::List, _) => {
                let far = self.listing().rows.len();
                let direction = match edge {
                    Edge::Top => Direction::Prev,
                    Edge::Bottom => Direction::Next,
                };

                self.step_rows(direction, far);
            }
            (Focus::Main(Face::Ticket), Edge::Top) => self.ui.reading.ticket = Scroll::Top,
            (Focus::Main(Face::Ticket), Edge::Bottom) => self.ui.reading.ticket = Scroll::Bottom,
            (Focus::Main(Face::Conversation), Edge::Top) => {
                self.select_comment(0);
                self.ui.reading.reveal_comment = false;
                self.ui.reading.conversation = 0;
            }
            (Focus::Main(Face::Conversation), Edge::Bottom) => {
                self.select_comment(self.conversation().len().saturating_sub(1));
                self.ui.reading.reveal_comment = false;
                self.ui.reading.conversation = self.ui.drawn.conversation.scroll_max;
            }
        }
    }

    pub fn focused_selection(&self) -> Option<usize> {
        match self.ui.focus {
            Focus::List => self
                .listing()
                .locate(&self.workspace.panels, &self.here().show),
            Focus::Main(Face::Ticket) => Some(
                self.ui
                    .reading
                    .ticket
                    .line()
                    .unwrap_or(self.ui.drawn.ticket.scroll_max),
            ),
            Focus::Main(Face::Conversation) => Some(self.conversation_position()),
        }
    }

    pub fn reveal_focused(&mut self, index: Option<usize>) {
        match self.ui.focus {
            Focus::List => self.select_row(index.unwrap_or(0)),
            Focus::Main(Face::Ticket) => {
                self.ui.reading.ticket = index.map_or(Scroll::Top, Scroll::At);
            }
            Focus::Main(Face::Conversation) => self.select_comment(index.unwrap_or(0)),
        }
    }

    pub fn focused_row_texts(&self) -> Vec<String> {
        match self.ui.focus {
            Focus::List => self
                .listing()
                .rows
                .iter()
                .map(|row| match row {
                    Row::Heading { .. } => String::new(),
                    Row::Issue(row) => issue_search_text(row.issue),
                    Row::Notification { item, .. } => {
                        let identifier = item
                            .issue
                            .as_ref()
                            .map_or("", |issue| issue.identifier.as_str());

                        format!("{identifier} {} {}", item.what, item.title)
                    }
                })
                .collect(),
            Focus::Main(Face::Ticket) => self.ui.drawn.ticket_text.clone(),
            Focus::Main(Face::Conversation) => {
                let Some(detail) = self.open_detail() else {
                    return Vec::new();
                };
                let threaded = detail.threaded_comments();

                self.conversation()
                    .iter()
                    .filter_map(|&index| threaded.get(index))
                    .map(|entry| comment_search_text(entry.comment))
                    .collect()
            }
        }
    }

    pub fn focused_matches(&self, query: &str) -> Vec<usize> {
        let needle = query.to_lowercase();

        self.focused_row_texts()
            .iter()
            .enumerate()
            .filter(|(_, text)| text.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect()
    }

    pub fn record_recent(&mut self, issue: IssueSummary) {
        let recent = &mut self.workspace.recently_viewed;
        let known = recent.iter().position(|known| known.id == issue.id);

        match known {
            Some(at) if self.workspace.panels.here().show == Source::Recent => {
                if let Some(slot) = recent.get_mut(at) {
                    *slot = issue;
                }
            }
            _ => {
                recent.retain(|known| known.id != issue.id);
                recent.insert(0, issue);
                recent.truncate(RECENT_CAP);
            }
        }
    }

    pub fn clear_transient_status(&mut self) {
        if self.ui.status.as_ref().is_some_and(Status::is_error) {
            return;
        }

        self.ui.status = None;
    }

    pub fn merge_recent(&mut self, loaded: Vec<IssueSummary>) {
        for issue in loaded {
            let known = self
                .workspace
                .recently_viewed
                .iter()
                .any(|existing| existing.id == issue.id);

            if !known {
                self.workspace.recently_viewed.push(issue);
            }
        }

        self.workspace.recently_viewed.truncate(RECENT_CAP);
    }

    pub fn action_target(&self) -> Option<FocusedIssue> {
        self.selected_issue().map(FocusedIssue::from_summary)
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

fn comment_search_text(comment: &crate::api::Comment) -> String {
    match &comment.author {
        Some(author) => format!("{author} {}", comment.body),
        None => comment.body.clone(),
    }
}

fn issue_search_text(issue: &IssueSummary) -> String {
    let mut parts = vec![issue.identifier.clone(), issue.state.name.clone()];
    if let Some(title) = &issue.title {
        parts.push(title.clone());
    }
    if let Some(assignee) = &issue.assignee {
        parts.push(assignee.display_name.clone());
    }
    parts.extend(issue.labels.iter().map(|label| label.name.clone()));
    parts.join(" ")
}
