use std::collections::HashMap;
use std::hash::Hash;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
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
pub const WORKER_STACK_SIZE: usize = 16 << 20;

/// Sets the flag if the current thread unwinds while this is alive.
struct AbortOnPanic<'a>(&'a AtomicBool);

impl Drop for AbortOnPanic<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.store(true, Ordering::Relaxed);
        }
    }
}

/// Calls `run` on `threads` threads, each with its own result of `init` (called on the current
/// thread), returning the results. If `inline`, a single state runs on the current thread instead.
/// If a thread panics, the panic is propagated once all threads have finished. If a thread cannot
/// be spawned, `stop` is called to make the already spawned ones finish early before panicking.
fn run_on_threads<I: Send, O: Send>(
    inline: bool,
    threads: usize,
    mut init: impl FnMut() -> I,
    run: impl Fn(I) -> O + Sync,
    stop: impl Fn(),
) -> Vec<O> {
    if inline {
        return vec![run(init())];
    }
    let states: Vec<_> = (0..threads).map(|_| init()).collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = states
            .into_iter()
            .map(|state| {
                std::thread::Builder::new()
                    .stack_size(WORKER_STACK_SIZE)
                    .spawn_scoped(scope, || run(state))
                    .unwrap_or_else(|e| {
                        stop();
                        panic!("spawning extraction thread: {e}")
                    })
            })
            .collect();
        let joined: Vec<_> = handles.into_iter().map(|h| h.join()).collect();
        joined
            .into_iter()
            .map(|r| r.unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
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
    init: impl FnMut() -> I,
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
    let outputs = run_on_threads(inline, threads, init, run, || {
        abort.store(true, Ordering::Relaxed);
    });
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

/// Collects `roots` and everything they transitively depend on according to `deps_of`, returning
/// those nodes and, for each of them, the indexes of its dependencies, as expected by
/// [`for_each_in_dependency_order`].
pub fn dependency_closure<T: Copy + Eq + Hash, D: IntoIterator<Item = T>>(
    roots: impl IntoIterator<Item = T>,
    deps_of: impl Fn(T) -> D,
) -> (Vec<T>, Vec<Vec<usize>>) {
    let mut nodes = Vec::new();
    let mut index = HashMap::new();
    let mut add = |nodes: &mut Vec<T>, node| {
        *index.entry(node).or_insert_with(|| {
            nodes.push(node);
            nodes.len() - 1
        })
    };
    for root in roots {
        add(&mut nodes, root);
    }
    let mut deps = Vec::new();
    while deps.len() < nodes.len() {
        let node_deps = deps_of(nodes[deps.len()])
            .into_iter()
            .map(|dep| add(&mut nodes, dep))
            .collect();
        deps.push(node_deps);
    }
    (nodes, deps)
}

struct Schedule {
    ready: Vec<usize>,
    missing_deps: Vec<usize>,
    running: usize,
    abort: bool,
}

/// Marks a node as finished when dropped, releasing its dependents unless unwinding.
struct Finish<'a> {
    node: usize,
    schedule: &'a Mutex<Schedule>,
    wakeup: &'a Condvar,
    dependents: &'a [Vec<usize>],
}

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        let mut schedule = self.schedule.lock().unwrap();
        schedule.running -= 1;
        if std::thread::panicking() {
            schedule.abort = true;
        } else {
            for &dependent in &self.dependents[self.node] {
                schedule.missing_deps[dependent] -= 1;
                if schedule.missing_deps[dependent] == 0 {
                    schedule.ready.push(dependent);
                }
            }
        }
        self.wakeup.notify_all();
    }
}

