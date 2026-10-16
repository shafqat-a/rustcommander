//! Find-file session. The walk itself is a [`crate::jobs::Job`] so the panels keep redrawing.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: PathBuf,
    pub name: String,
    pub dir: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct FindSession {
    pub hits: Vec<Hit>,
    pub cursor: usize,
    pub scroll: usize,
    pub scanning: bool,
    pub current: String,
    pub mask: String,
    pub text: String,
    pub root: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FindQuery {
    pub mask: String,
    pub text: String,
    pub root: PathBuf,
    pub case_sensitive: bool,
    pub archives: bool,
}

impl FindSession {
    pub fn start(query: &FindQuery) -> Self {
        Self {
            hits: Vec::new(),
            cursor: 0,
            scroll: 0,
            scanning: true,
            current: String::new(),
            mask: query.mask.clone(),
            text: query.text.clone(),
            root: query.root.clone(),
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.hits.is_empty() {
            return;
        }
        let n = self.hits.len() as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, n - 1) as usize;
    }
}
