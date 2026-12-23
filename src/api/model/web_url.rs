use std::fmt;

use reqwest::Url;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct WebUrl(Url);

#[derive(Debug, thiserror::Error)]
#[error("not a web address")]
pub struct NotAWebAddress;

impl WebUrl {
    pub fn parse(raw: &str) -> Option<Self> {
        Url::parse(raw).ok().and_then(Self::from_url)
    }

    pub fn from_url(url: Url) -> Option<Self> {
        (matches!(url.scheme(), "http" | "https") && url.has_host()).then_some(Self(url))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn path(&self) -> &str {
        self.0.path()
    }
}

impl fmt::Display for WebUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for WebUrl {
    type Error = NotAWebAddress;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw).ok_or(NotAWebAddress)
    }
}

impl From<WebUrl> for String {
    fn from(url: WebUrl) -> Self {
        url.0.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_accepted() {
        for raw in [
            "https://github.com/dans-donuts/oven/pull/7",
            "http://git.example/oven/-/merge_requests/7",
        ] {
            assert_eq!(
                WebUrl::parse(raw).map(String::from).as_deref(),
                Some(raw),
                "{raw}"
            );
        }

        for raw in [
            "file:///Applications/Calculator.app/pull/7",
            "/Applications/Calculator.app/pull/7",
            "-a/pull/7",
            "ssh://host/pull/7",
            "javascript:alert(1)//pull/7",
            "",
        ] {
            assert!(WebUrl::parse(raw).is_none(), "{raw}");
        }
    }
}
