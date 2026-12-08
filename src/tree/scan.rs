//! Background indexing. Only a completed scan accepted by the UI can publish a cache.
use super::{cache::Cache, Row};
use crate::platform::{fs, path};
use std::{
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Load,
    Scan,
    Save,
}
#[derive(Debug)]
pub(super) enum Result {
    Cache(Option<Vec<Row>>),
    Index(Vec<Row>),
    Saved,
    Error(String),
}

#[derive(Debug)]
pub(super) struct Task {
    pub kind: Kind,
    stop: Arc<AtomicBool>,
    count: Arc<AtomicUsize>,
    receiver: mpsc::Receiver<Result>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Task {
    fn start(
        kind: Kind,
        run: impl FnOnce(&AtomicBool, &AtomicUsize) -> Result + Send + 'static,
    ) -> Self {
        let (task, sender) = Self::channel(kind);
        let stop = task.stop.clone();
        let count = task.count.clone();
        std::thread::spawn(move || {
            let _ = sender.send(run(&stop, &count));
        });
        task
    }
    fn channel(kind: Kind) -> (Self, mpsc::Sender<Result>) {
        let (sender, receiver) = mpsc::channel();
        (
            Self {
                kind,
                stop: Arc::new(AtomicBool::new(false)),
                count: Arc::new(AtomicUsize::new(0)),
                receiver,
            },
            sender,
        )
    }
    pub fn load(cache: Cache, mounts: Vec<PathBuf>) -> Self {
        Self::start(Kind::Load, move |_, _| Result::Cache(cache.read(&mounts)))
    }
    pub fn scan(root: PathBuf, mounts: Vec<PathBuf>) -> Self {
        Self::start(Kind::Scan, move |stop, count| {
            let mut stack = vec![(root.clone(), 0)];
            let mut rows = Vec::new();
            while let Some((dir, depth)) = stack.pop() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if !fs::tree_directory_is_current(&root, &dir) {
                    continue;
                }
                let mut row = Row::child(dir.clone(), depth);
                if depth == 0 {
                    row.name = path::display(&dir);
                }
                row.loaded = true;
                rows.push(row);
                count.store(rows.len(), Ordering::Relaxed);
                if depth > 0 && mounts.contains(&dir) {
                    continue;
                }
                match fs::tree_children_until(&dir, || stop.load(Ordering::Relaxed)) {
                    Ok(children) => {
                        stack.extend(children.into_iter().rev().map(|p| (p, depth + 1)))
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => break,
                    Err(e)
                        if depth > 0
                            && matches!(
                                e.kind(),
                                io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound
                            ) => {}
                    Err(e) => return Result::Error(format!("{}: {e}", dir.display())),
                }
            }
            Result::Index(rows)
        })
    }
    pub fn save(cache: Cache, mounts: Vec<PathBuf>, rows: Arc<Vec<Row>>) -> Self {
        // Both panels can accept scans of the same volume. Publish their complete
        // snapshots in UI acceptance order, even when one snapshot is much larger.
        struct Save {
            cache: Cache,
            mounts: Vec<PathBuf>,
            rows: Arc<Vec<Row>>,
            done: mpsc::Sender<Result>,
        }
        static WRITER: std::sync::OnceLock<mpsc::Sender<Save>> = std::sync::OnceLock::new();
        let writer = WRITER.get_or_init(|| {
            let (sender, requests) = mpsc::channel::<Save>();
            std::thread::spawn(move || {
                for req in requests {
                    let result = match req.cache.write(&req.rows, &req.mounts) {
                        Ok(()) => Result::Saved,
                        Err(e) => Result::Error(format!("Tree cache: {e}")),
                    };
                    let _ = req.done.send(result);
                }
            });
            sender
        });
        let (task, done) = Self::channel(Kind::Save);
        let _ = writer.send(Save {
            cache,
            mounts,
            rows,
            done,
        });
        task
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    pub fn count(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }
    pub fn poll(&self) -> Option<Result> {
        match self.receiver.try_recv() {
            Ok(value) => Some(value),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Result::Error("Folder indexing worker stopped".into()))
            }
        }
    }
}

#[derive(Default, Debug)]
pub(super) struct Work(pub Option<Task>);
// A cloned panel is a snapshot. Its pending worker belongs to the original.
impl Clone for Work {
    fn clone(&self) -> Self {
        Self(None)
    }
}
