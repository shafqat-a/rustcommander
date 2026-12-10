//! Open screens in creation order, with an independent focus history.
use crate::state::Screen;
use std::sync::atomic::{AtomicIsize, Ordering};

pub(crate) fn new_window_id() -> isize {
    static NEXT_ID: AtomicIsize = AtomicIsize::new(1);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug, Default)]
pub struct ScreenManager {
    windows: Vec<Screen>,
    // None represents the panel screen.
    focus: Vec<Option<usize>>,
}

impl ScreenManager {
    pub fn current_index(&self) -> Option<usize> {
        self.focus.last().copied().flatten()
    }

    pub fn activate(&mut self, index: Option<usize>) {
        if index.is_some_and(|i| i >= self.windows.len()) {
            return;
        }
        self.focus.retain(|previous| *previous != index);
        self.focus.push(index);
    }

    pub fn last(&self) -> Option<&Screen> {
        self.current_index().and_then(|i| self.windows.get(i))
    }

    pub fn last_mut(&mut self) -> Option<&mut Screen> {
        self.current_index().and_then(|i| self.windows.get_mut(i))
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Screen> {
        self.windows.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, Screen> {
        self.windows.iter_mut()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn push(&mut self, screen: Screen) {
        let index = self.windows.len();
        self.windows.push(screen);
        self.activate(Some(index));
    }

    pub fn pop(&mut self) -> Option<Screen> {
        let index = self.current_index()?;
        self.focus.pop();
        for earlier in self.focus.iter_mut().flatten() {
            if *earlier > index {
                *earlier -= 1;
            }
        }
        Some(self.windows.remove(index))
    }
}
