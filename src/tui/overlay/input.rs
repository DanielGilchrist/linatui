use crate::api::{IssueId, ReactionTarget, TeamId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputPurpose {
    Search,
    RenameTab,
    CustomReaction {
        issue_id: IssueId,
        target: ReactionTarget,
    },
    AssignSearch {
        issue: IssueId,
        label: String,
        team: TeamId,
    },
    AddWorkspaceKey,
    AddWorkspaceEnvVar,
}

pub struct Input {
    pub purpose: InputPurpose,
    pub prompt: &'static str,
    pub buffer: String,
    pub cursor: usize,
}

impl Input {
    pub fn new(purpose: InputPurpose, prompt: &'static str) -> Self {
        Self {
            purpose,
            prompt,
            buffer: String::new(),
            cursor: 0,
        }
    }

    pub fn seeded(purpose: InputPurpose, prompt: &'static str, text: &str) -> Self {
        Self {
            buffer: text.to_string(),
            cursor: text.chars().count(),
            ..Self::new(purpose, prompt)
        }
    }

    pub fn insert(&mut self, c: char) {
        let byte = self.byte_offset();
        self.buffer.insert(byte, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }

        self.cursor -= 1;

        let byte = self.byte_offset();
        self.buffer.remove(byte);
    }

    pub fn move_left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn move_right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.char_len());
    }

    pub fn char_len(&self) -> usize {
        self.buffer.chars().count()
    }

    fn byte_offset(&self) -> usize {
        self.buffer
            .char_indices()
            .nth(self.cursor)
            .map(|(index, _)| index)
            .unwrap_or(self.buffer.len())
    }
}
