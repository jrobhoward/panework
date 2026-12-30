use std::cell::RefCell;

use modshell_abi::message::{Drag, SelectionItem};

use crate::egui::Rect;

/// What is dragged over a part of a panel. See [`Host::drop_zone`](crate::Host::drop_zone).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DropZone {
    /// Nothing, or nothing of the right kind.
    Empty,
    /// Something that would be accepted here. This is the time to highlight the place.
    Hovered,
    /// Items were dropped here. This is returned once.
    Dropped(Vec<SelectionItem>),
}

thread_local! {
    /// What is over the panel that is drawn next, or now.
    static CURRENT: RefCell<Option<Drag>> = const { RefCell::new(None) };
}

pub(crate) fn set(drag: Option<Drag>) {
    CURRENT.with(|current| current.replace(drag));
}

/// Finds out what is over `rect`. Calls `accept` if it is of one of the kinds.
pub(crate) fn zone(rect: Rect, kinds: &[&str], accept: impl FnOnce()) -> DropZone {
    let found = CURRENT.with(|current| {
        let mut current = current.borrow_mut();
        let is_here = current.as_ref().is_some_and(|drag| {
            let mut offered = drag.kinds.iter();
            rect.contains(drag.pos.into()) && offered.any(|kind| kinds.contains(&kind.as_str()))
        });
        if !is_here {
            return DropZone::Empty;
        }
        // Taken, since egui can draw a frame twice, and the items must arrive once.
        match current.take_if(|drag| drag.dropped.is_some()) {
            Some(drag) => DropZone::Dropped(drag.dropped.unwrap_or_default()),
            None => DropZone::Hovered,
        }
    });
    if found != DropZone::Empty {
        accept();
    }
    found
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod drag_tests;
