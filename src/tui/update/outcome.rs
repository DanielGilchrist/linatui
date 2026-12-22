use crate::tui::action::Action;
use crate::tui::app::App;
use crate::tui::message::{Commands, Effects};
use crate::tui::overlay::Overlay;
use crate::tui::status::Status;

pub(crate) enum StatusEdit {
    Keep,
    Set(Status),
}

pub(crate) enum Outcome {
    Set {
        overlay: Box<Overlay>,
        commands: Commands,
        status: StatusEdit,
    },
    Act {
        pressed: String,
        action: Action,
    },
}

impl Outcome {
    pub(crate) fn set(overlay: Overlay) -> Self {
        Outcome::Set {
            overlay: Box::new(overlay),
            commands: Commands::default(),
            status: StatusEdit::Keep,
        }
    }

    pub(crate) fn close() -> Self {
        Self::set(Overlay::None)
    }

    pub(crate) fn with(overlay: Overlay, commands: impl Into<Commands>) -> Self {
        Outcome::Set {
            overlay: Box::new(overlay),
            commands: commands.into(),
            status: StatusEdit::Keep,
        }
    }

    pub(crate) fn dismiss(commands: impl Into<Commands>) -> Self {
        Self::with(Overlay::None, commands)
    }

    pub(crate) fn act(pressed: String, action: Action) -> Self {
        Outcome::Act { pressed, action }
    }

    pub(crate) fn set_reporting(overlay: Overlay, status: Status) -> Self {
        Outcome::Set {
            overlay: Box::new(overlay),
            commands: Commands::default(),
            status: StatusEdit::Set(status),
        }
    }

    pub(crate) fn dismiss_reporting(commands: impl Into<Commands>, status: Status) -> Self {
        Outcome::Set {
            overlay: Box::new(Overlay::None),
            commands: commands.into(),
            status: StatusEdit::Set(status),
        }
    }
}

pub(crate) struct Report {
    effects: Effects,
    status: Option<Status>,
}

impl Report {
    pub(crate) fn status(status: Status) -> Self {
        Self {
            effects: Effects::default(),
            status: Some(status),
        }
    }

    pub(crate) fn with_status(effects: Effects, status: Status) -> Self {
        Self {
            effects,
            status: Some(status),
        }
    }

    pub(crate) fn into_dismiss(self) -> Outcome {
        match self.status {
            Some(status) => Outcome::dismiss_reporting(self.effects, status),
            None => Outcome::dismiss(self.effects),
        }
    }

    pub(crate) fn write(self, app: &mut App) -> Effects {
        app.ui.status = self.status;

        self.effects
    }
}

impl From<Effects> for Report {
    fn from(effects: Effects) -> Self {
        Self {
            effects,
            status: None,
        }
    }
}
