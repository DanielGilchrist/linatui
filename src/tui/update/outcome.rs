use crate::tui::action::Action;
use crate::tui::message::Commands;
use crate::tui::overlay::Overlay;
use crate::tui::status::Status;

pub(crate) enum StatusEdit {
    Keep,
    Set(Status),
}

pub(crate) enum Outcome {
    Set {
        overlay: Overlay,
        commands: Commands,
        status: StatusEdit,
    },
    Act {
        under: Overlay,
        action: Action,
    },
}

impl Outcome {
    pub(crate) fn set(overlay: Overlay) -> Self {
        Outcome::Set {
            overlay,
            commands: Commands::default(),
            status: StatusEdit::Keep,
        }
    }

    pub(crate) fn close() -> Self {
        Self::set(Overlay::None)
    }

    pub(crate) fn with(overlay: Overlay, commands: impl Into<Commands>) -> Self {
        Outcome::Set {
            overlay,
            commands: commands.into(),
            status: StatusEdit::Keep,
        }
    }

    pub(crate) fn dismiss(commands: impl Into<Commands>) -> Self {
        Self::with(Overlay::None, commands)
    }

    pub(crate) fn act(under: Overlay, action: Action) -> Self {
        Outcome::Act { under, action }
    }

    pub(crate) fn set_reporting(overlay: Overlay, status: Status) -> Self {
        Outcome::Set {
            overlay,
            commands: Commands::default(),
            status: StatusEdit::Set(status),
        }
    }

    pub(crate) fn dismiss_reporting(commands: impl Into<Commands>, status: Status) -> Self {
        Outcome::Set {
            overlay: Overlay::None,
            commands: commands.into(),
            status: StatusEdit::Set(status),
        }
    }
}
