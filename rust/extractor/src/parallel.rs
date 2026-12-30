use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tracing::warn;

/// Number of extraction threads, from `CODEQL_THREADS` (set by the CLI from `--threads`).
///
/// Unlike the extractor spec default of `-1`, extraction stays sequential when the variable is
/// unset or invalid.
pub fn extraction_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
    threads_from(std::env::var("CODEQL_THREADS").ok().as_deref(), cores)
}

fn threads_from(value: Option<&str>, cores: usize) -> usize {
    let Some(value) = value else { return 1 };
    // As in the extractor spec, zero or negative values are relative to `cores`, with a minimum of 1.
    match value.trim().parse::<i32>() {
        Ok(n) if n > 0 => n.unsigned_abs() as usize,
        Ok(n) => cores.saturating_sub(n.unsigned_abs() as usize).max(1),
        Err(_) => {
            warn!("ignoring invalid CODEQL_THREADS value '{value}'");
            1
        }
    }
}

/// Extraction recurses deeply on nested code, so workers need more than the default 2 MiB stack.
/// This matches what rust-analyzer uses for its own threads.
const WORKER_STACK_SIZE: usize = 16 << 20;

/// Sets the flag if the current thread unwinds while this is alive.
struct AbortOnPanic<'a>(&'a AtomicBool);

impl Drop for AbortOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

