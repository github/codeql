use crate::diagnostics::ExtractionStep;
use crate::parallel::WORKER_STACK_SIZE;
use ra_ap_project_model::ProjectManifest;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;
use tracing::{error, warn};

type Loaded<W> = (Option<W>, ExtractionStep);

/// Workspaces loaded from manifests, keeping the `capacity` most recently used ones so that they
/// need not be reloaded when extracting dependencies. Optionally, the manifest that is going to be
/// requested next is loaded in the background meanwhile. At most `capacity + 1` workspaces are
/// held at any time.
pub struct LoadedWorkspaces<'m, W, L> {
    /// Most recently used last.
    loaded: Vec<(&'m ProjectManifest, W)>,
    prefetched: Option<(&'m ProjectManifest, JoinHandle<Loaded<W>>)>,
    load: Arc<L>,
    capacity: usize,
    prefetch: bool,
}

impl<'m, W, L> LoadedWorkspaces<'m, W, L>
where
    W: Send + 'static,
    L: Fn(&ProjectManifest) -> Option<W> + Send + Sync + 'static,
{
    pub fn new(capacity: usize, prefetch: bool, load: L) -> Self {
        assert!(capacity > 0);
        Self {
            loaded: Vec::with_capacity(capacity),
            prefetched: None,
            load: Arc::new(load),
            capacity,
            prefetch,
        }
    }

    pub fn contains(&self, manifest: &ProjectManifest) -> bool {
        self.loaded.iter().any(|(m, _)| *m == manifest)
    }

    /// Returns the workspace of `manifest`, loading it unless still loaded, or `None` if it cannot
    /// be loaded. Then starts loading `next` in the background, if prefetching is enabled.
    pub fn get(
        &mut self,
        manifest: &'m ProjectManifest,
        next: Option<&'m ProjectManifest>,
        steps: &mut Vec<ExtractionStep>,
    ) -> Option<&W> {
        let found = if let Some(index) = self.loaded.iter().position(|(m, _)| *m == manifest) {
            let entry = self.loaded.remove(index);
            self.loaded.push(entry);
            true
        } else {
            let prefetched = self.take_prefetched(manifest, steps);
            let (workspace, step) = prefetched.unwrap_or_else(|| load_timed(&*self.load, manifest));
            steps.push(step);
            workspace.is_some_and(|workspace| {
                // evict before starting the next prefetch to bound the number of workspaces held
                if self.loaded.len() == self.capacity {
                    self.loaded.remove(0);
                }
                self.loaded.push((manifest, workspace));
                true
            })
        };
        if let Some(next) = next {
            self.start_prefetch(next);
        }
        let (_, workspace) = self.loaded.last().filter(|_| found)?;
        Some(workspace)
    }

    fn take_prefetched(
        &mut self,
        manifest: &ProjectManifest,
        steps: &mut Vec<ExtractionStep>,
    ) -> Option<Loaded<W>> {
        let (prefetched, handle) = self.prefetched.take()?;
        let loaded = handle
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
        if prefetched == manifest {
            return Some(loaded);
        }
        warn!("discarding {prefetched}, loaded in the background instead of {manifest}");
        steps.push(loaded.1);
        None
    }

    fn start_prefetch(&mut self, next: &'m ProjectManifest) {
        if !self.prefetch || self.prefetched.is_some() || self.contains(next) {
            return;
        }
        let load = Arc::clone(&self.load);
        let manifest = next.clone();
        match std::thread::Builder::new()
            .stack_size(WORKER_STACK_SIZE)
            .spawn(move || load_timed(&*load, &manifest))
        {
            Ok(handle) => self.prefetched = Some((next, handle)),
            // `next` is then loaded when requested
            Err(e) => warn!("cannot load {next} in the background: {e}"),
        }
    }
}

impl<W, L> Drop for LoadedWorkspaces<'_, W, L> {
    fn drop(&mut self) {
        // do not leave cargo or proc-macro server processes behind
        if let Some((manifest, handle)) = self.prefetched.take()
            && handle.join().is_err()
        {
            error!("loading {manifest} in the background panicked");
        }
    }
}

fn load_timed<W>(
    load: &impl Fn(&ProjectManifest) -> Option<W>,
    manifest: &ProjectManifest,
) -> Loaded<W> {
    let before = Instant::now();
    let ret = load(manifest);
    (ret, ExtractionStep::load_manifest(before, manifest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Stats {
        loads: Mutex<Vec<String>>,
        live: AtomicUsize,
        peak: AtomicUsize,
    }

    struct Workspace(String, Arc<Stats>);

    impl Drop for Workspace {
        fn drop(&mut self) {
            self.1.live.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn manifests(names: &[&str]) -> Vec<ProjectManifest> {
        let root = crate::cwd().unwrap();
        names
            .iter()
            .map(|name| ProjectManifest::from_manifest_file(root.join(name).join("Cargo.toml")))
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// Loads workspaces named after their directory, failing for `broken`.
    fn loader(stats: &Arc<Stats>) -> impl Fn(&ProjectManifest) -> Option<Workspace> + use<> {
        let stats = Arc::clone(stats);
        move |manifest| {
            let name = manifest.manifest_path().parent().file_name()?.to_owned();
            // test threads are named, background loading ones are not
            let background = std::thread::current().name().is_none();
            let entry = format!("{name}{}", if background { " (background)" } else { "" });
            stats.loads.lock().unwrap().push(entry);
            if name == "broken" {
                return None;
            }
            let live = stats.live.fetch_add(1, Ordering::SeqCst) + 1;
            stats.peak.fetch_max(live, Ordering::SeqCst);
            Some(Workspace(name, Arc::clone(&stats)))
        }
    }

    #[test]
    fn reuses_most_recently_used_workspaces() {
        let stats = Arc::default();
        let [a, b, c, broken]: &[_; 4] = &manifests(&["a", "b", "c", "broken"]).try_into().unwrap();
        let mut loaded = LoadedWorkspaces::new(2, false, loader(&stats));
        let mut steps = Vec::new();
        for manifest in [a, b, a, c, b, broken, broken] {
            let got = loaded.get(manifest, None, &mut steps).map(|w| w.0.clone());
            assert_eq!(got.is_some(), manifest != broken);
        }
        // `c` evicts `b`, the least recently used; failed loads are not kept
        assert_eq!(
            *stats.loads.lock().unwrap(),
            ["a", "b", "c", "b", "broken", "broken"]
        );
        assert_eq!(steps.len(), 6);
        assert!(loaded.contains(c) && loaded.contains(b) && !loaded.contains(a));
    }

    #[test]
    fn prefetches_next_workspace_within_bound() {
        let stats = Arc::default();
        let all = manifests(&["a", "b", "broken", "c", "d"]);
        let mut loaded = LoadedWorkspaces::new(2, true, loader(&stats));
        let mut steps = Vec::new();
        for (i, manifest) in all.iter().enumerate() {
            let got = loaded.get(manifest, all.get(i + 1), &mut steps);
            assert_eq!(got.is_some(), i != 2);
        }
        assert_eq!(
            *stats.loads.lock().unwrap(),
            [
                "a",
                "b (background)",
                "broken (background)",
                "c (background)",
                "d (background)"
            ]
        );
        assert_eq!(steps.len(), 5);
        assert!(stats.peak.load(Ordering::SeqCst) <= 3);
        drop(loaded);
        assert_eq!(stats.live.load(Ordering::SeqCst), 0);
    }
}
