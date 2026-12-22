mod help;
mod input;

pub use help::*;
pub use input::*;

use super::accounts::Workspaces;
use super::action::{self, Action};
use super::comments::Editor;
use super::images::ImageView;
use super::issue_edit::{Labels, Picker};
use super::message::Effect;
use super::panels::{OpenPicker, SetupMenu};
use super::problems::ProblemsView;
use super::reactions::Reactions;
use super::search::Find;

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
    Picker(Picker),
}

#[derive(Default)]
pub enum Overlay {
    #[default]
    None,
    Picker(Picker),
    Confirm(Confirm),
    Help(Help),
    Prefix(Prefix),
    Input(Input),
    Editor(Editor),
    Open(OpenPicker),
    Setup(SetupMenu),
    Find(Find),
    Reactions(Reactions),
    Workspaces(Workspaces),
    Problems(ProblemsView),
    Labels(Labels),
    Image(ImageView),
}
