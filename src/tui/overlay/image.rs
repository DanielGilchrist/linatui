use std::collections::VecDeque;

use crate::api::ImageUrl;
use crate::tui::focus::Direction;

pub struct ImageView {
    before: VecDeque<ImageUrl>,
    current: ImageUrl,
    after: VecDeque<ImageUrl>,
}

impl ImageView {
    pub fn open(urls: Vec<ImageUrl>) -> Option<Self> {
        let mut after = VecDeque::from(urls);
        let current = after.pop_front()?;

        Some(Self {
            before: VecDeque::new(),
            current,
            after,
        })
    }

    pub fn url(&self) -> &ImageUrl {
        &self.current
    }

    pub fn position(&self) -> (usize, usize) {
        let position = self.before.len().saturating_add(1);

        (position, position.saturating_add(self.after.len()))
    }

    pub fn step(&mut self, direction: Direction) {
        match direction {
            Direction::Next => match self.after.pop_front() {
                Some(next) => {
                    let left = std::mem::replace(&mut self.current, next);
                    self.before.push_back(left);
                }
                None => {
                    if let Some(first) = self.before.pop_front() {
                        let last = std::mem::replace(&mut self.current, first);
                        self.after = std::mem::take(&mut self.before);
                        self.after.push_back(last);
                    }
                }
            },
            Direction::Prev => match self.before.pop_back() {
                Some(previous) => {
                    let right = std::mem::replace(&mut self.current, previous);
                    self.after.push_front(right);
                }
                None => {
                    if let Some(last) = self.after.pop_back() {
                        let first = std::mem::replace(&mut self.current, last);
                        self.before = std::mem::take(&mut self.after);
                        self.before.push_front(first);
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gallery(names: &[&str]) -> Result<ImageView, String> {
        let urls = names
            .iter()
            .map(|name| {
                ImageUrl::parse(&format!("https://uploads.linear.app/{name}"))
                    .ok_or_else(|| format!("{name} is not a valid upload url"))
            })
            .collect::<Result<Vec<_>, _>>()?;

        ImageView::open(urls).ok_or_else(|| "an empty gallery".to_string())
    }

    fn current(view: &ImageView) -> Option<String> {
        view.url().as_str().rsplit('/').next().map(str::to_string)
    }

    #[test]
    fn the_gallery_wraps_in_both_directions() -> Result<(), String> {
        let mut view = gallery(&["a", "b", "c"])?;

        assert_eq!(
            (current(&view), view.position()),
            (Some("a".into()), (1, 3))
        );

        view.step(Direction::Prev);
        assert_eq!(
            (current(&view), view.position()),
            (Some("c".into()), (3, 3))
        );

        view.step(Direction::Next);
        assert_eq!(
            (current(&view), view.position()),
            (Some("a".into()), (1, 3))
        );

        view.step(Direction::Next);
        view.step(Direction::Next);
        view.step(Direction::Next);
        assert_eq!(
            (current(&view), view.position()),
            (Some("a".into()), (1, 3))
        );

        let mut single = gallery(&["only"])?;
        single.step(Direction::Next);
        single.step(Direction::Prev);
        assert_eq!(
            (current(&single), single.position()),
            (Some("only".into()), (1, 1))
        );

        assert!(ImageView::open(Vec::new()).is_none());

        Ok(())
    }
}
