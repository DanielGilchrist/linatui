use thiserror::Error;

use crate::APP_NAME;

const ERROR_BODY_SNIPPET: usize = 200;

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("network request to Linear failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Linear returned HTTP {status}{}", detail(.body))]
    Status { status: u16, body: String },
    #[error("Linear rejected the {credential}")]
    Rejected {
        credential: String,
        status: u16,
        body: String,
    },
    #[error("${0} is not set")]
    UnsetVariable(String),
    #[error("{0}")]
    Auth(String),
    #[error("Linear returned errors: {}", .0.join("; "))]
    GraphQl(Vec<String>),
    #[error("Linear returned an empty response")]
    Empty,
    #[error("{resource} {id} was not found")]
    NotFound { resource: &'static str, id: String },
}

impl ApiError {
    pub fn is_auth(&self) -> bool {
        match self {
            ApiError::Auth(_) | ApiError::Rejected { .. } | ApiError::UnsetVariable(_) => true,
            ApiError::Status { status, .. } => *status == 401 || *status == 403,
            ApiError::GraphQl(messages) => messages
                .iter()
                .any(|message| message.to_lowercase().contains("authenticat")),
            ApiError::Http(_) | ApiError::Empty | ApiError::NotFound { .. } => false,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            ApiError::Http(_) => "Couldn't reach Linear".into(),
            ApiError::Status { status, body } => match first_message(body) {
                Some(message) => format!("Linear returned HTTP {status}: {message}"),
                None => format!("Linear returned HTTP {status}"),
            },
            ApiError::GraphQl(messages) => match messages.as_slice() {
                [] => "Linear returned an error".into(),
                [only] => only.clone(),
                [first, rest @ ..] => format!("{first} (+{} more)", rest.len()),
            },
            ApiError::Rejected { .. }
            | ApiError::UnsetVariable(_)
            | ApiError::Auth(_)
            | ApiError::Empty
            | ApiError::NotFound { .. } => self.to_string(),
        }
    }

    pub fn detail(&self) -> Option<String> {
        match self {
            ApiError::Http(error) => Some(source_chain(error)),
            ApiError::Status { status, body } | ApiError::Rejected { status, body, .. } => {
                let headline = match first_message(body) {
                    Some(message) => format!("HTTP {status} · {message}"),
                    None => format!("HTTP {status}"),
                };

                Some(format!("{headline}\n\n{}", pretty(body)))
            }
            ApiError::UnsetVariable(name) => Some(format!(
                "This workspace reads its API key from ${name}, which is empty or missing in the \
                 environment {APP_NAME} was started from. Export it and restart, or switch to \
                 another workspace."
            )),
            ApiError::GraphQl(messages) if messages.len() > 1 => Some(messages.join("\n")),
            ApiError::GraphQl(_)
            | ApiError::Auth(_)
            | ApiError::Empty
            | ApiError::NotFound { .. } => None,
        }
    }
}

fn first_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let error = value.get("errors")?.get(0)?;

    error
        .pointer("/extensions/userPresentableMessage")
        .or_else(|| error.get("message"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
}

fn pretty(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| serde_json::to_string_pretty(&value).ok())
        .unwrap_or_else(|| body.trim().to_string())
}

fn source_chain(error: &dyn std::error::Error) -> String {
    let mut lines = vec![error.to_string()];
    let mut source = error.source();

    while let Some(cause) = source {
        lines.push(format!("caused by: {cause}"));
        source = cause.source();
    }

    lines.join("\n")
}

fn detail(body: &str) -> String {
    let trimmed = body.trim();

    if trimmed.is_empty() {
        return String::new();
    }

    let snippet: String = trimmed.chars().take(ERROR_BODY_SNIPPET).collect();

    format!(": {snippet}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_errors_are_recognised() {
        assert!(ApiError::Auth("expired".into()).is_auth());
        assert!(ApiError::Status {
            status: 401,
            body: String::new()
        }
        .is_auth());
        assert!(ApiError::Status {
            status: 403,
            body: String::new()
        }
        .is_auth());
        assert!(ApiError::GraphQl(vec!["Authentication required".into()]).is_auth());
    }

    #[test]
    fn rejections_and_unset_variables_are_auth_errors() {
        assert!(ApiError::UnsetVariable("WORK_KEY".into()).is_auth());
        assert!(ApiError::Rejected {
            credential: "API key".into(),
            status: 401,
            body: String::new()
        }
        .is_auth());
    }

    #[test]
    fn a_status_summary_pulls_the_message_out_of_the_body() {
        let error = ApiError::Status {
            status: 400,
            body: r#"{"errors":[{"message":"Bad","extensions":{"userPresentableMessage":"Title is required"}}]}"#.into(),
        };

        assert_eq!(
            error.summary(),
            "Linear returned HTTP 400: Title is required"
        );
    }

    #[test]
    fn a_rejection_keeps_the_whole_body_in_its_detail() {
        let body = r#"{"errors":[{"message":"Authentication required, not authenticated"}]}"#;
        let error = ApiError::Rejected {
            credential: "key in $WORK_KEY".into(),
            status: 401,
            body: body.into(),
        };

        assert_eq!(error.summary(), "Linear rejected the key in $WORK_KEY");
        let detail = error.detail().unwrap_or_default();
        assert!(detail.starts_with("HTTP 401 · Authentication required, not authenticated\n"));
    }

    #[test]
    fn non_auth_errors_are_not_flagged() {
        assert!(!ApiError::Status {
            status: 500,
            body: String::new()
        }
        .is_auth());
        assert!(!ApiError::Empty.is_auth());
        assert!(!ApiError::GraphQl(vec!["rate limited".into()]).is_auth());
    }
}
