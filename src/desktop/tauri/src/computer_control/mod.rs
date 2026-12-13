pub(crate) use fuyu_kernel::computer_control::{
    clip_text, is_interactive_role, is_text_role, keys, matching, next_depth, Bounds, NativeAction, NativeError,
    NativeWindow, SnapshotLimits, DEFAULT_DEPTH, MAX_DEPTH, MAX_NODES, MAX_RAW_DEPTH,
};

pub(crate) use crate::platform::desktop_ax::ElementId;

pub(crate) type NativeNode = fuyu_kernel::computer_control::NativeNode<ElementId>;

pub(crate) mod guards {
    use super::ElementId;

    pub(crate) use fuyu_kernel::computer_control::guards::{is_restricted_app, ref_name, ComputerErrorCode};

    pub(crate) type RefTarget = fuyu_kernel::computer_control::guards::RefTarget<ElementId>;
    pub(crate) type RefTable = fuyu_kernel::computer_control::guards::RefTable<ElementId>;
}

#[cfg(test)]
mod probe_tests;
