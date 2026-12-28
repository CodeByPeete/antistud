use std::collections::VecDeque;

use ldraw::Document;
use tools::Selection;

use crate::Home;

/// A part at one moment: what it says and what was selected.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    /// The text and its meaning.
    pub document: Document,
    /// What is selected.
    pub selection: Selection,
}

/// Whether a change is a step of its own for undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It is.
    New,
    /// It goes on with the one before, as while dragging or typing.
    Same,
}

/// How many steps can be undone. Moments share all lines that are equal, so each one is small.
const DEEPEST: usize = 5_000;

/// All moments of a part since it was opened, each with the place that its file had.
#[derive(Clone, Debug)]
pub struct History {
    past: VecDeque<(Moment, Home)>,
    now: (Moment, Home),
    future: Vec<(Moment, Home)>,
    /// How many steps were made at all.
    steps: u64,
}

impl History {
    /// Starts with a document.
    pub fn new(document: Document, home: Home) -> Self {
        let now = (Moment { document, ..Moment::default() }, home);
        Self { past: VecDeque::new(), now, future: Vec::new(), steps: 0 }
    }

    /// The present.
    pub const fn now(&self) -> &Moment {
        &self.now.0
    }

    /// Where the file is at present.
    pub const fn home(&self) -> &Home {
        &self.now.1
    }

    /// How many steps were made since the part was opened, also those that were undone.
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Selects something else, which is no step of its own.
    pub fn select(&mut self, selection: Selection) {
        self.now.0.selection = selection;
    }

    /// Goes on to another moment.
    pub fn change(&mut self, next: Moment, home: Home, step: Step) {
        let mut before = std::mem::replace(&mut self.now, (next, home));
        before.0.document.forget_positions();
        self.future.clear();
        if step == Step::New {
            self.steps += 1;
            self.past.push_back(before);
            if self.past.len() > DEEPEST {
                self.past.pop_front();
            }
        }
    }

    /// Goes back one step. Says whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(before) = self.past.pop_back() else { return false };
        self.future.push(std::mem::replace(&mut self.now, before));
        true
    }

    /// Goes back one step as if it never was there. Says whether there was one.
    pub fn take_back(&mut self) -> bool {
        self.undo() && self.future.pop().is_some()
    }

    /// Goes forward again. Says whether there was a step.
    pub fn redo(&mut self) -> bool {
        let Some(after) = self.future.pop() else { return false };
        self.past.push_back(std::mem::replace(&mut self.now, after));
        true
    }

    /// Whether [`History::undo`] would do something.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// Whether [`History::redo`] would do something.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}
