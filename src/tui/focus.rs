use std::num::NonZeroUsize;

use ratatui::widgets::ListState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Ticket,
    Conversation,
}

impl Face {
    pub fn other(self) -> Self {
        match self {
            Face::Ticket => Face::Conversation,
            Face::Conversation => Face::Ticket,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    List,
    Main(Face),
    Related,
}

impl Focus {
    pub fn face(self) -> Option<Face> {
        match self {
            Focus::List => None,
            Focus::Main(face) => Some(face),
            Focus::Related => Some(Face::Conversation),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scroll {
    #[default]
    Top,
    At(usize),
    Bottom,
}

impl Scroll {
    pub fn resolve(self, max: usize) -> usize {
        match self {
            Scroll::Top => 0,
            Scroll::At(row) => row.min(max),
            Scroll::Bottom => max,
        }
    }

    pub fn line(self) -> Option<usize> {
        match self {
            Scroll::Top => Some(0),
            Scroll::At(row) => Some(row),
            Scroll::Bottom => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Prev,
    Next,
}

impl Direction {
    pub fn reversed(self) -> Self {
        match self {
            Direction::Prev => Direction::Next,
            Direction::Next => Direction::Prev,
        }
    }

    pub fn wrap(self, index: usize, len: NonZeroUsize) -> usize {
        let len = len.get();

        match self {
            Direction::Next => (index + 1) % len,
            Direction::Prev => (index + len - 1) % len,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    Keep,
    NewestComment,
}

pub fn scrolled(scroll: Scroll, step: usize, direction: Direction, max: usize) -> Scroll {
    match direction {
        Direction::Next => match scroll {
            Scroll::Top => Scroll::At(step.min(max)),
            Scroll::At(row) => Scroll::At((row + step).min(max)),
            Scroll::Bottom => Scroll::Bottom,
        },
        Direction::Prev => match scroll {
            Scroll::Top => Scroll::Top,
            Scroll::At(row) if row <= step => Scroll::Top,
            Scroll::At(row) => Scroll::At(row - step),
            Scroll::Bottom => Scroll::At(max.saturating_sub(step)),
        },
    }
}

pub fn navigate_list(state: &mut ListState, len: usize, direction: Direction) {
    let Some(len) = NonZeroUsize::new(len) else {
        return;
    };

    let index = match state.selected() {
        Some(current) => direction.wrap(current, len),
        None => 0,
    };

    state.select(Some(index));
}

pub fn select_edge(state: &mut ListState, len: usize, edge: Edge) {
    if len == 0 {
        return;
    }

    state.select(Some(match edge {
        Edge::Bottom => len - 1,
        Edge::Top => 0,
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_past_the_bottom_does_not_bank_rows() {
        let max = 10;
        let mut scroll = Scroll::At(8);

        for _ in 0..3 {
            scroll = scrolled(scroll, 3, Direction::Next, max);
        }

        assert_eq!(scroll, Scroll::At(max));
        assert_eq!(scrolled(scroll, 3, Direction::Prev, max), Scroll::At(7));
    }

    #[test]
    fn scrolling_a_short_body_stays_at_the_top_row() {
        assert_eq!(scrolled(Scroll::Top, 3, Direction::Next, 0), Scroll::At(0));
    }
}
