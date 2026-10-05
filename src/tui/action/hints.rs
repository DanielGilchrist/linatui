use super::keymap::Hint;
use super::keys::{
    Action, ConfirmInput, EditorInput, ImageInput, InputInput, LabelsInput, MenuInput, PickerInput,
    ProblemsInput, ReactionInput, RemoveInput, WorkspacesInput,
};

pub const MY_WORK_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::NextView),
    Hint::Bound(Action::NextPanel),
    Hint::Literal {
        keys: "1-9",
        label: "jump",
    },
    Hint::Bound(Action::Descend),
    Hint::Bound(Action::OpenInBrowser),
    Hint::Bound(Action::YankUrl),
    Hint::Bound(Action::Find),
    Hint::Bound(Action::ToggleZoom),
    Hint::Bound(Action::GoPrefix),
    Hint::Bound(Action::Quit),
];

pub const RECENT_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::NextPanel),
    Hint::Bound(Action::Descend),
    Hint::Bound(Action::OpenInBrowser),
    Hint::Bound(Action::YankUrl),
    Hint::Bound(Action::ClearRecent),
    Hint::Bound(Action::Find),
    Hint::Bound(Action::Quit),
];

pub const SAVED_VIEWS_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::NextPanel),
    Hint::Bound(Action::Descend),
    Hint::Bound(Action::OpenInBrowser),
    Hint::Bound(Action::YankUrl),
    Hint::Bound(Action::Find),
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const TEAMS_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::Descend),
    Hint::Bound(Action::NextPanel),
    Hint::Bound(Action::Find),
    Hint::Literal {
        keys: "1-9",
        label: "jump",
    },
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const DETAIL_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::ToggleImages),
    Hint::Literal {
        keys: "j/k",
        label: "scroll",
    },
    Hint::Literal {
        keys: "C-d/C-u",
        label: "page",
    },
    Hint::Bound(Action::Edit),
    Hint::Bound(Action::Comment),
    Hint::Literal {
        keys: "m",
        label: "comments",
    },
    Hint::Literal {
        keys: "+",
        label: "react",
    },
    Hint::Bound(Action::OpenInBrowser),
    Hint::Bound(Action::YankUrl),
    Hint::Bound(Action::ToggleZoom),
    Hint::Literal {
        keys: "tab/S-tab",
        label: "next/prev",
    },
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const COMMENTS_HINTS: &[Hint<Action>] = &[
    Hint::Literal {
        keys: "j/k",
        label: "select",
    },
    Hint::Literal {
        keys: "r",
        label: "reply",
    },
    Hint::Literal {
        keys: "e",
        label: "edit",
    },
    Hint::Literal {
        keys: "d",
        label: "delete",
    },
    Hint::Literal {
        keys: "+",
        label: "react",
    },
    Hint::Bound(Action::Comment),
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const PICKER_HINTS: &[Hint<PickerInput>] = &[
    Hint::Bound(PickerInput::Next),
    Hint::Bound(PickerInput::Accept),
    Hint::Bound(PickerInput::Cancel),
];

pub const SEARCHABLE_PICKER_HINTS: &[Hint<PickerInput>] = &[
    Hint::Bound(PickerInput::Next),
    Hint::Bound(PickerInput::Accept),
    Hint::Literal {
        keys: "/",
        label: "search",
    },
    Hint::Bound(PickerInput::Cancel),
];

pub const WORKSPACES_HINTS: &[Hint<WorkspacesInput>] = &[
    Hint::Bound(WorkspacesInput::Accept),
    Hint::Bound(WorkspacesInput::Remove),
    Hint::Bound(WorkspacesInput::Cancel),
];

pub const REMOVE_HINTS: &[Hint<RemoveInput>] = &[
    Hint::Bound(RemoveInput::Confirm),
    Hint::Bound(RemoveInput::Keep),
];

pub const PROBLEMS_FIX_HINTS: &[Hint<ProblemsInput>] = &[
    Hint::Bound(ProblemsInput::Act),
    Hint::Bound(ProblemsInput::Next),
    Hint::Bound(ProblemsInput::Copy),
    Hint::Bound(ProblemsInput::Dismiss),
    Hint::Bound(ProblemsInput::Clear),
    Hint::Bound(ProblemsInput::Close),
];

pub const PROBLEMS_HINTS: &[Hint<ProblemsInput>] = &[
    Hint::Bound(ProblemsInput::Next),
    Hint::Bound(ProblemsInput::Copy),
    Hint::Bound(ProblemsInput::Dismiss),
    Hint::Bound(ProblemsInput::Clear),
    Hint::Bound(ProblemsInput::Close),
];

pub const IMAGE_HINTS: &[Hint<ImageInput>] = &[
    Hint::Pair {
        forward: ImageInput::Next,
        back: ImageInput::Prev,
        label: "next/prev",
    },
    Hint::Every(ImageInput::Close),
];

pub const REACTIONS_HINTS: &[Hint<ReactionInput>] = &[
    Hint::Literal {
        keys: "h/l",
        label: "move",
    },
    Hint::Literal {
        keys: "j/k",
        label: "row",
    },
    Hint::Bound(ReactionInput::Toggle),
    Hint::Bound(ReactionInput::Custom),
    Hint::Bound(ReactionInput::Cancel),
];

pub const LABELS_HINTS: &[Hint<LabelsInput>] = &[
    Hint::Literal {
        keys: "type",
        label: "search",
    },
    Hint::Bound(LabelsInput::Toggle),
    Hint::Bound(LabelsInput::Submit),
    Hint::Bound(LabelsInput::Cancel),
];

pub const TEAM_VIEW_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::Descend),
    Hint::Literal {
        keys: "] [",
        label: "mode",
    },
    Hint::Bound(Action::Edit),
    Hint::Bound(Action::ToggleZoom),
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const VIEW_HINTS: &[Hint<Action>] = &[
    Hint::Bound(Action::SelectNext),
    Hint::Bound(Action::Descend),
    Hint::Bound(Action::Edit),
    Hint::Literal {
        keys: "v",
        label: "display",
    },
    Hint::Bound(Action::ToggleZoom),
    Hint::Bound(Action::Ascend),
    Hint::Bound(Action::Quit),
];

pub const CONFIRM_HINTS: &[Hint<ConfirmInput>] = &[
    Hint::Bound(ConfirmInput::Accept),
    Hint::Bound(ConfirmInput::Reject),
];

pub const MENU_HINTS: &[Hint<MenuInput>] = &[
    Hint::Bound(MenuInput::Next),
    Hint::Bound(MenuInput::SectionNext),
    Hint::Bound(MenuInput::Run),
    Hint::Bound(MenuInput::Close),
];

pub const INPUT_HINTS: &[Hint<InputInput>] = &[
    Hint::Literal {
        keys: "←/→",
        label: "move",
    },
    Hint::Bound(InputInput::Submit),
    Hint::Bound(InputInput::Cancel),
];

pub const EDITOR_HINTS: &[Hint<EditorInput>] = &[
    Hint::Literal {
        keys: "C-s",
        label: "post",
    },
    Hint::Bound(EditorInput::Newline),
    Hint::Literal {
        keys: "↑/↓/←/→",
        label: "move",
    },
    Hint::Bound(EditorInput::Cancel),
];
