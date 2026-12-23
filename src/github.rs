use std::collections::BTreeMap;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use pulldown_cmark::{Event, Parser, Tag};
use serde::{de::DeserializeOwned, Deserialize};

use crate::api::{PullRequestState, Timestamp};

const PATIENCE: Duration = Duration::from_secs(20);
const NEEDS_SIGN_IN: i32 = 4;
const FIELDS: &str = "title,body,author,baseRefName,headRefName,state,isDraft,mergeable,\
reviews,reviewRequests,additions,deletions,changedFiles,updatedAt";
const CHECK_FIELDS: &str = "name,state";
const NO_CHECKS: &str = "no checks reported";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PullAddress(String);

impl PullAddress {
    pub fn parse(url: &str) -> Option<Self> {
        let path = url.strip_prefix("https://github.com/")?;
        let mut parts = path.split('/');
        let (owner, repository) = (parts.next()?, parts.next()?);
        let is_name = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        };

        if parts.next()? != "pull" || !is_name(owner) || !is_name(repository) {
            return None;
        }

        let number: u64 = parts.next()?.split(['?', '#']).next()?.parse().ok()?;

        Some(Self(format!(
            "https://github.com/{owner}/{repository}/pull/{number}"
        )))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullDetails {
    pub title: String,
    pub body: String,
    pub author: String,
    pub base: String,
    pub head: String,
    pub state: PullRequestState,
    pub has_conflicts: bool,
    pub approved_by: Vec<String>,
    pub changes_requested_by: Vec<String>,
    pub waiting_on: Vec<String>,
    pub checks: Result<Checks, PullFailure>,
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: usize,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checks {
    pub passed: usize,
    pub running: usize,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PullFailure {
    #[error("Install gh to see more here")]
    NotInstalled,
    #[error("Run gh auth login to see more here")]
    SignedOut,
    #[error("GitHub took too long to answer")]
    TimedOut,
    #[error("Not connected")]
    Offline,
    #[error("Couldn't read what gh sent")]
    Unreadable,
    #[error("{0}")]
    Refused(String),
}

pub async fn fetch(program: &str, address: &PullAddress) -> Result<PullDetails, PullFailure> {
    let (viewed, checked) = tokio::join!(
        ask(program, "view", address, FIELDS),
        ask(program, "checks", address, CHECK_FIELDS)
    );

    let reply: Reply = parse(&viewed?)?;

    Ok(reply.with_checks(read_checks(checked)))
}

async fn ask(
    program: &str,
    about: &str,
    address: &PullAddress,
    fields: &str,
) -> Result<Vec<u8>, PullFailure> {
    let asked = tokio::process::Command::new(program)
        .args(["pr", about, address.as_str(), "--json", fields])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output();

    match tokio::time::timeout(PATIENCE, asked).await {
        Err(_) => Err(PullFailure::TimedOut),
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(PullFailure::NotInstalled)
        }
        Ok(Err(error)) => Err(PullFailure::Refused(format!("Couldn't run gh: {error}"))),
        Ok(Ok(output)) if output.status.success() => Ok(output.stdout),
        Ok(Ok(output)) => Err(refusal(output.status, &output.stderr)),
    }
}

fn read_checks(checked: Result<Vec<u8>, PullFailure>) -> Result<Checks, PullFailure> {
    match checked {
        Ok(json) => parse::<Vec<Check>>(&json).map(Checks::of),
        Err(PullFailure::Refused(said)) if said.starts_with(NO_CHECKS) => Ok(Checks::default()),
        Err(failure) => Err(failure),
    }
}

fn refusal(status: ExitStatus, stderr: &[u8]) -> PullFailure {
    if status.code() == Some(NEEDS_SIGN_IN) {
        return PullFailure::SignedOut;
    }

    let said = String::from_utf8_lossy(stderr);

    PullFailure::Refused(
        said.lines()
            .find(|line| !line.trim().is_empty())
            .map_or_else(|| "gh ended with an error".to_string(), str::to_string),
    )
}

fn parse<T: DeserializeOwned>(json: &[u8]) -> Result<T, PullFailure> {
    serde_json::from_slice(json).map_err(|_| PullFailure::Unreadable)
}

fn without_comments(body: &str) -> String {
    let html = Parser::new(body)
        .into_offset_iter()
        .filter_map(|(event, range)| match event {
            Event::Start(Tag::HtmlBlock) | Event::InlineHtml(_) => Some(range),
            _ => None,
        });
    let mut kept = String::new();
    let mut from = 0;

    for range in html {
        let (before, block) = (body.get(from..range.start), body.get(range.clone()));
        kept.push_str(before.unwrap_or_default());

        let mut rest = block.unwrap_or_default();
        while let Some((shown, comment)) = rest.split_once("<!--") {
            kept.push_str(shown);
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
        }
        kept.push_str(rest);
        from = range.end;
    }

    kept.push_str(body.get(from..).unwrap_or_default());
    kept.trim().to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reply {
    title: String,
    body: String,
    author: Author,
    base_ref_name: String,
    head_ref_name: String,
    state: ReplyState,
    is_draft: bool,
    mergeable: Mergeable,
    reviews: Option<Vec<Review>>,
    review_requests: Option<Vec<Reviewer>>,
    additions: u64,
    deletions: u64,
    changed_files: usize,
    updated_at: String,
}

#[derive(Deserialize)]
struct Author {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum ReplyState {
    Open,
    Closed,
    Merged,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Mergeable {
    Conflicting,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Review {
    author: Author,
    state: Verdict,
    submitted_at: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Verdict {
    Approved,
    ChangesRequested,
    Dismissed,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum Reviewer {
    User {
        login: String,
    },
    Team {
        name: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Check {
    name: String,
    state: String,
}

enum CheckOutcome {
    Passed,
    Ignored,
    Failed,
    Running,
}

impl CheckOutcome {
    fn of(word: &str) -> Self {
        match word {
            "SUCCESS" | "NEUTRAL" => CheckOutcome::Passed,
            "SKIPPED" | "STALE" => CheckOutcome::Ignored,
            "FAILURE" | "ERROR" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED"
            | "STARTUP_FAILURE" => CheckOutcome::Failed,
            _ => CheckOutcome::Running,
        }
    }
}

impl Checks {
    fn of(checks: Vec<Check>) -> Self {
        let mut found = Self::default();

        for Check { name, state } in checks {
            match CheckOutcome::of(&state) {
                CheckOutcome::Passed => found.passed += 1,
                CheckOutcome::Running => found.running += 1,
                CheckOutcome::Failed => found.failed.push(name),
                CheckOutcome::Ignored => {}
            }
        }

        found.failed.sort();

        found
    }
}

fn standing_verdicts(mut reviews: Vec<Review>) -> BTreeMap<String, Verdict> {
    reviews.sort_by(|a, b| a.submitted_at.cmp(&b.submitted_at));

    reviews
        .into_iter()
        .filter(|review| review.state != Verdict::Other)
        .map(|review| (review.author.login, review.state))
        .collect()
}

impl Reply {
    fn with_checks(self, checks: Result<Checks, PullFailure>) -> PullDetails {
        let state = match self.state {
            ReplyState::Open if self.is_draft => PullRequestState::Draft,
            ReplyState::Open => PullRequestState::Open,
            ReplyState::Closed => PullRequestState::Closed,
            ReplyState::Merged => PullRequestState::Merged,
        };
        let verdicts = standing_verdicts(self.reviews.unwrap_or_default());
        let by = |verdict: Verdict| -> Vec<String> {
            verdicts
                .iter()
                .filter(|(_, given)| **given == verdict)
                .map(|(login, _)| login.clone())
                .collect()
        };

        PullDetails {
            has_conflicts: matches!(state, PullRequestState::Open | PullRequestState::Draft)
                && self.mergeable == Mergeable::Conflicting,
            approved_by: by(Verdict::Approved),
            changes_requested_by: by(Verdict::ChangesRequested),
            waiting_on: self
                .review_requests
                .unwrap_or_default()
                .into_iter()
                .filter_map(|reviewer| match reviewer {
                    Reviewer::User { login } => Some(login),
                    Reviewer::Team { name } => Some(name),
                    Reviewer::Other => None,
                })
                .collect(),
            checks,
            title: self.title,
            body: without_comments(&self.body),
            author: self.author.login,
            base: self.base_ref_name,
            head: self.head_ref_name,
            state,
            additions: self.additions,
            deletions: self.deletions,
            changed_files: self.changed_files,
            updated_at: self.updated_at.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const REPLY: &str = r#"{
        "title": "Replace the flue damper", "body": "Fits a **new** damper.",
        "author": {"login": "ash"}, "baseRefName": "main", "headRefName": "flue-damper",
        "state": "OPEN", "isDraft": false, "mergeable": "CONFLICTING",
        "reviews": [
            {"author": {"login": "misty"}, "state": "APPROVED", "submittedAt": "2026-07-17T01:00:00Z"},
            {"author": {"login": "brock"}, "state": "APPROVED", "submittedAt": "2026-07-17T01:00:00Z"},
            {"author": {"login": "brock"}, "state": "CHANGES_REQUESTED", "submittedAt": "2026-07-17T02:00:00Z"},
            {"author": {"login": "brock"}, "state": "COMMENTED", "submittedAt": "2026-07-17T03:00:00Z"},
            {"author": {"login": "jessie"}, "state": "CHANGES_REQUESTED", "submittedAt": "2026-07-17T01:00:00Z"},
            {"author": {"login": "jessie"}, "state": "DISMISSED", "submittedAt": "2026-07-17T02:00:00Z"},
            {"author": {"login": "gary"}, "state": "COMMENTED", "submittedAt": "2026-07-17T01:00:00Z"}
        ],
        "reviewRequests": [
            {"__typename": "User", "login": "oak"},
            {"__typename": "Team", "name": "Bakers", "slug": "donuts/bakers"}
        ],
        "additions": 12, "deletions": 3, "changedFiles": 1,
        "updatedAt": "2026-07-17T03:00:00Z"
    }"#;

    #[test]
    fn a_later_comment_does_not_undo_a_verdict_but_a_dismissal_does() -> TestResult {
        let details = parse::<Reply>(REPLY.as_bytes())?.with_checks(Ok(Checks::default()));

        assert_eq!(details.approved_by, ["misty"]);
        assert_eq!(details.changes_requested_by, ["brock"]);
        assert_eq!(details.waiting_on, ["oak", "Bakers"]);
        assert!(details.has_conflicts);

        Ok(())
    }

    #[test]
    fn a_failed_check_counts_beside_a_passing_one_of_the_same_name() {
        let json = br#"[
            {"name": "bake", "state": "FAILURE"}, {"name": "bake", "state": "SUCCESS"},
            {"name": "label", "state": "SKIPPED"}, {"name": "old", "state": "STALE"},
            {"name": "deploy", "state": "IN_PROGRESS"}
        ]"#;

        assert_eq!(
            read_checks(Ok(json.to_vec())),
            Ok(Checks {
                passed: 1,
                running: 1,
                failed: vec!["bake".into()],
            })
        );
    }

    #[test]
    fn having_no_checks_is_told_apart_from_failing_to_read_them() {
        let refused = |said: &str| Err(PullFailure::Refused(said.into()));

        assert_eq!(
            read_checks(refused("no checks reported on the 'flue-damper' branch")),
            Ok(Checks::default())
        );
        assert_eq!(
            read_checks(refused("unknown flag: --json")),
            Err(PullFailure::Refused("unknown flag: --json".into()))
        );
    }

    #[test]
    fn hidden_template_comments_are_left_out_but_code_is_not() {
        let body = "<!-- Read\r\n\r\nthis first -->\r\nFits a damper.<!-- why? --> Done.\n\n```html\n<!-- kept -->\n```\n\n<details>é</details>";

        assert_eq!(
            without_comments(body),
            "Fits a damper. Done.\n\n```html\n<!-- kept -->\n```\n\n<details>é</details>"
        );
        assert_eq!(without_comments("<!-- never closed"), "");
    }

    #[test]
    fn only_github_pull_requests_are_asked_about() {
        let address = |url| PullAddress::parse(url).map(|address| address.0);
        let plain = Some("https://github.com/dans-donuts/oven/pull/7".to_string());

        for url in [
            "https://github.com/dans-donuts/oven/pull/7",
            "https://github.com/dans-donuts/oven/pull/7/files",
            "https://github.com/dans-donuts/oven/pull/7#discussion_r1",
        ] {
            assert_eq!(address(url), plain, "{url}");
        }

        for url in [
            "https://gitlab.com/dans-donuts/oven/-/merge_requests/7",
            "https://github.com.evil.test/dans-donuts/oven/pull/7",
            "https://evil.test/dans-donuts/oven/pull/7",
            "https://github.com/dans-donuts/oven/pull/new",
            "https://github.com/--help/oven issues/pull/7",
            "--web",
        ] {
            assert_eq!(address(url), None, "{url}");
        }
    }

    #[tokio::test]
    async fn a_missing_gh_and_a_reply_that_is_not_json_are_told_apart() -> TestResult {
        let address =
            PullAddress::parse("https://github.com/dans-donuts/oven/pull/7").ok_or("an address")?;

        assert_eq!(
            fetch("linear-tui-no-such-gh", &address).await,
            Err(PullFailure::NotInstalled)
        );
        assert_eq!(fetch("true", &address).await, Err(PullFailure::Unreadable));
        assert_eq!(
            fetch("false", &address).await,
            Err(PullFailure::Refused("gh ended with an error".into()))
        );

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_signed_out_gh_says_how_to_sign_in() {
        use std::os::unix::process::ExitStatusExt;

        let exit = |code: i32| ExitStatus::from_raw(code << 8);

        assert_eq!(refusal(exit(4), b"To get started"), PullFailure::SignedOut);
        assert_eq!(
            refusal(exit(1), b"\nGraphQL: Could not resolve\nmore"),
            PullFailure::Refused("GraphQL: Could not resolve".into())
        );
    }
}
