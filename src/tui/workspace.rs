use std::collections::HashSet;

use ratatui::layout::Size;
use ratatui::style::Style;

use super::cache::{Cache, CacheStatus, RefreshPolicy, Remote, Stale};
use super::markdown;
use super::message::EncodeImage;
use super::panels::{Panels, Query, Source, Tab};
use super::render::image::{DrawnImage, EncodeFailure, Encoded, Loaded};
use crate::api::PullRequest;
use crate::api::{
    ImageUrl, IssueDetail, IssueFilter, IssueId, IssueNumber, IssueRef, IssueSummary,
    NotificationItem, NotificationTarget, Page, ParentIssue, SavedView, Session, StateOption,
    TargetRef, Team, TeamId, Timestamp, User,
};
use crate::api::{ViewId, ViewPreferences};
use crate::github::{PullAddress, PullDetails, PullFailure};
use crate::non_empty::NonEmpty;
use crate::tui::feed::{Feed, FeedKey, FeedRequest, FeedStore, Marks};
use std::collections::HashMap;

const IMAGE_REFRESH: RefreshPolicy = RefreshPolicy::new(24 * 60 * 60, 7 * 24 * 60 * 60);
const DETAIL_REFRESH: RefreshPolicy = RefreshPolicy::new(60, 7 * 24 * 60 * 60);
const PULL_REFRESH: RefreshPolicy = RefreshPolicy::new(60, 7 * 24 * 60 * 60);
const KEPT_DETAILS: usize = 60;
const LOST_VIEW: &str = "This view was deleted, or you can't see it";

pub struct LoadedPull {
    pub details: PullDetails,
    pub description: markdown::Rendered,
}

struct Kept {
    detail: IssueDetail,
    fetched_at: Timestamp,
    standing: Standing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Standing {
    Current,
    Outdated,
}

#[derive(Default)]
pub struct RenderedDetail {
    pub description: markdown::Rendered,
    pub comment_bodies: Vec<markdown::Rendered>,
}

impl RenderedDetail {
    pub fn render(detail: &IssueDetail) -> Self {
        let description = detail
            .description
            .as_deref()
            .filter(|body| !body.is_empty())
            .map(|body| markdown::render(body, Style::default()))
            .unwrap_or_default();

        let comment_bodies = detail
            .threaded_comments()
            .into_iter()
            .map(|threaded| markdown::render(&threaded.comment.body, Style::default()))
            .collect();

        Self {
            description,
            comment_bodies,
        }
    }
}

pub struct WorkspaceData {
    pub session: Remote<Session>,
    pub feeds: FeedStore,
    pub inbox: Feed<NotificationItem>,
    marks: Marks,
    pub panels: Panels,
    shown: Option<IssueId>,
    detail: Remote<IssueDetail>,
    detail_markdown: RenderedDetail,
    kept_details: Vec<Kept>,
    roots: Vec<IssueSummary>,
    pub states: Cache<TeamId, Remote<Vec<StateOption>>>,
    pub members: Cache<TeamId, Remote<Vec<User>>>,
    pub saved_views: Remote<Vec<SavedView>>,
    pub view_preferences: HashMap<ViewId, ViewPreferences>,
    pub teams: Remote<Vec<Team>>,
    pub recently_viewed: Vec<IssueSummary>,
    images: ImageStore,
    expanded_images: HashSet<ImageUrl>,
    pulls: Cache<PullAddress, Remote<LoadedPull>>,
}

pub type ImageStore = Cache<ImageUrl, Remote<Loaded>>;

impl WorkspaceData {
    pub fn new() -> Self {
        Self {
            session: Remote::default(),
            feeds: FeedStore::default(),
            inbox: Feed::default(),
            marks: Marks::default(),
            panels: Panels::default(),
            shown: None,
            detail: Remote::default(),
            detail_markdown: RenderedDetail::default(),
            kept_details: Vec::new(),
            roots: Vec::new(),
            states: Cache::default(),
            members: Cache::default(),
            saved_views: Remote::default(),
            view_preferences: HashMap::new(),
            teams: Remote::default(),
            recently_viewed: Vec::new(),
            images: ImageStore::default(),
            expanded_images: HashSet::new(),
            pulls: Cache::default(),
        }
    }

    pub fn shown(&self) -> Option<&IssueId> {
        self.shown.as_ref()
    }

