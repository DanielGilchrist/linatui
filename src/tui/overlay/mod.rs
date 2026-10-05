mod editor;
mod image;
mod input;
mod labels;
mod menu;
mod picker;
mod reactions;
mod search;

pub use editor::*;
pub use image::*;
pub use input::*;
pub use labels::*;
pub use menu::*;
pub use picker::*;
pub use reactions::*;
pub use search::*;

use super::accounts::Workspaces;
use super::action::{self, Action};
use super::message::Effect;
use super::problems::ProblemsView;

pub struct Confirm {
    pub message: String,
    pub command: Effect,
}

pub struct Prefix {
    pub title: &'static str,
    pub keymap: &'static action::Keymap<Action>,
    pub under: PrefixUnder,
}

pub enum PrefixUnder {
    Browse,
    Modal(ModalOverlay),
}

pub enum ModalOverlay {
    Search(Search),
    Menu(Menu),
    Picker(Picker),
}

impl ModalOverlay {
    #[allow(clippy::result_large_err)]
    pub fn try_from_overlay(overlay: Overlay) -> Result<ModalOverlay, Overlay> {
        match overlay {
            Overlay::Search(search) => Ok(ModalOverlay::Search(search)),
            Overlay::Menu(menu) => Ok(ModalOverlay::Menu(menu)),
            Overlay::Picker(picker) => Ok(ModalOverlay::Picker(picker)),
            other => Err(other),
        }
    }

    pub fn into_overlay(self) -> Overlay {
        match self {
            ModalOverlay::Search(search) => Overlay::Search(search),
            ModalOverlay::Menu(menu) => Overlay::Menu(menu),
            ModalOverlay::Picker(picker) => Overlay::Picker(picker),
        }
    }
}

pub struct Find {
    pub query: String,
    pub origin: Option<usize>,
}

#[derive(Default)]
pub enum Overlay {
    #[default]
    None,
    Picker(Picker),
    Confirm(Confirm),
    Menu(Menu),
    Prefix(Prefix),
    Input(Input),
    Editor(Editor),
    Search(Search),
    Find(Find),
    Reactions(Reactions),
    Workspaces(Workspaces),
    Problems(ProblemsView),
    Labels(Labels),
    Image(ImageView),
}
