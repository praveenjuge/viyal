//! Reversible edits. Applying a [`Change`] returns the change that undoes it.

use crate::{GroupId, IconId, Library, Result, SetId, TagId};

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Trash(Vec<IconId>),
    Restore(Vec<IconId>),
    /// Each icon goes to the paired set.
    MoveSets(Vec<(IconId, Option<SetId>)>),
    AddTag(TagId, Vec<IconId>),
    RemoveTag(TagId, Vec<IconId>),
    AddToGroup(GroupId, Vec<IconId>),
    RemoveFromGroup(GroupId, Vec<IconId>),
    Rename(IconId, String),
    Notes(IconId, String),
}

impl Change {
    /// Applies the change and returns its inverse.
    pub fn apply(&self, lib: &Library) -> Result<Change> {
        Ok(match self {
            Self::Trash(ids) => Self::Restore(lib.trash(ids)?),
            Self::Restore(ids) => Self::Trash(lib.restore(ids)?),
            Self::MoveSets(moves) => Self::MoveSets(lib.restore_sets(moves)?),
            Self::AddTag(tag, ids) => Self::RemoveTag(*tag, lib.add_tag(*tag, ids)?),
            Self::RemoveTag(tag, ids) => Self::AddTag(*tag, lib.remove_tag(*tag, ids)?),
            Self::AddToGroup(g, ids) => Self::RemoveFromGroup(*g, lib.add_to_group(*g, ids)?),
            Self::RemoveFromGroup(g, ids) => Self::AddToGroup(*g, lib.remove_from_group(*g, ids)?),
            Self::Rename(id, name) => Self::Rename(*id, lib.rename_icon(*id, name)?),
            Self::Notes(id, notes) => Self::Notes(*id, lib.set_notes(*id, notes)?),
        })
    }

    /// A short label for the Edit menu: "Undo Move to Trash".
    pub fn label(&self) -> &'static str {
        match self {
            Self::Trash(_) => "Move to Trash",
            Self::Restore(_) => "Put Back",
            Self::MoveSets(_) => "Move",
            Self::AddTag(..) => "Add Tag",
            Self::RemoveTag(..) => "Remove Tag",
            Self::AddToGroup(..) => "Add to Group",
            Self::RemoveFromGroup(..) => "Remove from Group",
            Self::Rename(..) => "Rename",
            Self::Notes(..) => "Edit Notes",
        }
    }

    /// True when applying it changed nothing (all ids filtered out).
    pub fn is_noop(&self) -> bool {
        match self {
            Self::Trash(ids) | Self::Restore(ids) => ids.is_empty(),
            Self::MoveSets(m) => m.is_empty(),
            Self::AddTag(_, ids) | Self::RemoveTag(_, ids) | Self::AddToGroup(_, ids) | Self::RemoveFromGroup(_, ids) => ids.is_empty(),
            Self::Rename(..) | Self::Notes(..) => false,
        }
    }
}
