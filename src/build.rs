use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Nightly,
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Channel::Stable => "stable",
            Channel::Nightly => "nightly",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {
    Stable {
        version: &'static str,
    },
    Nightly {
        commit: &'static str,
        date: &'static str,
    },
    Checkout {
        commit: Option<&'static str>,
    },
}

pub const THIS: Build = Build::this();

impl Build {
    const fn this() -> Self {
        match (
            option_env!("LINATUI_BUILD_STABLE"),
            option_env!("LINATUI_BUILD_NIGHTLY"),
            option_env!("LINATUI_BUILD_COMMIT"),
        ) {
            (Some(_), None, _) => Build::Stable {
                version: env!("CARGO_PKG_VERSION"),
            },
            (None, Some(date), Some(commit)) => Build::Nightly { commit, date },
            (None, None, commit) => Build::Checkout { commit },
            (Some(_), Some(_), _) | (None, Some(_), None) => {
                panic!("a build is stable, or nightly with a commit, or neither")
            }
        }
    }

    pub fn channel(self) -> Option<Channel> {
        match self {
            Build::Stable { .. } => Some(Channel::Stable),
            Build::Nightly { .. } => Some(Channel::Nightly),
            Build::Checkout { .. } => None,
        }
    }
}

impl fmt::Display for Build {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Build::Stable { version } => f.write_str(version),
            Build::Nightly { commit, date } => write!(f, "nightly ({commit} {date})"),
            Build::Checkout {
                commit: Some(commit),
            } => write!(f, "dev ({commit})"),
            Build::Checkout { commit: None } => f.write_str("dev"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_build_says_what_it_is_and_follows_its_own_channel() {
        let stable = Build::Stable { version: "0.2.0" };
        let nightly = Build::Nightly {
            commit: "337f5dd",
            date: "2026-12-23",
        };
        let checkout = Build::Checkout {
            commit: Some("337f5dd+changes"),
        };

        assert_eq!(stable.to_string(), "0.2.0");
        assert_eq!(nightly.to_string(), "nightly (337f5dd 2026-12-23)");
        assert_eq!(checkout.to_string(), "dev (337f5dd+changes)");
        assert_eq!(Build::Checkout { commit: None }.to_string(), "dev");
        assert_eq!(stable.channel(), Some(Channel::Stable));
        assert_eq!(nightly.channel(), Some(Channel::Nightly));
        assert_eq!(checkout.channel(), None);
    }
}