    pub fn show(&mut self, target: Option<IssueId>) {
        if self.shown == target {
            return;
        }

        self.keep_shown();
        self.shown = target;
        self.detail_markdown = RenderedDetail::default();

        let kept = self
            .kept_details
            .iter()
            .position(|kept| Some(&kept.detail.id) == self.shown.as_ref());

        if let Some(at) = kept {
            let Kept {
                detail,
                fetched_at,
                standing,
            } = self.kept_details.remove(at);
            self.place_detail(detail, fetched_at);

            if standing == Standing::Outdated {
                self.detail.mark_stale();
            }
        }
    }

    fn keep_shown(&mut self) {
        let fetched_at = self.detail.fetched_at();
        let standing = match &self.detail {
            Remote::Ready { .. } => Standing::Current,
            Remote::Missing
            | Remote::Loading
            | Remote::Stale { .. }
            | Remote::Revalidating { .. }
            | Remote::Failed { .. } => Standing::Outdated,
        };

        if let Some(detail) = self.detail.value().cloned() {
            self.keep_detail(Kept {
                detail,
                fetched_at,
                standing,
            });
        }

        self.detail = Remote::default();
    }

    fn keep_detail(&mut self, kept: Kept) {
        self.kept_details
            .retain(|other| other.detail.id != kept.detail.id);
        self.kept_details.push(kept);

        if self.kept_details.len() > KEPT_DETAILS {
            self.kept_details.remove(0);
        }
    }

    pub fn known_detail(&self, id: &IssueId) -> Option<&IssueDetail> {
        self.kept_details
            .iter()
            .map(|kept| &kept.detail)
            .chain(self.detail.value())
            .find(|detail| detail.id == *id)
    }

    pub fn outdate_detail(&mut self, id: &IssueId) {
        for kept in &mut self.kept_details {
            if kept.detail.id == *id {
                kept.standing = Standing::Outdated;
            }
        }
    }

    pub fn set_detail(&mut self, detail: IssueDetail, now: Timestamp) -> bool {
        self.absorb(std::slice::from_ref(&IssueSummary::from_detail(&detail)));

        let is_shown = self.shown.as_ref() == Some(&detail.id);

        if is_shown {
            self.place_detail(detail, now);
        } else {
            self.keep_detail(Kept {
                detail,
                fetched_at: now,
                standing: Standing::Current,
            });
        }

        is_shown
    }

    fn place_detail(&mut self, detail: IssueDetail, fetched_at: Timestamp) {
        self.detail_markdown = RenderedDetail::render(&detail);
        self.detail.set(detail, fetched_at);

        let on_screen = self.images_on_screen();
        self.images.retain(|url, _| on_screen.contains(url));
        self.expanded_images.retain(|url| on_screen.contains(url));
    }

    fn images_on_screen(&self) -> HashSet<ImageUrl> {
        let rendered = &self.detail_markdown;
        let in_pulls = self
            .detail
            .value()
            .into_iter()
            .flat_map(|detail| &detail.pull_requests)
            .filter_map(|pull| self.description_of(pull))
            .map(|loaded| &loaded.description);

        std::iter::once(&rendered.description)
            .chain(&rendered.comment_bodies)
            .chain(in_pulls)
            .flat_map(|body| &body.images)
            .map(|image| image.url.clone())
            .collect()
    }

    pub fn begin_detail_access(&mut self, now: Timestamp) -> Option<IssueRef> {
        let target = self.shown.clone()?;

        self.detail
            .begin_access(now, &DETAIL_REFRESH)
            .then(|| target.into())
    }

    pub fn begin_detail(&mut self) -> Option<IssueRef> {
        let target = self.shown.clone()?;
        self.detail.begin();

        Some(target.into())
    }

    pub fn fail_detail(&mut self, target: &IssueRef, error: String) {
        if self.shown.as_ref().is_some_and(|id| target.matches_id(id)) {
            self.detail.fail(error);
        }
    }

    pub fn absorb(&mut self, issues: &[IssueSummary]) {
        self.panels.refresh_queued(issues);

        for kept in self.roots.iter_mut().chain(&mut self.recently_viewed) {
            kept.catch_up(issues);
        }

        let kept_details = self.kept_details.iter_mut().map(|kept| &mut kept.detail);

        for relative in self
            .detail
            .value_mut()
            .into_iter()
            .chain(kept_details)
            .flat_map(IssueDetail::family_mut)
        {
            relative.catch_up(issues);
        }

        let wanted: Vec<IssueNumber> = self
            .panels
            .sources()
            .into_iter()
            .filter_map(|source| match source {
                Source::Tree(number) => Some(number),
                _ => None,
            })
            .collect();

        for issue in issues {
            let is_root = wanted
                .iter()
                .any(|number| number.to_string() == issue.identifier);

            if is_root && self.roots.iter().all(|root| root.id != issue.id) {
                self.roots.push(self.newest(issue.clone()));
            }
        }
    }

