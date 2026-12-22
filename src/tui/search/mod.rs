mod render;
mod update;

pub(crate) use render::find_bar;
pub(crate) use update::{apply_find, find_step, open_find};

pub struct Find {
    pub query: String,
    pub origin: Option<usize>,
}
