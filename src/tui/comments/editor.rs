use std::num::NonZeroUsize;

use ratatui::widgets::ListState;

use crate::api::{CommentId, IssueId, TeamId, User};
use crate::tui::focus::Direction;

#[derive(Debug, Clone)]
pub enum Cell {
    Char(char),
    Mention(Mention),
}

#[derive(Debug, Clone)]
pub struct Mention {
    pub display: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy)]
pub struct Position {
    pub row: usize,
    pub col: usize,
}

pub struct MentionMenu {
    anchor: Position,
    pub query: String,
    pub state: ListState,
}

impl MentionMenu {
    fn new(anchor: Position) -> Self {
        Self {
            anchor,
            query: String::new(),
            state: ListState::default().with_selected(Some(0)),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Compose {
    Comment,
    Reply { parent_id: CommentId },
    Edit { comment_id: CommentId },
}

impl Compose {
    fn title(&self) -> &'static str {
        match self {
            Compose::Comment => "Comment",
            Compose::Reply { .. } => "Reply",
            Compose::Edit { .. } => "Edit",
        }
    }
}

pub struct Editor {
    pub title: &'static str,
    pub issue_id: IssueId,
    pub target_team: TeamId,
    lines: Vec<Vec<Cell>>,
    row: usize,
    col: usize,
    pub compose: Compose,
    members: Vec<User>,
    mention: Option<MentionMenu>,
}

impl Editor {
    pub fn new(issue_id: IssueId, target_team: TeamId, compose: Compose) -> Self {
        Self {
            title: compose.title(),
            issue_id,
            target_team,
            lines: vec![Vec::new()],
            row: 0,
            col: 0,
            compose,
            members: Vec::new(),
            mention: None,
        }
    }

    pub fn seeded(issue_id: IssueId, target_team: TeamId, compose: Compose, body: &str) -> Self {
        let mut editor = Self::new(issue_id, target_team, compose);

        editor.lines = body
            .split('\n')
            .map(|line| line.chars().map(Cell::Char).collect())
            .collect();

        editor.row = editor.lines.len().saturating_sub(1);
        editor.col = editor.line_len(editor.row);
        editor.settle();

        editor
    }

    fn settle(&mut self) {
        if self.lines.is_empty() {
            self.lines.push(Vec::new());
        }

        let last_row = self.lines.len().saturating_sub(1);
        self.row = self.row.min(last_row);
        self.col = self.col.min(self.line_len(self.row));

        if let Some(mention) = &mut self.mention {
            mention.anchor.row = mention.anchor.row.min(last_row);
            let anchor_line = self.lines.get(mention.anchor.row).map_or(0, Vec::len);
            mention.anchor.col = if mention.anchor.row == self.row {
                mention.anchor.col.min(self.col)
            } else {
                mention.anchor.col.min(anchor_line)
            };
        }
    }

    pub fn lines(&self) -> &[Vec<Cell>] {
        &self.lines
    }

    pub fn row(&self) -> usize {
        self.row
    }

    pub fn col(&self) -> usize {
        self.col
    }

    pub fn mention(&self) -> Option<&MentionMenu> {
        self.mention.as_ref()
    }

    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|cell| match cell {
                        Cell::Char(c) => c.to_string(),
                        Cell::Mention(mention) => mention.url.clone(),
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|line| line.is_empty())
    }

    fn line_len(&self, row: usize) -> usize {
        self.lines.get(row).map_or(0, Vec::len)
    }

    fn insert_cell(&mut self, cell: Cell) {
        if let Some(line) = self.lines.get_mut(self.row) {
            line.insert(self.col, cell);
            self.col += 1;
        }
        self.settle();
    }

    pub fn insert_char(&mut self, c: char) {
        self.insert_cell(Cell::Char(c));
    }

    fn insert_mention(&mut self, display: String, url: String) {
        self.insert_cell(Cell::Mention(Mention { display, url }));
    }

    pub fn newline(&mut self) {
        self.close_mention();

        if let Some(line) = self.lines.get_mut(self.row) {
            let tail = line.split_off(self.col);

            self.lines.insert(self.row + 1, tail);
            self.row += 1;
            self.col = 0;
        }
        self.settle();
    }

    pub fn backspace(&mut self) {
        if self.col > 0 {
            if let Some(line) = self.lines.get_mut(self.row) {
                self.col -= 1;
                line.remove(self.col);
            }
        } else if let Some(previous_row) = self.row.checked_sub(1) {
            let current = self.lines.remove(self.row);

            self.row = previous_row;
            self.col = self.line_len(previous_row);
            if let Some(previous) = self.lines.get_mut(previous_row) {
                previous.extend(current);
            }
        }
        self.settle();
    }

    pub fn move_left(&mut self) {
        if self.col > 0 {
            self.col -= 1;
        } else if self.row > 0 {
            self.row -= 1;
            self.col = self.line_len(self.row);
        }
        self.settle();
    }

    pub fn move_right(&mut self) {
        if self.col < self.line_len(self.row) {
            self.col += 1;
        } else if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        }
        self.settle();
    }