    pub fn detail(&self) -> &Remote<IssueDetail> {
        &self.detail
    }

    pub fn cancel_in_flight(&mut self) {
        let Self {
            session,
            feeds,
            inbox,
            marks: _,
            panels: _,
            shown: _,
            detail,
            detail_markdown: _,
            kept_details: _,
            roots: _,
            states,
            members,
            saved_views,
            view_preferences: _,
            teams,
            recently_viewed: _,
            images,
            expanded_images: _,
            pulls: _,
        } = self;

        session.cancel();
        detail.cancel();
        inbox.cancel();
        saved_views.cancel();
        teams.cancel();

        for feed in feeds.values_mut() {
            feed.cancel();
        }

        for states in states.values_mut() {
            states.cancel();
        }

        for members in members.values_mut() {
            members.cancel();
        }

        for image in images.values_mut() {
            image.cancel();
        }

        self.note_inbox_loads();
    }

    pub fn detail_markdown(&self) -> &RenderedDetail {
        &self.detail_markdown
    }

    pub fn pull(&self, address: &PullAddress) -> Option<&Remote<LoadedPull>> {
        self.pulls.get(address)
    }

    pub fn description_of(&self, pull: &PullRequest) -> Option<&LoadedPull> {
        self.pull(&pull.on_github()?)?
            .value()
            .filter(|loaded| !loaded.description.lines.is_empty())
    }

    pub fn begin_pull(&mut self, address: &PullAddress, now: Timestamp) -> bool {
        self.pulls
            .get_or_default(address)
            .begin_access(now, &PULL_REFRESH)
    }

    pub fn reload_pull(&mut self, address: &PullAddress) -> bool {
        let cell = self.pulls.get_or_default(address);
        let is_idle = !cell.in_flight();

        if is_idle {
            cell.begin();
        }

        is_idle
    }

    pub fn settle_pull(
        &mut self,
        address: &PullAddress,
        outcome: Result<PullDetails, PullFailure>,
        now: Timestamp,
    ) {
        let Some(cell) = self.pulls.get_mut(address) else {
            return;
        };

        match outcome {
            Ok(details) => {
                let description = markdown::render(&details.body, Style::default());
                cell.set(
                    LoadedPull {
                        details,
                        description,
                    },
                    now,
                );
            }
            Err(failure) => cell.fail(failure.to_string()),
        }
    }

    pub fn pulls_in_flight(&self) -> bool {
        self.pulls.iter().any(|(_, cell)| cell.in_flight())
    }

    pub fn images_in_flight(&self) -> bool {
        self.images
            .iter()
            .any(|(_, cell)| cell.in_flight() || cell.value().is_some_and(Loaded::is_encoding))
    }

    pub fn claim_encode(&mut self, drawn: &DrawnImage) -> Option<EncodeImage> {
        let request = self
            .images
            .get_mut(&drawn.url)?
            .value_mut()?
            .claim(drawn.size)?;

        Some(EncodeImage {
            url: drawn.url.clone(),
            request,
        })
    }

    pub fn settle_encode(
        &mut self,
        url: &ImageUrl,
        size: Size,
        encoded: Result<Encoded, EncodeFailure>,
    ) {
        let Some(loaded) = self.images.get_mut(url).and_then(Remote::value_mut) else {
            return;
        };

        match encoded {
            Ok(encoded) => loaded.set_encoded(encoded),
            Err(failure) => loaded.encode_failed(size, failure),
        }
    }

    pub fn loading_images(&self) -> Vec<ImageUrl> {
        self.images
            .iter()
            .filter(|(_, cell)| cell.in_flight())
            .map(|(url, _)| url.clone())
            .collect()
    }

    pub fn expanded_images(&self) -> &HashSet<ImageUrl> {
        &self.expanded_images
    }

    pub fn toggle_images(&mut self, urls: &[ImageUrl]) -> bool {
        let expanding = urls.iter().any(|url| !self.expanded_images.contains(url));

        for url in urls {
            if expanding {
                self.expanded_images.insert(url.clone());
            } else {
                self.expanded_images.remove(url);
            }
        }

        expanding
    }