/// Calls `work` on each node of a dependency graph on up to `threads` threads, only once all
/// dependencies of that node have completed. `deps[i]` lists the nodes `i` depends on, and nodes
/// on or depending on a cycle are skipped. `init` is called on the current thread for each thread.
///
/// If `work` panics, the other threads stop starting nodes and the panic is propagated once they
/// finish.
pub fn for_each_in_dependency_order<I: Send>(
    threads: usize,
    deps: &[Vec<usize>],
    init: impl FnMut() -> I,
    work: impl Fn(&mut I, usize) + Sync,
) {
    let mut dependents = vec![Vec::new(); deps.len()];
    for (node, node_deps) in deps.iter().enumerate() {
        for &dep in node_deps {
            dependents[dep].push(node);
        }
    }
    let missing_deps: Vec<_> = deps.iter().map(Vec::len).collect();
    let ready = (0..deps.len()).filter(|&i| missing_deps[i] == 0).collect();
    let schedule = Mutex::new(Schedule {
        ready,
        missing_deps,
        running: 0,
        abort: false,
    });
    let wakeup = Condvar::new();
    let run = |mut state: I| {
        loop {
            let node = {
                let mut schedule = schedule.lock().unwrap();
                loop {
                    if schedule.abort {
                        return;
                    }
                    if let Some(node) = schedule.ready.pop() {
                        schedule.running += 1;
                        break node;
                    }
                    if schedule.running == 0 {
                        return;
                    }
                    schedule = wakeup.wait(schedule).unwrap();
                }
            };
            let _finish = Finish {
                node,
                schedule: &schedule,
                wakeup: &wakeup,
                dependents: &dependents,
            };
            work(&mut state, node);
        }
    };
    run_on_threads(
        threads <= 1,
        threads.clamp(1, deps.len().max(1)),
        init,
        run,
        || {
            schedule.lock().unwrap().abort = true;
            wakeup.notify_all();
        },
    );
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

    fn run_graph(threads: usize, deps: &[Vec<usize>]) -> Vec<usize> {
        let done: Vec<_> = deps.iter().map(|_| AtomicBool::new(false)).collect();
        let order = Mutex::new(Vec::new());
        let (running, max_running) = (AtomicUsize::new(0), AtomicUsize::new(0));
        for_each_in_dependency_order(
            threads,
            deps,
            || (),
            |(), node| {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                max_running.fetch_max(now, Ordering::SeqCst);
                assert!(deps[node].iter().all(|&d| done[d].load(Ordering::SeqCst)));
                std::thread::sleep(std::time::Duration::from_millis(1));
                done[node].store(true, Ordering::SeqCst);
                order.lock().unwrap().push(node);
                running.fetch_sub(1, Ordering::SeqCst);
            },
        );
        assert!(max_running.into_inner() <= threads.max(1));
        order.into_inner().unwrap()
    }

    #[test]
    fn dependency_closure_excludes_unrelated_nodes() {
        // 0 -> 1 -> 2, 3 -> 2, 4 -> 0 and 5 are unrelated to the root 0
        let graph = [vec![1], vec![2], vec![], vec![2], vec![0], vec![]];
        let (nodes, deps) = dependency_closure([0, 0], |node: usize| graph[node].clone());
        assert_eq!(nodes, [0, 1, 2]);
        assert_eq!(deps, [vec![1], vec![2], vec![]]);
    }

    #[test]
    fn dependency_order_is_respected() {
        // a diamond on top of independent chains
        let mut deps = vec![vec![], vec![0], vec![0], vec![1, 2]];
        for i in 4..40 {
            deps.push(if i % 4 == 0 { vec![] } else { vec![i - 1, 3] });
        }
        for threads in [1, 2, 8] {
            let mut order = run_graph(threads, &deps);
            order.sort_unstable();
            assert_eq!(order, (0..deps.len()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn empty_graph_terminates() {
        assert_eq!(run_graph(4, &[]), Vec::<usize>::new());
    }

    #[test]
    fn cycles_are_skipped() {
        let deps = [vec![1], vec![0], vec![1], vec![], vec![3], vec![5]];
        for threads in [1, 4] {
            let mut order = run_graph(threads, &deps);
            order.sort_unstable();
            assert_eq!(order, [3, 4]);
        }
    }

    #[test]
    fn dependency_order_panic_propagates() {
        /// Flags when a worker's state is dropped by unwinding, which happens after the
        /// scheduler has recorded the panic.
        struct OnUnwind<'a>(&'a AtomicBool);
        impl Drop for OnUnwind<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
        }
        // `49` is started first, and the other ready nodes are queued behind it
        let deps: Vec<_> = (0..100)
            .map(|i| if i < 50 { vec![] } else { vec![49] })
            .collect();
        let started = AtomicUsize::new(0);
        let unwound = AtomicBool::new(false);
        let result = std::panic::catch_unwind(|| {
            for_each_in_dependency_order(
                2,
                &deps,
                || OnUnwind(&unwound),
                |_, node| {
                    started.fetch_add(1, Ordering::SeqCst);
                    if node == 49 {
                        std::panic::panic_any(node);
                    }
                    while !unwound.load(Ordering::SeqCst) {
                        std::thread::yield_now();
                    }
                },
            );
        });
        assert_eq!(*result.unwrap_err().downcast::<usize>().unwrap(), 49);
        // after the panic no queued node or dependent is started
        assert!(started.into_inner() <= 2);
    }

    #[test]
    fn dependency_order_runs_in_parallel() {
        let arrived = AtomicUsize::new(0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        for_each_in_dependency_order(
            2,
            &[vec![], vec![]],
            || (),
            |(), _| {
                arrived.fetch_add(1, Ordering::SeqCst);
                while arrived.load(Ordering::SeqCst) < 2 {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "nodes did not overlap"
                    );
                    std::thread::yield_now();
                }
            },
        );
    }
}
