//! Undo and redo for a board: the states it went through, capped.
//!
//! A state is a list of shared items (`Arc`), so a step costs a pointer per
//! item and only the items an action changed are new.

use std::collections::VecDeque;
use std::sync::Arc;

use super::{Board, Slot};

/// Most steps that can be undone; the oldest ones are dropped.
pub const MAX_UNDO_STEPS: usize = 200;

/// A board and what it looked like before.
#[derive(Debug, Clone)]
pub struct History {
    board: Board,
    past: VecDeque<Vec<Slot>>,
    future: Vec<Vec<Slot>>,
}

impl History {
    /// `board` with nothing to undo.
    pub fn new(board: Board) -> Self {
        History {
            board,
            past: VecDeque::new(),
            future: Vec::new(),
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    /// One user action, however many changes `action` makes to the board:
    /// one step to undo. False (and no step) when nothing changed, or the
    /// board is read-only. A change drops the steps that could be redone.
    pub fn change(&mut self, action: impl FnOnce(&mut Board)) -> bool {
        if self.board.is_read_only() {
            return false;
        }
        let before = self.board.slots.clone();
        action(&mut self.board);
        if same(&before, &self.board.slots) {
            return false;
        }
        self.past.push_back(before);
        if self.past.len() > MAX_UNDO_STEPS {
            self.past.pop_front();
        }
        self.future.clear();
        true
    }

    /// Back one step. False when there is none.
    pub fn undo(&mut self) -> bool {
        let Some(state) = self.past.pop_back() else {
            return false;
        };
        // Ids are not part of a state: one given out stays taken.
        let now = std::mem::replace(&mut self.board.slots, state);
        self.future.push(now);
        true
    }

    /// Forward again, after an undo. False when there is nothing undone.
    pub fn redo(&mut self) -> bool {
        let Some(state) = self.future.pop() else {
            return false;
        };
        let now = std::mem::replace(&mut self.board.slots, state);
        self.past.push_back(now);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

/// Whether two states hold the very same items.
fn same(a: &[Slot], b: &[Slot]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (Slot::Item(a), Slot::Item(b)) => Arc::ptr_eq(a, b),
            (Slot::Kept(a), Slot::Kept(b)) => Arc::ptr_eq(a, b),
            _ => false,
        })
}