    pub fn image(&self, url: &ImageUrl) -> Option<&Remote<Loaded>> {
        self.images.get(url)
    }

    pub fn set_image(&mut self, url: &ImageUrl, loaded: Loaded, now: Timestamp) {
        if let Some(cell) = self.images.get_mut(url) {
            cell.set(loaded, now);
        }
    }

    pub fn begin_image(&mut self, url: &ImageUrl, now: Timestamp) -> bool {
        if !self.images_on_screen().contains(url) {
            return false;
        }

        self.images
            .get_or_default(url)
            .begin_access(now, &IMAGE_REFRESH)
    }

    pub fn fail_image(&mut self, url: &ImageUrl, error: String) {
        if let Some(cell) = self.images.get_mut(url) {
            cell.fail(error);
        }
    }

    pub fn images(&self) -> &ImageStore {
        &self.images
    }
}

impl WorkspaceData {
    pub fn views(&self) -> &[SavedView] {
        self.saved_views.value().map_or(&[], Vec::as_slice)
    }

    pub fn view_for(&self, source: &Source) -> Option<&SavedView> {
        match source {
            Source::View(handle) => self.views().iter().find(|view| handle.matches(view)),
            _ => None,
        }
    }

    pub fn root_of(&self, source: &Source) -> Option<&IssueSummary> {
        let Source::Tree(number) = source else {
            return None;
        };
        let identifier = number.to_string();

        self.known_issues()
            .find(|issue| issue.identifier == identifier)
    }

    pub fn known_issues(&self) -> impl Iterator<Item = &IssueSummary> {
        self.roots
            .iter()
            .chain(self.feeds.iter().flat_map(|(_, feed)| feed.items()))
            .chain(self.inbox.items().iter().filter_map(|n| n.issue.as_ref()))
            .chain(&self.recently_viewed)
            .chain(&self.panels.memory().queue)
    }

    pub fn newest(&self, mut issue: IssueSummary) -> IssueSummary {
        let detail = self
            .detail
            .value()
            .filter(|detail| detail.id == issue.id)
            .map(IssueSummary::from_detail);
        issue.catch_up(self.known_issues().chain(&detail));

        issue
    }

    pub fn parents(&self) -> Vec<&ParentIssue> {
        let mut parents: Vec<&ParentIssue> = Vec::new();

        for parent in self
            .known_issues()
            .filter_map(|issue| issue.parent.as_ref())
        {
            if !parents.iter().any(|known| known.id == parent.id) {
                parents.push(parent);
            }
        }

        parents.sort_by(|a, b| a.identifier.cmp(&b.identifier));

        parents
    }

    pub fn feed_key(&self, source: &Source) -> Option<FeedKey> {
        match source {
            Source::Inbox | Source::Recent => None,
            Source::Queue => {
                let ids: Vec<IssueId> = self
                    .panels
                    .memory()
                    .queue
                    .iter()
                    .map(|issue| issue.id.clone())
                    .collect();

                NonEmpty::from_vec(ids).map(|ids| FeedKey::Issues(IssueFilter::Ids(ids)))
            }
            Source::View(_) => self
                .view_for(source)
                .map(|view| FeedKey::View(view.id.clone())),
            Source::Tree(number) => Some(FeedKey::Issues(IssueFilter::under(number.clone()))),
            Source::Search(text) => Some(FeedKey::Search(text.clone())),
            Source::Filter(query) => Some(FeedKey::Issues(query.filter().clone())),
        }
    }

    pub fn feed_for(&self, source: &Source) -> Option<&Feed<IssueSummary>> {
        self.feeds.get(&self.feed_key(source)?)
    }

    pub fn issues_in(&self, source: &Source) -> &[IssueSummary] {
        match source {
            Source::Inbox => &[],
            Source::Queue => &self.panels.memory().queue,
            Source::Recent => &self.recently_viewed,
            Source::View(_) | Source::Tree(_) | Source::Search(_) | Source::Filter(_) => {
                self.feed_for(source).map_or(&[], |feed| feed.items())
            }
        }
    }