    pub fn move_up(&mut self) {
        self.close_mention();

        if self.row > 0 {
            self.row -= 1;
            self.col = self.col.min(self.line_len(self.row));
        }
        self.settle();
    }

    pub fn move_down(&mut self) {
        self.close_mention();

        if self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = self.col.min(self.line_len(self.row));
        }
        self.settle();
    }

    pub fn at_word_boundary(&self) -> bool {
        match self
            .col
            .checked_sub(1)
            .and_then(|i| self.lines.get(self.row)?.get(i))
        {
            None => true,
            Some(Cell::Char(c)) => c.is_whitespace(),
            Some(Cell::Mention(_)) => true,
        }
    }

    pub fn set_members(&mut self, members: Vec<User>) {
        self.members = members;

        if let Some(mention) = &mut self.mention {
            mention.state.select(Some(0));
        }
    }

    pub fn candidates(&self, query: &str) -> Vec<&User> {
        let needle = query.to_lowercase();

        self.members
            .iter()
            .filter(|user| user.display_name.to_lowercase().contains(&needle))
            .collect()
    }

    pub fn open_mention(&mut self) {
        self.insert_char('@');
        self.mention = Some(MentionMenu::new(Position {
            row: self.row,
            col: self.col - 1,
        }));
        self.settle();
    }

    pub fn close_mention(&mut self) {
        self.mention = None;
    }

    pub fn mention_type(&mut self, c: char) {
        self.insert_char(c);
        if let Some(mention) = &mut self.mention {
            mention.query.push(c);
            mention.state.select(Some(0));
        }
    }

    pub fn mention_backspace(&mut self) {
        self.backspace();
        match &mut self.mention {
            Some(mention) if !mention.query.is_empty() => {
                mention.query.pop();
                mention.state.select(Some(0));
            }
            _ => self.mention = None,
        }
    }

    pub fn mention_move(&mut self, direction: Direction) {
        let Some(mention) = &self.mention else {
            return;
        };
        let Some(len) = NonZeroUsize::new(self.candidates(&mention.query).len()) else {
            return;
        };

        let current = mention.state.selected().unwrap_or(0);
        let next = direction.wrap(current, len);
        if let Some(mention) = &mut self.mention {
            mention.state.select(Some(next));
        }
    }

    pub fn accept_mention(&mut self) {
        let Some(mention) = self.mention.take() else {
            return;
        };

        if mention.anchor.row != self.row || mention.anchor.col > self.col {
            return;
        }

        let Some(selected) = mention.state.selected() else {
            return;
        };

        let query = mention.query.to_lowercase();
        let picked = self
            .members
            .iter()
            .filter(|user| user.display_name.to_lowercase().contains(&query))
            .nth(selected)
            .map(|user| (user.display_name.clone(), user.url.clone()));

        let Some((display, url)) = picked else {
            return;
        };

        let Some(line) = self.lines.get_mut(mention.anchor.row) else {
            return;
        };

        line.drain(mention.anchor.col..self.col);
        self.col = mention.anchor.col;
        self.settle();
        self.insert_mention(display, url);
    }
}

#[derive(Debug, Clone)]
pub struct ComposeRecovery {
    pub issue_id: IssueId,
    pub team_id: TeamId,
    pub compose: Compose,
    pub body: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::api::UserId;

    fn editor_with_member() -> Editor {
        let mut editor = Editor::new(
            IssueId::from_raw("i1"),
            TeamId::from_raw("t1"),
            Compose::Comment,
        );

        editor.set_members(vec![User {
            id: UserId::from_raw("u_dan"),
            name: "dan".into(),
            display_name: "dan".into(),
            url: "https://linear.app/dans-donuts/profiles/dan".into(),
            is_me: true,
        }]);

        editor
    }

    #[test]
    fn accept_mention_replaces_the_typed_query() {
        let mut editor = editor_with_member();
        editor.open_mention();
        editor.mention_type('d');

        editor.accept_mention();

        assert_eq!(editor.text(), "https://linear.app/dans-donuts/profiles/dan");
    }

    #[test]
    fn accept_mention_after_a_cross_row_move_is_a_no_op() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut editor = editor_with_member();
        editor.insert_char('h');
        editor.open_mention();
        editor.mention_type('d');

        editor.lines.push(Vec::new());
        editor.row = 1;
        editor.col = 0;

        editor.accept_mention();

        let [anchored, next] = editor.lines.as_slice() else {
            return Err(format!("expected two rows, got {}", editor.lines.len()).into());
        };
        assert_eq!(anchored.len(), 3, "the anchored row is untouched");
        assert!(next.is_empty());

        Ok(())
    }

    #[test]
    fn moving_off_the_row_closes_a_live_mention() {
        let mut editor = editor_with_member();
        editor.newline();
        editor.open_mention();
        editor.mention_type('d');
        assert!(editor.mention().is_some());

        editor.move_up();

        assert!(editor.mention().is_none());
    }
}
