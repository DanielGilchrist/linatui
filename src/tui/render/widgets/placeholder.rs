use ratatui::text::{Line, Span};

use super::super::theme;
use crate::tui::cache::CacheStatus;
use crate::tui::spinner::Spinner;

pub struct PlaceholderText {
    pub empty: &'static str,
    pub loading: &'static str,
}

pub fn placeholder(
    status: Option<CacheStatus>,
    text: PlaceholderText,
    spinner: Spinner,
) -> Line<'static> {
    match status {
        Some(CacheStatus::Failed(reason)) => Line::from(Span::styled(
            format!("{reason}  ·  r to retry"),
            theme::error(),
        )),
        Some(CacheStatus::Ready) => Line::from(Span::styled(text.empty.to_string(), theme::dim())),
        None | Some(CacheStatus::Idle | CacheStatus::Loading | CacheStatus::Revalidating) => {
            Line::from(Span::styled(
                format!("{spinner}  {}", text.loading),
                theme::dim(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts() -> PlaceholderText {
        PlaceholderText {
            empty: "nothing here",
            loading: "Loading…",
        }
    }

    fn content(line: &Line) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    #[test]
    fn failed_shows_the_reason_in_error_style() -> Result<(), &'static str> {
        let line = placeholder(
            Some(CacheStatus::Failed("boom".into())),
            texts(),
            Spinner::default(),
        );
        assert_eq!(content(&line), "boom  ·  r to retry");
        assert_eq!(line.spans.first().ok_or("no spans")?.style, theme::error());

        Ok(())
    }

    #[test]
    fn ready_but_empty_shows_the_empty_text() -> Result<(), &'static str> {
        let line = placeholder(Some(CacheStatus::Ready), texts(), Spinner::default());
        assert_eq!(content(&line), "nothing here");
        assert_eq!(line.spans.first().ok_or("no spans")?.style, theme::dim());

        Ok(())
    }

    #[test]
    fn loading_and_absent_show_the_spinner_and_loading_text() {
        for status in [
            None,
            Some(CacheStatus::Loading),
            Some(CacheStatus::Revalidating),
        ] {
            let line = placeholder(status, texts(), Spinner::default());
            assert!(
                content(&line).ends_with("Loading…"),
                "expected loading text, got {}",
                content(&line)
            );
        }
    }
}