    pub fn status_of(&self, source: &Source) -> CacheStatus {
        match source {
            Source::Inbox => self.inbox.status(),
            Source::Queue | Source::Recent => CacheStatus::Ready,
            Source::View(_) if self.view_for(source).is_none() => match self.saved_views.status() {
                CacheStatus::Ready => CacheStatus::Failed(LOST_VIEW.into()),
                other => other,
            },
            Source::View(_) | Source::Tree(_) | Source::Search(_) | Source::Filter(_) => self
                .feed_for(source)
                .map_or(CacheStatus::Idle, |feed| feed.status()),
        }
    }

    pub fn is_truncated(&self, source: &Source) -> bool {
        match source {
            Source::Inbox => self.inbox.truncated(),
            Source::Queue | Source::Recent => false,
            Source::View(_) | Source::Tree(_) | Source::Search(_) | Source::Filter(_) => {
                self.feed_for(source).is_some_and(|feed| feed.truncated())
            }
        }
    }

    pub fn title_of(&self, tab: &Tab) -> String {
        if let Some(name) = &tab.name {
            return name.clone();
        }

        match &tab.show {
            Source::Inbox => "Inbox".into(),
            Source::Queue => "Queue".into(),
            Source::Recent => "Recently viewed".into(),
            Source::Search(text) => format!("\"{text}\""),
            Source::View(_) => self
                .view_for(&tab.show)
                .map_or_else(|| tab.show.to_string(), |view| view.name.clone()),
            Source::Tree(number) => self
                .root_of(&tab.show)
                .and_then(|root| root.title.clone())
                .unwrap_or_else(|| number.to_string()),
            Source::Filter(query) if *query == Query::assigned_to_me() => "Assigned".into(),
            Source::Filter(query) if *query == Query::assigned_to_me_this_cycle() => {
                "My cycle".into()
            }
            Source::Filter(_) => tab.show.to_string(),
        }
    }

    pub fn unread(&self) -> HashSet<TargetRef<'_>> {
        let wanted: HashMap<TargetRef<'_>, bool> = self
            .marks
            .wanted()
            .map(|(target, read)| (target.into(), read))
            .collect();

        self.inbox
            .items()
            .iter()
            .map(|item| (item.target_ref(), item.is_read))
            .filter(|(target, is_read)| !wanted.get(target).copied().unwrap_or(*is_read))
            .map(|(target, _)| target)
            .collect()
    }

    pub fn is_unread(&self, id: &IssueId) -> bool {
        self.unread().contains(&TargetRef::Issue(id))
    }

    pub fn latest_about(&self, id: &IssueId) -> Option<&NotificationItem> {
        self.inbox
            .items()
            .iter()
            .filter(|item| item.issue.as_ref().is_some_and(|issue| issue.id == *id))
            .min_by_key(|item| std::cmp::Reverse(item.created_at))
    }

    pub fn resend_marks(&mut self) -> Vec<(NotificationTarget, bool)> {
        self.marks.resend()
    }

    pub fn begin_mark(&mut self, target: &NotificationTarget, read: bool) -> bool {
        self.marks.want(target, read)
    }

    pub fn confirm_mark(&mut self, target: &NotificationTarget) -> Option<bool> {
        let confirmed = self.marks.confirm(target, self.inbox.in_flight())?;

        for item in self.inbox.items_mut() {
            if item.target() == *target {
                item.is_read = confirmed.read;
            }
        }

        confirmed.send_next
    }

    pub fn fail_mark(&mut self, target: &NotificationTarget) {
        self.marks.fail(target);
        self.inbox.mark_stale();
    }

    pub fn hold_mark(&mut self, target: &NotificationTarget) {
        self.marks.hold(target);
    }

    pub fn drop_held_marks(&mut self) -> bool {
        let dropped = self.marks.drop_held();

        if dropped {
            self.inbox.mark_stale();
        }

        dropped
    }

    pub fn apply_inbox(
        &mut self,
        request: &FeedRequest,
        mut page: Page<NotificationItem>,
        now: Timestamp,
    ) -> bool {
        for item in &mut page.items {
            if let Some(read) = self.marks.outran_a_load(&item.target()) {
                item.is_read = read;
            }
        }

        let applied = self.inbox.apply(request, page, now);
        self.note_inbox_loads();

        applied
    }

    pub fn fail_inbox(&mut self, error: String) {
        self.inbox.fail(error);
        self.note_inbox_loads();
    }

    fn note_inbox_loads(&mut self) {
        if !self.inbox.in_flight() {
            self.marks.loads_finished();
        }
    }
}

impl Default for WorkspaceData {
    fn default() -> Self {
        Self::new()
    }
}
