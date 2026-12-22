//! Runs the same read on many items from a few threads.
//!
//! Reading a shortcut, a package or a program file mostly waits for the drive or for another
//! process. Asking for several at once keeps that waiting from adding up.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

const MAX_THREADS: usize = 8;
/// Below this many items per thread the threads cost more than they save.
const MIN_ITEMS_PER_THREAD: usize = 4;

/// `work` for every item, results in the order of `items`. `setup` runs once on each thread; its
/// value (a COM apartment, a buffer) lives as long as the thread works.
pub fn map_on_threads<T: Sync, R: Send + Sync, S>(
    items: &[T],
    setup: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, &T) -> R + Sync,
) -> Vec<R> {
    let results: Vec<OnceLock<R>> = items.iter().map(|_| OnceLock::new()).collect();
    let next = AtomicUsize::new(0);
    let run = || {
        let mut state = setup();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else { break };
            let _ = results[index].set(work(&mut state, item));
        }
    };
    let threads = items.len().div_ceil(MIN_ITEMS_PER_THREAD).min(MAX_THREADS);
    // A panic in `work` is passed on when the scope ends, so no result can be missing below.
    std::thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(run);
        }
        if threads > 0 {
            run();
        }
    });
    results.into_iter().map(|slot| slot.into_inner().expect("every item was handled")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::Mutex;

    #[test]
    fn results_keep_the_order_of_the_items() {
        let items: Vec<u32> = (0..500).collect();
        assert_eq!(map_on_threads(&items, || (), |_, n| n * 2), items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(map_on_threads(&[] as &[u32], || unreachable!(), |_: &mut (), n| *n).is_empty());
    }

    #[test]
    fn slow_items_are_shared_and_each_thread_is_set_up_once() {
        let threads = Mutex::new(HashSet::new());
        let setups = AtomicUsize::new(0);
        map_on_threads(
            &[(); 40],
            || setups.fetch_add(1, Ordering::Relaxed),
            |_, _| {
                std::thread::sleep(std::time::Duration::from_millis(3));
                threads.lock().unwrap().insert(std::thread::current().id());
            },
        );
        assert!(threads.lock().unwrap().len() > 1);
        assert!(setups.into_inner() <= MAX_THREADS);
    }
}
