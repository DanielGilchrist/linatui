use std::fmt;

use super::focus::Direction;
use crate::api::SortBy;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    NoActiveSearch,
    NothingToSearch,
    NoComments,
    NoImages,
    NotYourComment,
    Cancelled,
    PostingComment,
    SavingComment,
    RecentCleared,
    IssueUpdated,
    CommentPosted,
    CommentEdited,
    CommentDeleted,
    CopiedUrl,
    Applying,
    NeedHighlightedIssue,
    DeadKey(String),
    NoPanel(usize),
    AlreadyInPanels,
    SetupSaved,
    SetupReloaded,
    NothingToUndo,
    TemporaryTab,
    OnlyTab,
    NoSuchTab,
    NoSubIssues,
    NotATicket,
    NothingNew,
    NothingUnread,
    AllSeen,
    Queued(String),
    Unqueued(String),
    QueueSorted(SortBy),
    AtQueueEdge(Direction),
    AtGroupEdge(Direction),
    MainHidden,
    GroupedBy(&'static str),
    SortedBy(SortBy),
    ConnectingWorkspace,
    AwaitingBrowser,
    WorkspaceRemoved,
    NotSaved,
    AlreadyRemoved,
    ProblemsCleared,
    CopiedDetails,
    Error(String),
}

impl Status {
    pub fn is_error(&self) -> bool {
        matches!(self, Status::Error(_))
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Status::NoActiveSearch => "No active search (press /)",
            Status::NothingToSearch => "Nothing to search",
            Status::NoComments => "No comments here",
            Status::NoImages => "Nothing here has an image",
            Status::NotYourComment => "You can only edit or delete your own comments",
            Status::Cancelled => "Cancelled",
            Status::PostingComment => "Posting comment…",
            Status::SavingComment => "Saving comment…",
            Status::RecentCleared => "Recently viewed cleared",
            Status::IssueUpdated => "Issue updated",
            Status::CommentPosted => "Comment posted",
            Status::CommentEdited => "Comment updated",
            Status::CommentDeleted => "Comment deleted",
            Status::CopiedUrl => "Copied issue URL to clipboard",
            Status::Applying => "Applying…",
            Status::NeedHighlightedIssue => "No ticket selected",
            Status::DeadKey(key) => return write!(f, "{key} does nothing here, ? shows what does"),
            Status::NoPanel(number) => return write!(f, "There is no panel {number}"),
            Status::AlreadyInPanels => "Already here",
            Status::SetupSaved => "Saved, Tu undoes it",
            Status::SetupReloaded => "Panels reloaded from the file",
            Status::NothingToUndo => "Nothing to undo",
            Status::TemporaryTab => "p keeps this tab, esc closes it",
            Status::OnlyTab => "This is your only tab",
            Status::NoSuchTab => "That tab isn't here any more",
            Status::NotATicket => "That works on tickets, not pull requests",
            Status::NoSubIssues => "This ticket has no parent or sub-issues",
            Status::NothingNew => "Nothing new",
            Status::NothingUnread => "Nothing unread about this ticket",
            Status::AllSeen => "Marked everything here as seen",
            Status::Queued(identifier) => return write!(f, "{identifier} queued"),
            Status::Unqueued(identifier) => return write!(f, "{identifier} taken off the queue"),
            Status::QueueSorted(sort) => {
                return write!(
                    f,
                    "This tab is sorted by {}, so tickets can't be moved",
                    sort.label()
                )
            }
            Status::AtQueueEdge(Direction::Prev) => "Already first",
            Status::AtQueueEdge(Direction::Next) => "Already last",
            Status::AtGroupEdge(Direction::Prev) => "Already first in its group",
            Status::AtGroupEdge(Direction::Next) => "Already last in its group",
            Status::MainHidden => "The ticket isn't on screen, enter opens it",
            Status::GroupedBy(label) => return write!(f, "Grouped by {label}"),
            Status::SortedBy(sort) => match sort {
                SortBy::Manual => "Shown as listed",
                SortBy::Priority | SortBy::Title | SortBy::Updated => {
                    return write!(f, "Sorted by {}", sort.label())
                }
            },
            Status::ConnectingWorkspace => "Connecting…",
            Status::AwaitingBrowser => "Waiting for browser sign-in…",
            Status::WorkspaceRemoved => "Workspace removed",
            Status::NotSaved => "Passed with --api-key, so there is nothing saved to remove",
            Status::AlreadyRemoved => "Already removed in another running copy",
            Status::ProblemsCleared => "Problems cleared",
            Status::CopiedDetails => "Copied problem details to clipboard",
            Status::Error(message) => return f.write_str(message),
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sort_status_reads_as_a_sentence() {
        let said = |sort| Status::SortedBy(sort).to_string();

        assert_eq!(said(SortBy::Manual), "Shown as listed");
        assert_eq!(said(SortBy::Priority), "Sorted by priority");
        assert_eq!(said(SortBy::Title), "Sorted by title");
        assert_eq!(said(SortBy::Updated), "Sorted by updated");
    }
}
