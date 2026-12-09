//! Background indexing. Only a completed scan accepted by the UI can publish a cache.
use super::{cache::Cache, Row};
use crate::platform::{fs, path};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Load,
    Branch,
    Scan,
    Save,
}
#[derive(Debug)]
pub(super) enum Result {
    Cache(Option<Vec<Row>>),
    Index(Vec<Row>),
    Branch {
        rows: Vec<Row>,
        cache: Option<Vec<Row>>,
    },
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
        Self::queued(Kind::Load, move || Result::Cache(cache.read(&mounts)))
    }
    pub fn scan(root: PathBuf, mounts: Vec<PathBuf>) -> Self {
        Self::start(Kind::Scan, move |stop, count| {
            scan_rows(&root, &root, &mounts, stop, count).map_or_else(Result::Error, Result::Index)
        })
    }
    pub fn discover(
        root: PathBuf,
        dir: PathBuf,
        mounts: Vec<PathBuf>,
        cache: Option<Cache>,
    ) -> Self {
        Self::queued_task(Kind::Branch, move |stop, count| {
            let rows = match scan_rows(&root, &dir, &mounts, stop, count) {
                Ok(rows) => rows,
                Err(error) => return Result::Error(error),
            };
            if stop.load(Ordering::Relaxed)
                || rows.is_empty()
                || !fs::tree_directory_is_current(&root, &dir)
            {
                return Result::Saved;
            }
            let mut reloaded = None;
            if let Some(cache) = cache {
                if let Some(mut snapshot) = cache.read(&mounts) {
                    super::change::merge_branch(&root, &mut snapshot, &rows);
                    if let Err(err) = cache.write(&snapshot, &mounts) {
                        return Result::Error(format!("Tree cache: {err}"));
                    }
                    reloaded = Some(snapshot);
                }
            }
            Result::Branch {
                rows,
                cache: reloaded,
            }
        })
    }
    pub fn save(cache: Cache, mounts: Vec<PathBuf>, rows: Arc<Vec<Row>>) -> Self {
        Self::write(move || cache.write(&rows, &mounts))
    }
    pub fn write(run: impl FnOnce() -> io::Result<()> + Send + 'static) -> Self {
        Self::queued(Kind::Save, move || match run() {
            Ok(()) => Result::Saved,
            Err(e) => Result::Error(format!("Tree cache: {e}")),
        })
    }
    fn queued(kind: Kind, run: impl FnOnce() -> Result + Send + 'static) -> Self {
        Self::queued_task(kind, move |_, _| run())
    }
    fn queued_task(
        kind: Kind,
        run: impl FnOnce(&AtomicBool, &AtomicUsize) -> Result + Send + 'static,
    ) -> Self {
        type Write = Box<dyn FnOnce() + Send>;
        static WRITER: std::sync::OnceLock<mpsc::Sender<Write>> = std::sync::OnceLock::new();
        let writer = WRITER.get_or_init(|| {
            let (sender, requests) = mpsc::channel::<Write>();
            std::thread::spawn(move || {
                for write in requests {
                    write();
                }
            });
            sender
        });
        let (task, done) = Self::channel(kind);
        let stop = task.stop.clone();
        let count = task.count.clone();
        let _ = writer.send(Box::new(move || {
            let _ = done.send(run(&stop, &count));
        }));
        task
    }
    pub fn wait(self) {
        let _ = self.receiver.recv();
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

fn scan_rows(
    root: &Path,
    start: &Path,
    mounts: &[PathBuf],
    stop: &AtomicBool,
    count: &AtomicUsize,
) -> std::result::Result<Vec<Row>, String> {
    let mut stack = vec![(
        start.to_owned(),
        start.strip_prefix(root).unwrap().components().count(),
    )];
    let mut rows = Vec::new();
    while let Some((dir, depth)) = stack.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if !fs::tree_directory_is_current(root, &dir) {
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
            Ok(children) => stack.extend(children.into_iter().rev().map(|p| (p, depth + 1))),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => break,
            Err(e)
                if depth > 0
                    && matches!(
                        e.kind(),
                        io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound
                    ) => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    Ok(rows)
}

#[derive(Default, Debug)]
pub(super) struct Work(pub Option<Task>);
// A cloned panel is a snapshot. Its pending worker belongs to the original.
impl Clone for Work {
    fn clone(&self) -> Self {
        Self(None)
    }
}