/// Processes `items` on up to `threads` threads pulling from a shared queue.
///
/// For each thread, `init` is called on the current thread and its result is moved to that
/// thread's `worker`, which must call the given `drive` callback once with the per-item function.
/// This allows per-thread state borrowing from values owned by the thread. Returns the `worker`
/// results and the per-item results, the latter in the order of `items`.
///
/// If `threads` is 1, everything runs on the current thread; otherwise, even a single item is
/// processed on a spawned thread with a large stack. If a thread panics, the others
/// stop claiming items and the panic is propagated once they finish.
pub fn parallel_map<T, I, S, R>(
    threads: usize,
    items: &[T],
    mut init: impl FnMut() -> I,
    worker: impl Fn(I, &mut dyn FnMut(&mut dyn FnMut(&T) -> R)) -> S + Sync,
) -> (Vec<S>, Vec<R>)
where
    T: Sync,
    I: Send,
    S: Send,
    R: Send,
{
    let inline = threads <= 1;
    let threads = threads.clamp(1, items.len().max(1));
    let next = AtomicUsize::new(0);
    let abort = AtomicBool::new(false);
    let run = |state: I| {
        let _guard = AbortOnPanic(&abort);
        let mut results = Vec::new();
        let ret = worker(state, &mut |f| {
            while !abort.load(Ordering::Relaxed) {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else { break };
                results.push((i, f(item)));
            }
        });
        (ret, results)
    };
    let outputs = if inline {
        vec![run(init())]
    } else {
        let states: Vec<_> = (0..threads).map(|_| init()).collect();
        std::thread::scope(|scope| {
            let handles: Vec<_> = states
                .into_iter()
                .map(|state| {
                    std::thread::Builder::new()
                        .stack_size(WORKER_STACK_SIZE)
                        .spawn_scoped(scope, || run(state))
                        .unwrap_or_else(|e| {
                            abort.store(true, Ordering::Relaxed);
                            panic!("spawning extraction thread: {e}")
                        })
                })
                .collect();
            let joined: Vec<_> = handles.into_iter().map(|h| h.join()).collect();
            joined
                .into_iter()
                .map(|r| r.unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect::<Vec<_>>()
        })
    };
    let mut states = Vec::with_capacity(outputs.len());
    let mut results = Vec::with_capacity(items.len());
    for (state, worker_results) in outputs {
        states.push(state);
        results.extend(worker_results);
    }
    results.sort_unstable_by_key(|(i, _)| *i);
    debug_assert_eq!(results.len(), items.len());
    (states, results.into_iter().map(|(_, r)| r).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::ThreadId;

    #[test]
    fn threads_from_env() {
        assert_eq!(threads_from(None, 8), 1);
        assert_eq!(threads_from(Some(""), 8), 1);
        assert_eq!(threads_from(Some("many"), 8), 1);
        assert_eq!(threads_from(Some("1"), 8), 1);
        assert_eq!(threads_from(Some(" 4\n"), 8), 4);
        assert_eq!(threads_from(Some("16"), 8), 16);
        assert_eq!(threads_from(Some("0"), 8), 8);
        assert_eq!(threads_from(Some("-2"), 8), 6);
        assert_eq!(threads_from(Some("-8"), 8), 1);
        assert_eq!(threads_from(Some("-100"), 8), 1);
    }

    fn map_threads(threads: usize, items: &[usize]) -> (Vec<usize>, Vec<(usize, ThreadId)>) {
        parallel_map(
            threads,
            items,
            || (),
            |(), drive| {
                let mut count = 0;
                drive(&mut |&item| {
                    count += 1;
                    (item * 2, std::thread::current().id())
                });
                count
            },
        )
    }

    #[test]
    fn results_follow_item_order() {
        let items: Vec<usize> = (0..1000).collect();
        for threads in [1, 3, 8] {
            let (counts, results) = map_threads(threads, &items);
            assert_eq!(counts.len(), threads);
            assert_eq!(counts.iter().sum::<usize>(), items.len());
            let doubled: Vec<_> = results.iter().map(|(r, _)| *r).collect();
            assert_eq!(doubled, items.iter().map(|i| i * 2).collect::<Vec<_>>());
        }
    }

    #[test]
    fn single_thread_runs_inline() {
        let (counts, results) = map_threads(1, &[1, 2, 3]);
        assert_eq!(counts, [3]);
        let current = std::thread::current().id();
        assert!(results.iter().all(|(_, id)| *id == current));
    }

    #[test]
    fn threads_are_capped_by_items() {
        assert_eq!(map_threads(8, &[1, 2]).0.len(), 2);
        assert_eq!(map_threads(8, &[]), (vec![0], vec![]));
        let (counts, results) = map_threads(8, &[1]);
        assert_eq!(counts, [1]);
        assert_ne!(results[0].1, std::thread::current().id());
    }

    #[test]
    fn workers_run_concurrently() {
        let started = AtomicUsize::new(0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let (_, overlapped) = parallel_map(
            2,
            &[(), ()],
            || (),
            |(), drive| {
                drive(&mut |()| {
                    started.fetch_add(1, Ordering::SeqCst);
                    while started.load(Ordering::SeqCst) < 2 {
                        if std::time::Instant::now() > deadline {
                            return false;
                        }
                        std::thread::yield_now();
                    }
                    true
                });
            },
        );
        assert_eq!(overlapped, [true, true]);
    }

    #[test]
    fn panic_propagates() {
        let items: Vec<usize> = (0..100).collect();
        let result = std::panic::catch_unwind(|| {
            parallel_map(
                4,
                &items,
                || (),
                |(), drive| {
                    drive(&mut |&item| {
                        if item == 10 {
                            std::panic::panic_any(item);
                        }
                    });
                },
            )
        });
        assert_eq!(*result.unwrap_err().downcast::<usize>().unwrap(), 10);
    }

    #[test]
    fn abort_guard_flags_only_on_panic() {
        let abort = AtomicBool::new(false);
        drop(AbortOnPanic(&abort));
        assert!(!abort.load(Ordering::Relaxed));
        let _ = std::panic::catch_unwind(|| {
            let _guard = AbortOnPanic(&abort);
            panic!("boom");
        });
        assert!(abort.load(Ordering::Relaxed));
    }

    #[test]
    fn workers_have_large_stacks() {
        fn recurse(depth: usize) -> usize {
            let buf = std::hint::black_box([depth as u8; 1024]);
            if depth == 0 {
                buf[0] as usize
            } else {
                recurse(depth - 1) + buf[1] as usize
            }
        }
        // needs well over the default 2 MiB thread stack
        for items in [&[6000, 6000][..], &[6000]] {
            let (_, results) = parallel_map(
                2,
                items,
                || (),
                |(), drive| drive(&mut |&depth| recurse(depth)),
            );
            assert_eq!(results.len(), items.len());
        }
    }
}
