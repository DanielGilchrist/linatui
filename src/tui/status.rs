use std::fmt;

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
    NeedOpenIssue,
    ConnectingWorkspace,
    AwaitingBrowser,
    WorkspaceRemoved,
    NotSaved,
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
            Status::NoComments => "No comments to reply to",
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
            Status::NeedHighlightedIssue => "Highlight an issue first",
            Status::NeedOpenIssue => "Open the issue first (enter)",
            Status::ConnectingWorkspace => "Connecting…",
            Status::AwaitingBrowser => "Waiting for browser sign-in…",
            Status::WorkspaceRemoved => "Workspace removed",
            Status::NotSaved => "Passed with --api-key, so there is nothing saved to remove",
            Status::ProblemsCleared => "Problems cleared",
            Status::CopiedDetails => "Copied problem details to clipboard",
            Status::Error(message) => return f.write_str(message),
        };
        f.write_str(text)
    }
}
