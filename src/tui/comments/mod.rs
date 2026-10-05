mod editor;
mod keys;
mod render;
mod update;

pub use editor::{Compose, ComposeRecovery, Editor};
pub(crate) use update::{
    apply_editor, enter_comments, newest_comment_index, open_comment_input, open_delete_comment,
    open_edit_editor, open_reply_editor, recover_compose, reopen_compose_cached,
};

use keys::{is_editor_submit, EditorInput, EDITOR, EDITOR_HINTS};
