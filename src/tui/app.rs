use super::accounts::SessionState;
use super::cache::Remote;
use super::comments::{conversation_order, Editor};
use super::focus::{scrolled, Direction, Edge, Face, Focus, Scroll};
use super::message::{Commands, RuntimeCommand};
use super::overlay::{Confirm, Input, Overlay, Prefix};
use super::panels::{listing, Listing, Panels, Place, Row, Source, Tab};
use super::problems::{Problems, ProblemsView};
use super::render::{Drawn, DrawnConversation, Fits, Pane};
use super::spinner::Spinner;
use super::status::Status;
use super::workspace::WorkspaceData;
use crate::api::{
    Comment, CommentId, IssueDetail, IssueId, IssueSummary, NotificationItem, Page, TeamId,
    Timestamp,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayBack {
    StopFinding,
    LeaveMain,
    Unzoom,
    ClosePeek,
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
    pub conversation: Viewpoint,
    pub comment: Option<CommentId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewpoint {
    Scrolled(Scroll),
    Revealing { near: Scroll },
}

impl Default for Viewpoint {
    fn default() -> Self {
        Viewpoint::Scrolled(Scroll::Top)
    }
}

impl Viewpoint {
    fn scroll(self) -> Scroll {
        match self {
            Viewpoint::Scrolled(scroll) | Viewpoint::Revealing { near: scroll } => scroll,
        }
    }

    fn top(self, drawn: &DrawnConversation, selected: usize) -> usize {
        let Pane { rows, scroll_max } = drawn.pane;
        let top = self.scroll().resolve(scroll_max);

        let revealed = match (self, drawn.comments.get(selected)) {
            (Viewpoint::Scrolled(_), _) | (Viewpoint::Revealing { .. }, None) => top,
            (Viewpoint::Revealing { .. }, Some(&(from, to))) => {
                if to > top + rows {
                    from.min(to.saturating_sub(rows))
                } else if from < top {
                    from.max(to.saturating_sub(rows))
                } else {
                    top
                }
            }
        };

        revealed.min(scroll_max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CommentSpot {
    position: usize,
    pub(crate) near: Scroll,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Settling {
    #[default]
    Settled,
    JustMoved,
    Pausing,
}

impl Settling {
    pub fn advance(&mut self) -> bool {
        let (next, settles) = match self {
            Settling::Settled => (Settling::Settled, false),
            Settling::JustMoved => (Settling::Pausing, false),
            Settling::Pausing => (Settling::Settled, true),
        };
        *self = next;

        settles
    }
}

#[derive(Debug, Default)]
enum Attention {
    #[default]
    List,
    Reading {
        issue: Box<IssueSummary>,
        face: Face,
    },
}

pub struct LeftMain(());

pub struct Ui {
    pub zoom: Zoom,
    attention: Attention,
    pub reading: Reading,
    pub drawn: Drawn,
    pub settling: Settling,
    pub window_focused: bool,
    pub polled_at: Timestamp,
    pub status: Option<Status>,
    pub problems: Problems,
    pub spinner: Spinner,
    overlay: Overlay,
    pub find_query: Option<String>,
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
                attention: Attention::List,
                reading: Reading::default(),
                drawn: Drawn::default(),
                settling: Settling::Settled,
                window_focused: true,
                polled_at: now,
                status: None,
                problems: Problems::default(),
                spinner: Spinner::default(),
                overlay: Overlay::None,
                find_query: None,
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
        self.workspace.apply_inbox(request, page, self.now)
    }

    pub fn persisted_cache(&self) -> PersistedCache {
        crate::store::build_cache(&self.workspace, self.now)
    }

    pub fn reset_workspace(&mut self) {
        self.workspace = WorkspaceData::new();

        let Ui {
            zoom,
            attention,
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
        } = &mut self.ui;

        *zoom = Zoom::Normal;
        *attention = Attention::List;
        *reading = Reading::default();
        *drawn = Drawn::default();
        *settling = Settling::Settled;
        *polled_at = self.now;
        *status = None;
        *overlay = Overlay::None;
        *find_query = None;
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
        match &self.ui.attention {
            Attention::List => Focus::List,
            Attention::Reading { face, .. } => Focus::Main(*face),
        }
    }

    pub fn way_back(&self) -> Option<WayBack> {
        if self.ui.find_query.is_some() {
            Some(WayBack::StopFinding)
        } else if self.focus() != Focus::List {
            Some(WayBack::LeaveMain)
        } else if self.ui.zoom == Zoom::Full {
            Some(WayBack::Unzoom)
        } else {
            self.workspace
                .panels
                .is_peeking()
                .then_some(WayBack::ClosePeek)
        }
    }

    pub fn visit<T>(&mut self, change: impl FnOnce(&mut Panels, LeftMain) -> T) -> T {
        let left = self.leave_main();

        change(&mut self.workspace.panels, left)
    }

    pub fn here(&self) -> &Tab {
        self.workspace.panels.here()
    }

    pub fn listing(&self) -> Listing<'_> {
        listing(&self.workspace, self.here())
    }

    fn preview(&self) -> Face {
        match self.here().show {
            Source::Inbox => Face::Conversation,
            _ => Face::Ticket,
        }
    }

    pub fn facing(&self) -> Face {
        match self.focus() {
            Focus::List => self.preview(),
            Focus::Main(face) => face,
        }
    }

    pub fn swapped(&self) -> Face {
        match self.focus() {
            Focus::List => Face::Conversation,
            Focus::Main(face) => face.other(),
        }
    }

    pub fn enter_main(&mut self, face: Face) -> bool {
        let Some(issue) = self.selected_issue().cloned().map(Box::new) else {
            return false;
        };

        self.ui.attention = Attention::Reading { issue, face };

        if face == Face::Conversation {
            self.reveal_comment();
        }

        true
    }

    pub fn leave_main(&mut self) -> LeftMain {
        if let Attention::Reading { .. } = std::mem::take(&mut self.ui.attention) {
            self.ui.zoom = Zoom::Normal;
        }

        LeftMain(())
    }

    pub fn shows_both(&self) -> bool {
        self.ui.zoom == Zoom::Normal && self.ui.drawn.fits == Fits::Both
    }

    pub fn selected_row(&self) -> Option<Row<'_>> {
        let listing = self.listing();
        let at = listing.locate(&self.workspace.panels, &self.here().show)?;

        listing.rows.into_iter().nth(at)
    }

    pub(crate) fn held_issue(&self) -> Option<&IssueSummary> {
        match &self.ui.attention {
            Attention::Reading { issue, .. } => Some(issue),
            Attention::List => None,
        }
    }

    pub fn selected_issue(&self) -> Option<&IssueSummary> {
        self.held_issue().or_else(|| self.selected_row()?.issue())
    }

    pub fn selected_notification(&self) -> Option<&NotificationItem> {
        if self.here().show != Source::Inbox {
            return None;
        }

        match &self.ui.attention {
            Attention::Reading { issue: held, .. } => self.workspace.latest_about(&held.id),
            Attention::List => match self.selected_row()? {
                Row::Notification { item, .. } => Some(item),
                _ => None,
            },
        }
    }

    pub fn lead_comment(&self) -> Option<&CommentId> {
        self.selected_notification()?.comment_id.as_ref()
    }

    pub fn follow_selection(&mut self) {
        if self.focus() == Focus::List {
            self.anchor();
        }

        self.refresh_held();

        let shown = self.selected_issue().map(|issue| issue.id.clone());

        if shown.as_ref() != self.workspace.shown() {
            self.ui.reading = Reading::default();
            self.ui.drawn.conversation = None;
            self.ui.settling = match shown {
                Some(_) => Settling::JustMoved,
                None => Settling::Settled,
            };
            self.workspace.show(shown);
        }
    }

    fn anchor(&mut self) {
        let source = self.here().show.clone();
        let listing = self.listing();
        let Some(index) = listing.locate(&self.workspace.panels, &source) else {
            return;
        };
        let Some(place) = listing.place_at(index) else {
            return;
        };
        let viewed = match listing.rows.get(index) {
            Some(Row::Issue(row)) => Some(row.issue.id.clone()),
            _ => None,
        };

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
        let Attention::Reading { issue, .. } = &mut self.ui.attention else {
            return;
        };

        **issue = self.workspace.newest((**issue).clone());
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

    fn conversation_position(&self) -> usize {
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
        if self.focus() != Focus::Main(Face::Conversation) {
            return None;
        }

        self.conversation()
            .get(self.conversation_position())
            .copied()
    }

    pub fn selected_comment(&self) -> Option<&Comment> {
        self.open_detail()?
            .threaded_comments()
            .get(self.comment_cursor()?)
            .map(|entry| entry.comment)
    }

    pub fn conversation_top(&self) -> usize {
        self.ui.drawn.conversation.as_ref().map_or(0, |drawn| {
            self.ui
                .reading
                .conversation
                .top(drawn, self.conversation_position())
        })
    }

    pub(crate) fn comment_spot(&self) -> CommentSpot {
        CommentSpot {
            position: self.conversation_position(),
            near: match self.ui.drawn.conversation {
                Some(_) => Scroll::At(self.conversation_top()),
                None => self.ui.reading.conversation.scroll(),
            },
        }
    }

    fn reveal_comment(&mut self) {
        self.ui.reading.conversation = Viewpoint::Revealing {
            near: self.comment_spot().near,
        };
    }

    pub(crate) fn keep_comment_spot(&mut self, spot: CommentSpot) {
        let Some(chosen) = &self.ui.reading.comment else {
            return;
        };
        let survives = self
            .open_detail()
            .is_some_and(|detail| detail.comments.iter().any(|comment| comment.id == *chosen));

        if !survives {
            let last = self.conversation().len().saturating_sub(1);
            self.ui.reading.comment = self.comment_id_in_order(spot.position.min(last));
            self.ui.reading.conversation = Viewpoint::Revealing { near: spot.near };
        }
    }

    fn select_comment(&mut self, position: usize) {
        if let Some(chosen) = self.comment_id_in_order(position) {
            self.reveal_comment();
            self.ui.reading.comment = Some(chosen);
        }
    }

    fn comment_id_in_order(&self, position: usize) -> Option<CommentId> {
        let threaded = *self.conversation().get(position)?;

        self.comment_id_at(threaded)
    }

    pub(crate) fn put_cursor(&mut self, source: &Source, place: Place) {
        self.workspace
            .panels
            .memory_mut()
            .places
            .insert(source.clone(), place);
    }

    fn select_row(&mut self, index: usize) {
        if let Some(place) = self.listing().place_at(index) {
            let source = self.here().show.clone();
            self.put_cursor(&source, place);
        }
    }

    fn step_rows(&mut self, direction: Direction, steps: usize) {
        let listing = self.listing();
        let Some(from) = listing.locate(&self.workspace.panels, &self.here().show) else {
            return;
        };
        let stops: Vec<usize> = (0..listing.rows.len())
            .filter(|&index| listing.rows.get(index).is_some_and(Row::is_selectable))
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
                let Some(drawn) = &self.ui.drawn.conversation else {
                    return;
                };

                self.ui.reading.conversation = Viewpoint::Scrolled(scrolled(
                    Scroll::At(self.conversation_top()),
                    step,
                    direction,
                    drawn.pane.scroll_max,
                ));
            }
        }
    }

    fn step_comment(&mut self, direction: Direction) {
        let Some(count) = std::num::NonZeroUsize::new(self.conversation().len()) else {
            return self.scroll_face(Face::Conversation, direction, SCROLL_STEP);
        };
        let at = self.conversation_position();
        let rows = self.ui.drawn.pane(Face::Conversation).rows;
        let top = self.conversation_top();
        let half = (rows / 2).max(1);
        let drawn = self.ui.drawn.conversation.as_ref();

        if let Some(&(from, to)) = drawn.and_then(|drawn| drawn.comments.get(at)) {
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
            Direction::Prev => {
                self.ui.reading.conversation = Viewpoint::Scrolled(Scroll::Top);
            }
        }
    }

    pub fn step_selection(&mut self, direction: Direction) {
        match self.focus() {
            Focus::List => self.step_rows(direction, 1),
            Focus::Main(Face::Ticket) => self.scroll_face(Face::Ticket, direction, SCROLL_STEP),
            Focus::Main(Face::Conversation) => self.step_comment(direction),
        }
    }

    pub fn scroll_half_page(&mut self, direction: Direction) {
        let half = |rows: usize| (rows / 2).max(1);

        match self.focus() {
            Focus::List => self.step_rows(direction, half(self.ui.drawn.list_rows)),
            Focus::Main(face) => {
                let rows = self.ui.drawn.pane(face).rows;
                self.scroll_face(face, direction, half(rows));
            }
        }
    }

    pub fn jump_to_edge(&mut self, edge: Edge) {
        match (self.focus(), edge) {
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
                self.ui.reading.conversation = Viewpoint::Scrolled(Scroll::Top);
            }
            (Focus::Main(Face::Conversation), Edge::Bottom) => {
                self.select_comment(self.conversation().len().saturating_sub(1));
                self.ui.reading.conversation = Viewpoint::Scrolled(Scroll::Bottom);
            }
        }
    }

    pub fn focused_selection(&self) -> Option<usize> {
        match self.focus() {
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
        match self.focus() {
            Focus::List => self.select_row(index.unwrap_or(0)),
            Focus::Main(Face::Ticket) => {
                self.ui.reading.ticket = index.map_or(Scroll::Top, Scroll::At);
            }
            Focus::Main(Face::Conversation) => self.select_comment(index.unwrap_or(0)),
        }
    }

    pub fn focused_row_texts(&self) -> Vec<String> {
        match self.focus() {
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
        let issue = self.workspace.newest(issue);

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
                let issue = self.workspace.newest(issue);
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
