//! Works through a tree of folders on several threads.
//!
//! Folder sizes are wildly uneven: one package cache can hold more folders than every other rule
//! together. Handing each thread a whole rule therefore ends with one busy thread and many idle
//! ones. Here a task is a single folder, and a thread that runs out of work takes folders from a
//! thread that still has some.

use std::cell::RefCell;
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Instant;

use pctoolkit_platform::{FolderEntry, FolderReader};

/// Reading folders often waits for the drive (60 ms and more for one small folder on a busy SSD),
/// so there are more threads than cores. Once the drive has everything cached, the extra ones
/// neither help nor hurt.
const THREADS_PER_CORE: usize = 2;
const MIN_WORKERS: usize = 6;
const MAX_WORKERS: usize = 16;

fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map_or(MIN_WORKERS, |n| n.get() * THREADS_PER_CORE)
        .clamp(MIN_WORKERS, MAX_WORKERS)
}

struct Queue<T> {
    tasks: Vec<T>,
    waiting: usize,
    /// Every worker ran dry (or one panicked): nothing will be added any more.
    closed: bool,
}

struct Shared<T> {
    queue: Mutex<Queue<T>>,
    ready: Condvar,
    /// Copy of `Queue::waiting` that busy workers can read without the lock.
    hungry: AtomicUsize,
    workers: usize,
}

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, Queue<T>> {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The next shared task; waits while other workers may still produce some.
    fn take(&self) -> Option<T> {
        let mut queue = self.lock();
        loop {
            if queue.closed {
                return None;
            }
            if let Some(task) = queue.tasks.pop() {
                return Some(task);
            }
            queue.waiting += 1;
            self.hungry.store(queue.waiting, Ordering::Relaxed);
            if queue.waiting == self.workers {
                queue.closed = true;
                self.ready.notify_all();
                return None;
            }
            queue = self.ready.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner());
            queue.waiting -= 1;
            self.hungry.store(queue.waiting, Ordering::Relaxed);
        }
    }

    /// Share the older half of `local`: those folders are closer to the root, so they usually
    /// carry the most work.
    fn give(&self, local: &mut Vec<T>) {
        let half = local.len() / 2;
        self.lock().tasks.extend(local.drain(..half));
        self.ready.notify_all();
    }
}

/// Closes the queue when a worker panics; the others would otherwise wait for it forever.
struct PanicGuard<'a, T>(&'a Shared<T>);

impl<T> Drop for PanicGuard<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.lock().closed = true;
            self.0.ready.notify_all();
        }
    }
}

/// Runs `work` for every seed and for every task `work` pushes, and returns when all are done.
///
/// The threads run below normal priority, so the window stays responsive while they are busy.
/// `work` must check for cancellation itself.
pub(crate) fn run_tree<T: Send>(seeds: Vec<T>, work: &(dyn Fn(T, &mut Vec<T>) + Sync)) {
    if seeds.is_empty() {
        return;
    }
    let workers = worker_count();
    let shared = Shared {
        queue: Mutex::new(Queue { tasks: seeds, waiting: 0, closed: false }),
        ready: Condvar::new(),
        hungry: AtomicUsize::new(0),
        workers,
    };
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let _guard = PanicGuard(&shared);
                pctoolkit_platform::lower_thread_priority();
                let mut local = Vec::new();
                while let Some(task) = local.pop().or_else(|| shared.take()) {
                    work(task, &mut local);
                    if local.len() > 1 && shared.hungry.load(Ordering::Relaxed) > 0 {
                        shared.give(&mut local);
                    }
                }
            });
        }
    });
}

/// Lists a folder with this thread's reader. `each` must not call `read_folder` itself.
pub(crate) fn read_folder(folder: &Path, mut each: impl FnMut(&FolderEntry<'_>) -> ControlFlow<()>) -> io::Result<()> {
    thread_local! {
        static READER: RefCell<FolderReader> = RefCell::new(FolderReader::new());
    }
    READER.with(|reader| reader.borrow_mut().read(folder, &mut each))
}

/// Bytes in each folder tree, all of them measured together. Links are not followed.
///
/// `None` when `deadline` passed before the tree was finished: half a size looks like a real one.
pub(crate) fn folder_sizes(folders: &[PathBuf], deadline: Option<Instant>) -> Vec<Option<u64>> {
    const REPARSE_POINT: u32 = 0x400;
    let bytes: Vec<AtomicU64> = folders.iter().map(|_| AtomicU64::new(0)).collect();
    let cut_short: Vec<AtomicBool> = folders.iter().map(|_| AtomicBool::new(false)).collect();
    run_tree(folders.iter().cloned().enumerate().collect(), &|(tree, folder), next| {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            cut_short[tree].store(true, Ordering::Relaxed);
            return;
        }
        let mut here = 0u64;
        // A folder that may not be read adds nothing, like in Explorer.
        let _ = read_folder(&folder, |entry| {
            if entry.attributes & REPARSE_POINT == 0 {
                if entry.is_dir {
                    next.push((tree, folder.join(entry.name())));
                } else {
                    here = here.saturating_add(entry.len);
                }
            }
            ControlFlow::Continue(())
        });
        bytes[tree].fetch_add(here, Ordering::Relaxed);
    });
    bytes
        .into_iter()
        .zip(cut_short)
        .map(|(bytes, cut_short)| (!cut_short.into_inner()).then(|| bytes.into_inner()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_task_runs_exactly_once() {
        // A lopsided tree: node n has children 2n and 2n + 1, all of them under one seed.
        let seen = Mutex::new(HashSet::new());
        let runs = AtomicU64::new(0);
        run_tree(vec![1u32], &|n, next| {
            runs.fetch_add(1, Ordering::Relaxed);
            assert!(seen.lock().unwrap().insert(n));
            if n < 10_000 {
                next.extend([2 * n, 2 * n + 1]);
            }
        });
        assert_eq!(runs.load(Ordering::Relaxed), 19_999);
        assert_eq!(seen.lock().unwrap().len(), 19_999);
    }

    #[test]
    fn work_under_one_seed_is_shared_between_threads() {
        let threads = Mutex::new(HashSet::new());
        run_tree(vec![0u32], &|n, next| {
            if n == 0 {
                next.extend(1..=64);
            }
            threads.lock().unwrap().insert(std::thread::current().id());
            std::thread::sleep(std::time::Duration::from_millis(2));
        });
        assert!(threads.lock().unwrap().len() > 1);
    }

    #[test]
    fn folder_sizes_are_kept_apart_and_never_partial() {
        let root = std::env::temp_dir().join(format!("pctoolkit-sizes-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(a.join("deep").join("deeper")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("one"), [0u8; 100]).unwrap();
        std::fs::write(a.join("deep").join("deeper").join("two"), [0u8; 23]).unwrap();
        std::fs::write(b.join("three"), [0u8; 7]).unwrap();
        let folders = [a, b, root.join("missing")];
        assert_eq!(folder_sizes(&folders, None), [Some(123), Some(7), Some(0)]);
        assert_eq!(folder_sizes(&folders, Some(Instant::now())), [None, None, None]);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn no_seeds_and_single_tasks_finish() {
        run_tree(Vec::<u32>::new(), &|_, _| unreachable!());
        let runs = AtomicU64::new(0);
        run_tree(vec![7u32], &|_, _| {
            runs.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(runs.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn a_panicking_task_does_not_leave_the_others_waiting() {
        let result = std::panic::catch_unwind(|| {
            run_tree(vec![1u32, 2, 3], &|n, _| assert_ne!(n, 2, "expected by this test"));
        });
        assert!(result.is_err());
    }
}
