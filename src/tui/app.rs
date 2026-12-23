use super::accounts::SessionState;
use super::cache::Remote;
use super::comments::{conversation_order, Editor};
use super::focus::{scrolled, Direction, Edge, Face, Focus, Scroll};
use super::message::{Commands, RuntimeCommand};
use super::overlay::{Confirm, Input, Overlay, Prefix};
use super::panels::{listing, Listing, Panels, Place, Row, Source, Tab};
use super::problems::{Problems, ProblemsView};
use super::related::{Opening, Related, Relation, Relative};
use super::render::{Drawn, DrawnConversation, Fits, Pane};
use super::spinner::Spinner;
use super::status::Status;
use super::workspace::WorkspaceData;
use crate::api::PullRequest;
use crate::api::{
    Comment, CommentId, IssueDetail, IssueId, IssueSummary, NotificationItem, Page, TeamId,
    Timestamp,
};
use crate::github::PullAddress;
use crate::non_empty::NonEmpty;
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
    PreviousTicket,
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
    pub spot: Option<Spot>,
    unfolded: Vec<Spot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    Ticket(IssueId),
    Pull(String),
    Description(String),
    Comment(CommentId),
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

        let revealed = match (self, drawn.spots.get(selected)) {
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
pub(crate) struct Whereabouts {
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
    Reading(Box<Trail>),
}

#[derive(Debug)]
struct Trail {
    open: Visit,
    behind: Vec<Left>,
}

#[derive(Debug)]
struct Visit {
    issue: IssueSummary,
    face: Face,
}

#[derive(Debug)]
struct Left {
    visit: Visit,
    reading: Reading,
    then: Relation,
}

#[derive(Clone, Copy)]
pub struct Crumb<'a> {
    pub issue: &'a IssueSummary,
    pub then: Relation,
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
            || self.workspace.pulls_in_flight()
            || self.workspace.status_of(&self.here().show).in_flight()
    }

    pub fn focus(&self) -> Focus {
        match &self.ui.attention {
            Attention::List => Focus::List,
            Attention::Reading(_) if self.highlighted().is_some() => Focus::Related,
            Attention::Reading(trail) => Focus::Main(trail.open.face),
        }
    }

    pub fn way_back(&self) -> Option<WayBack> {
        if self.ui.find_query.is_some() {
            Some(WayBack::StopFinding)
        } else if self.previous_ticket().is_some() {
            Some(WayBack::PreviousTicket)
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
        self.focus().face().unwrap_or_else(|| self.preview())
    }

    pub fn swapped(&self) -> Face {
        self.focus().face().map_or(Face::Conversation, Face::other)
    }

    pub fn enter_main(&mut self, face: Face) -> bool {
        if let Attention::Reading(trail) = &mut self.ui.attention {
            trail.open.face = face;
        } else {
            let Some(issue) = self.selected_issue().cloned() else {
                return false;
            };

            self.ui.attention = Attention::Reading(Box::new(Trail {
                open: Visit { issue, face },
                behind: Vec::new(),
            }));
        }

        if face == Face::Conversation {
            self.reveal_spot();
        }

        true
    }

    pub fn open_highlighted(&mut self) {
        let Some(issue) = self.highlighted().and_then(Relative::ticket).cloned() else {
            return;
        };

        if let Some(depth) = self.depth_of(&issue.id) {
            return self.return_to(depth);
        }

        match self.related().map(|related| related.opening(&issue)) {
            Some(Opening::Beside) => self.open_beside(issue),
            Some(Opening::Through(relation)) => self.open_through(issue, relation),
            None => {}
        }
    }

    fn depth_of(&self, id: &IssueId) -> Option<usize> {
        self.trail()?
            .behind
            .iter()
            .position(|left| left.visit.issue.id == *id)
    }

    fn return_to(&mut self, depth: usize) {
        if let Attention::Reading(trail) = &mut self.ui.attention {
            trail.behind.truncate(depth + 1);
        }

        self.return_to_previous();
    }

    fn open_beside(&mut self, issue: IssueSummary) {
        let Attention::Reading(trail) = &mut self.ui.attention else {
            return;
        };

        if let Some(parent) = trail.behind.last_mut() {
            parent.reading.spot = Some(Spot::Ticket(issue.id.clone()));
        }

        trail.open = Visit {
            issue,
            face: Face::Ticket,
        };
    }

    fn open_through(&mut self, issue: IssueSummary, then: Relation) {
        let reading = Reading {
            conversation: Viewpoint::Revealing {
                near: self.whereabouts().near,
            },
            ..self.ui.reading.clone()
        };
        let Attention::Reading(trail) = &mut self.ui.attention else {
            return;
        };
        let visit = std::mem::replace(
            &mut trail.open,
            Visit {
                issue,
                face: Face::Ticket,
            },
        );
        trail.behind.push(Left {
            visit,
            reading,
            then,
        });
    }

    pub fn return_to_previous(&mut self) {
        let Attention::Reading(trail) = &mut self.ui.attention else {
            return;
        };
        let Some(Left { visit, reading, .. }) = trail.behind.pop() else {
            return;
        };

        trail.open = visit;
        self.follow_selection();
        self.ui.reading = reading;
    }

    fn trail(&self) -> Option<&Trail> {
        match &self.ui.attention {
            Attention::Reading(trail) => Some(trail),
            Attention::List => None,
        }
    }

    pub fn crumbs(&self) -> Option<NonEmpty<Crumb<'_>>> {
        let behind = self.trail()?.behind.iter();

        NonEmpty::from_vec(
            behind
                .map(|left| Crumb {
                    issue: &left.visit.issue,
                    then: left.then,
                })
                .collect(),
        )
    }

    pub fn is_unfolded(&self, relative: Relative) -> bool {
        self.ui.reading.unfolded.contains(&relative.spot())
    }

    pub fn unfolded_pulls(&self) -> Vec<PullAddress> {
        self.related()
            .into_iter()
            .flat_map(|related| related.pulls)
            .filter(|pull| self.is_unfolded(Relative::Pull(pull)))
            .filter_map(PullRequest::on_github)
            .collect()
    }

    pub fn toggle_highlighted(&mut self) {
        let Some(spot) = self.highlighted().map(Relative::spot) else {
            return;
        };
        let unfolded = &mut self.ui.reading.unfolded;

        match unfolded.iter().position(|known| *known == spot) {
            Some(at) => {
                unfolded.remove(at);
            }
            None => unfolded.push(spot),
        }

        self.reveal_spot();
    }

    pub fn previous_ticket(&self) -> Option<&IssueSummary> {
        self.trail()?.behind.last().map(|left| &left.visit.issue)
    }

    pub fn shows_only_related(&self) -> bool {
        self.open_detail().is_some()
            && !self.has_comments()
            && self.selected_notification().is_none()
            && self.related().is_some_and(|related| !related.is_empty())
    }

    pub fn behind_name(&self) -> String {
        self.previous_ticket().map_or_else(
            || self.workspace.title_of(self.here()),
            |issue| issue.identifier.clone(),
        )
    }

    pub fn leave_main(&mut self) -> LeftMain {
        if let Attention::Reading(_) = std::mem::take(&mut self.ui.attention) {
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
            Attention::Reading(trail) => Some(&trail.open.issue),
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
            Attention::Reading(trail) if trail.behind.is_empty() => {
                self.workspace.latest_about(&trail.open.issue.id)
            }
            Attention::Reading(_) => None,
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

        self.settle_spot();
    }

    fn settle_spot(&mut self) {
        if self.focus().face() != Some(Face::Conversation) {
            return;
        }

        let spots = self.spots();
        let is_there = self
            .ui
            .reading
            .spot
            .as_ref()
            .is_some_and(|spot| spots.contains(spot));

        if !is_there && !spots.is_empty() {
            self.ui.reading.spot = spots.into_iter().nth(self.spot_position());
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
        let Attention::Reading(trail) = &mut self.ui.attention else {
            return;
        };

        trail.open.issue = self.workspace.newest(trail.open.issue.clone());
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

    pub fn related(&self) -> Option<Related<'_>> {
        let opened_from = self.previous_ticket().map(|issue| &issue.id);

        self.open_detail()
            .map(|detail| Related::of(&self.workspace, detail, opened_from))
    }

    pub fn highlighted(&self) -> Option<Relative<'_>> {
        let Attention::Reading(trail) = &self.ui.attention else {
            return None;
        };

        if trail.open.face != Face::Conversation {
            return None;
        }

        let detail = self.open_detail()?;

        match self.ui.reading.spot.as_ref()? {
            Spot::Ticket(id) => detail
                .family()
                .chain(self.siblings(detail))
                .chain(self.workspace.known_issues())
                .find(|issue| issue.id == *id)
                .map(Relative::Ticket),
            Spot::Pull(url) => detail
                .pull_requests
                .iter()
                .find(|pull| pull.url == *url)
                .map(Relative::Pull),
            Spot::Description(url) => detail
                .pull_requests
                .iter()
                .find(|pull| pull.url == *url)
                .map(Relative::Description),
            Spot::Comment(_) => None,
        }
    }

    fn siblings<'a>(&'a self, detail: &IssueDetail) -> impl Iterator<Item = &'a IssueSummary> {
        detail
            .parent
            .as_ref()
            .and_then(|parent| self.workspace.known_detail(&parent.id))
            .into_iter()
            .flat_map(|parent| &parent.children)
    }

    pub fn target_issue(&self) -> Option<&IssueSummary> {
        match self.highlighted() {
            Some(relative) => relative.ticket(),
            None => self.selected_issue(),
        }
    }

    pub fn target_url(&self) -> Option<&str> {
        match self.highlighted() {
            Some(relative) => Some(relative.url()),
            None => self.selected_issue().map(|issue| issue.url.as_str()),
        }
    }

    fn related_rows(&self) -> Vec<Relative<'_>> {
        let mut rows = Vec::new();
        let Some(related) = self.related() else {
            return rows;
        };

        for relative in related.iter() {
            rows.push(relative);

            if let Relative::Pull(pull) = relative {
                let has_description =
                    self.is_unfolded(relative) && self.workspace.description_of(pull).is_some();

                rows.extend(has_description.then_some(Relative::Description(pull)));
            }
        }

        rows
    }

    fn spots(&self) -> Vec<Spot> {
        let Some(detail) = self.open_detail() else {
            return Vec::new();
        };
        let threaded = detail.threaded_comments();
        let comments = self
            .conversation()
            .into_iter()
            .filter_map(|index| threaded.get(index))
            .map(|entry| Spot::Comment(entry.comment.id.clone()));
        let tickets = self.related_rows().into_iter().map(Relative::spot);

        if self.selected_notification().is_some() {
            comments.chain(tickets).collect()
        } else {
            tickets.chain(comments).collect()
        }
    }

    fn spot_position(&self) -> usize {
        let spots = self.spots();
        let chosen = self.ui.reading.spot.as_ref();

        spots
            .iter()
            .position(|spot| Some(spot) == chosen)
            .or_else(|| {
                spots
                    .iter()
                    .position(|spot| matches!(spot, Spot::Comment(_)))
            })
            .unwrap_or(0)
    }

    pub fn comment_cursor(&self) -> Option<usize> {
        if self.focus() != Focus::Main(Face::Conversation) {
            return None;
        }

        let Some(Spot::Comment(id)) = self.spots().into_iter().nth(self.spot_position()) else {
            return None;
        };

        self.open_detail()?
            .threaded_comments()
            .iter()
            .position(|entry| entry.comment.id == id)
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
                .top(drawn, self.spot_position())
        })
    }

    pub(crate) fn whereabouts(&self) -> Whereabouts {
        Whereabouts {
            position: self.spot_position(),
            near: match self.ui.drawn.conversation {
                Some(_) => Scroll::At(self.conversation_top()),
                None => self.ui.reading.conversation.scroll(),
            },
        }
    }

    fn reveal_spot(&mut self) {
        self.ui.reading.conversation = Viewpoint::Revealing {
            near: self.whereabouts().near,
        };
    }

    pub(crate) fn keep_spot(&mut self, before: Whereabouts) {
        let Some(chosen) = &self.ui.reading.spot else {
            return;
        };
        let spots = self.spots();

        if !spots.is_empty() && !spots.contains(chosen) {
            let was_comment = matches!(chosen, Spot::Comment(_));

            self.ui.reading.spot = spots
                .into_iter()
                .enumerate()
                .min_by_key(|(at, spot)| {
                    let is_comment = matches!(spot, Spot::Comment(_));

                    (is_comment != was_comment, at.abs_diff(before.position))
                })
                .map(|(_, spot)| spot);
            self.ui.reading.conversation = Viewpoint::Revealing { near: before.near };
        }
    }

    fn select_spot(&mut self, position: usize) {
        if let Some(chosen) = self.spots().into_iter().nth(position) {
            self.reveal_spot();
            self.ui.reading.spot = Some(chosen);
        }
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

    fn step_spot(&mut self, direction: Direction) {
        let Some(count) = std::num::NonZeroUsize::new(self.spots().len()) else {
            return self.scroll_face(Face::Conversation, direction, SCROLL_STEP);
        };
        let at = self.spot_position();
        let rows = self.ui.drawn.pane(Face::Conversation).rows;
        let top = self.conversation_top();
        let half = (rows / 2).max(1);
        let drawn = self.ui.drawn.conversation.as_ref();

        if let Some(&(from, to)) = drawn.and_then(|drawn| drawn.spots.get(at)) {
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
            Direction::Next if at + 1 < count.get() => self.select_spot(at + 1),
            Direction::Next => {}
            Direction::Prev if at > 0 => self.select_spot(at - 1),
            Direction::Prev => {
                self.ui.reading.conversation = Viewpoint::Scrolled(Scroll::Top);
            }
        }
    }

    pub fn step_selection(&mut self, direction: Direction) {
        match self.focus() {
            Focus::List => self.step_rows(direction, 1),
            Focus::Main(Face::Ticket) => self.scroll_face(Face::Ticket, direction, SCROLL_STEP),
            Focus::Main(Face::Conversation) | Focus::Related => self.step_spot(direction),
        }
    }

    pub fn scroll_half_page(&mut self, direction: Direction) {
        let half = |rows: usize| (rows / 2).max(1);

        match self.focus() {
            Focus::List => self.step_rows(direction, half(self.ui.drawn.list_rows)),
            Focus::Main(_) | Focus::Related => {
                let face = self.facing();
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
            (Focus::Main(Face::Conversation) | Focus::Related, Edge::Top) => {
                self.select_spot(0);
                self.ui.reading.conversation = Viewpoint::Scrolled(Scroll::Top);
            }
            (Focus::Main(Face::Conversation) | Focus::Related, Edge::Bottom) => {
                self.select_spot(self.spots().len().saturating_sub(1));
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
            Focus::Main(Face::Conversation) | Focus::Related => Some(self.spot_position()),
        }
    }

    pub fn reveal_focused(&mut self, index: Option<usize>) {
        match self.focus() {
            Focus::List => self.select_row(index.unwrap_or(0)),
            Focus::Main(Face::Ticket) => {
                self.ui.reading.ticket = index.map_or(Scroll::Top, Scroll::At);
            }
            Focus::Main(Face::Conversation) | Focus::Related => {
                self.select_spot(index.unwrap_or(0))
            }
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
            Focus::Main(Face::Conversation) | Focus::Related => self.spot_texts(),
        }
    }

    fn spot_texts(&self) -> Vec<String> {
        let Some(detail) = self.open_detail() else {
            return Vec::new();
        };
        let related = self.related_rows();

        self.spots()
            .iter()
            .map(|spot| match spot {
                Spot::Ticket(_) | Spot::Pull(_) | Spot::Description(_) => related
                    .iter()
                    .find(|relative| relative.spot() == *spot)
                    .map_or_else(String::new, |relative| match relative {
                        Relative::Ticket(issue) => issue_search_text(issue),
                        Relative::Pull(pull) => format!("{} {}", pull.name(), pull.title),
                        Relative::Description(pull) => self
                            .workspace
                            .description_of(pull)
                            .map_or_else(String::new, |loaded| loaded.details.body.clone()),
                    }),
                Spot::Comment(id) => detail
                    .comments
                    .iter()
                    .find(|comment| comment.id == *id)
                    .map_or_else(String::new, comment_search_text),
            })
            .collect()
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
        self.target_issue().map(FocusedIssue::from_summary)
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
