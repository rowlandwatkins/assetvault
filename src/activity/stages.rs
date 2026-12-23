//! Structured, session-only task-stage telemetry for the Activity summary.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityTab {
    Tasks,
    Downloads,
}

impl ActivityTab {
    pub const ALL: [Self; 2] = [Self::Tasks, Self::Downloads];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tasks => "Tasks",
            Self::Downloads => "Downloads",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskStage {
    MediaMetadata,
    Thumbnails,
    Hashing,
    MachineLearning,
    VaultImport,
    Downloads,
}

impl TaskStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::MediaMetadata => "Media metadata",
            Self::Thumbnails => "Thumbnails",
            Self::Hashing => "Hashing",
            Self::MachineLearning => "ML",
            Self::VaultImport => "Vault import",
            Self::Downloads => "Downloads",
        }
    }

    pub fn tab(self) -> ActivityTab {
        match self {
            Self::MediaMetadata | Self::Thumbnails | Self::MachineLearning | Self::VaultImport => {
                ActivityTab::Tasks
            }
            Self::Hashing | Self::Downloads => ActivityTab::Downloads,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageUnit {
    Files,
    Bytes,
    Operations,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageState {
    Idle,
    Active,
    Completed,
    Partial,
    Failed,
    Cancelled,
}

impl StageState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Active => "Active",
            Self::Completed => "Completed",
            Self::Partial => "Partial",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageOutcome {
    Completed,
    Partial,
    Failed,
    Cancelled,
}

impl From<StageOutcome> for StageState {
    fn from(outcome: StageOutcome) -> Self {
        match outcome {
            StageOutcome::Completed => Self::Completed,
            StageOutcome::Partial => Self::Partial,
            StageOutcome::Failed => Self::Failed,
            StageOutcome::Cancelled => Self::Cancelled,
        }
    }
}

#[derive(Clone, Debug)]
pub struct StageProgress {
    pub stage: TaskStage,
    pub state: StageState,
    pub unit: StageUnit,
    pub total: Option<u64>,
    pub pending: Option<u64>,
    pub queued: Option<u64>,
    pub active: u64,
    pub processed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub cancelled: u64,
    pub fraction: Option<f32>,
    pub eta: Option<Duration>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct StageSnapshot {
    pub rows: Vec<StageProgress>,
}

#[derive(Clone, Copy, Debug)]
struct RateSample {
    at: Instant,
    processed: u64,
}

#[derive(Debug)]
struct RunState {
    stage: TaskStage,
    unit: StageUnit,
    total: Option<u64>,
    started: u64,
    processed: u64,
    failed: u64,
    skipped: u64,
    cancelled: u64,
    state: StageState,
    last_error: Option<String>,
    samples: VecDeque<RateSample>,
}

impl RunState {
    fn pending(&self) -> Option<u64> {
        self.total.map(|total| {
            total.saturating_sub(self.processed + self.failed + self.skipped)
        })
    }

    fn queued(&self) -> Option<u64> {
        self.total.map(|total| total.saturating_sub(self.started))
    }

    fn active(&self) -> u64 {
        self.started
            .saturating_sub(self.processed + self.failed + self.skipped)
    }

    fn fraction(&self) -> Option<f32> {
        self.total
            .filter(|total| *total > 0)
            .map(|total| (self.processed as f32 / total as f32).clamp(0., 1.))
    }

    fn record(&mut self, now: Instant) {
        self.samples.push_back(RateSample {
            at: now,
            processed: self.processed,
        });
        let cutoff = now - Duration::from_secs(10);
        while self.samples.front().is_some_and(|sample| sample.at < cutoff) {
            self.samples.pop_front();
        }
    }

    fn rate(&self, now: Instant) -> Option<f64> {
        if self.state != StageState::Active || self.samples.len() < 2 {
            return None;
        }
        let cutoff = now - Duration::from_secs(10);
        let mut samples = self.samples.iter().filter(|sample| sample.at >= cutoff);
        let first = samples.next()?;
        let last = samples.next_back()?;
        let elapsed = last.at.duration_since(first.at).as_secs_f64();
        if elapsed < 2. {
            return None;
        }
        let completed = last.processed.saturating_sub(first.processed);
        (completed > 0).then_some(completed as f64 / elapsed)
    }

}

#[derive(Debug, Default)]
struct RegistryInner {
    next_id: u64,
    runs: BTreeMap<u64, RunState>,
}

/// Cloneable registry; clones share the same underlying run states.
#[derive(Clone, Debug, Default)]
pub struct StageRegistry {
    inner: Arc<Mutex<RegistryInner>>,
}

impl StageRegistry {
    pub fn begin(&self, stage: TaskStage, total: Option<u64>, unit: StageUnit) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        inner.next_id += 1;
        let id = inner.next_id;
        let now = Instant::now();
        inner.runs.insert(
            id,
            RunState {
                stage,
                unit,
                total,
                started: 0,
                processed: 0,
                failed: 0,
                skipped: 0,
                cancelled: 0,
                state: StageState::Active,
                last_error: None,
                samples: VecDeque::from([RateSample {
                    at: now,
                    processed: 0,
                }]),
            },
        );
        let mut finished: Vec<u64> = inner
            .runs
            .iter()
            .filter(|(_, run)| run.stage == stage && run.state != StageState::Active)
            .map(|(id, _)| *id)
            .collect();
        finished.sort_unstable_by(|a, b| b.cmp(a));
        for old in finished.into_iter().skip(30) {
            inner.runs.remove(&old);
        }
        id
    }

    pub fn set_total(&self, id: u64, total: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.total = Some(total);
            run.record(Instant::now());
        }
    }

    pub fn start(&self, id: u64, amount: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.started = run.started.saturating_add(amount);
            if let Some(total) = run.total {
                run.started = run.started.min(total);
            }
            run.state = StageState::Active;
            run.record(Instant::now());
        }
    }

    pub fn set_processed(&self, id: u64, value: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.processed = run.total.map_or(value, |total| value.min(total));
            run.record(Instant::now());
        }
    }

    pub fn add_processed(&self, id: u64, amount: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.processed = run.processed.saturating_add(amount);
            if let Some(total) = run.total {
                run.processed = run.processed.min(total);
            }
            run.record(Instant::now());
        }
    }

    pub fn set_failed(&self, id: u64, value: u64, error: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.failed = run.total.map_or(value, |total| value.min(total));
            if error.is_some() {
                run.last_error = error;
            }
            run.record(Instant::now());
        }
    }

    pub fn add_failed(&self, id: u64, amount: u64, error: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.failed = run.failed.saturating_add(amount);
            if let Some(total) = run.total {
                run.failed = run.failed.min(total);
            }
            if error.is_some() {
                run.last_error = error;
            }
            run.record(Instant::now());
        }
    }

    pub fn set_skipped(&self, id: u64, value: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.skipped = value;
            run.record(Instant::now());
        }
    }

    pub fn finish(&self, id: u64, outcome: StageOutcome) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.state = outcome.into();
            run.record(Instant::now());
        }
    }

    pub fn finish_current(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.state = if run.failed > 0 && run.processed > 0 {
                StageOutcome::Partial.into()
            } else if run.failed > 0 {
                StageOutcome::Failed.into()
            } else {
                StageOutcome::Completed.into()
            };
            run.record(Instant::now());
        }
    }

    pub fn cancel(&self, id: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(run) = inner.runs.get_mut(&id)
            && run.state == StageState::Active
        {
            run.cancelled = run.cancelled.saturating_add(1);
            run.state = StageOutcome::Cancelled.into();
            run.record(Instant::now());
        }
    }

    pub fn clear_finished_for_tab(&self, tab: ActivityTab) {
        self.inner.lock().unwrap().runs.retain(|_, run| {
            run.state == StageState::Active || run.stage.tab() != tab
        });
    }

    pub fn active_run_count_except(&self, except: Option<u64>) -> usize {
        self.inner
            .lock()
            .unwrap()
            .runs
            .iter()
            .filter(|(id, run)| {
                except.is_none_or(|except_id| **id != except_id)
                    && run.state == StageState::Active
            })
            .count()
    }

    pub fn finished_run_count_for_tab(&self, tab: ActivityTab) -> usize {
        self.inner
            .lock()
            .unwrap()
            .runs
            .values()
            .filter(|run| run.state != StageState::Active && run.stage.tab() == tab)
            .count()
    }

    pub fn active_run_count_for_tab(
        &self,
        tab: ActivityTab,
        except: Option<u64>,
    ) -> usize {
        self.inner
            .lock()
            .unwrap()
            .runs
            .iter()
            .filter(|(id, run)| {
                except.is_none_or(|except_id| **id != except_id)
                    && run.state == StageState::Active
                    && run.stage.tab() == tab
            })
            .count()
    }

    pub fn snapshot(&self) -> StageSnapshot {
        let inner = self.inner.lock().unwrap();
        let now = Instant::now();
        let mut aggregates: BTreeMap<TaskStage, Aggregate> = BTreeMap::new();
        for (id, run) in &inner.runs {
            let aggregate = aggregates.entry(run.stage).or_default();
            aggregate.add(*id, run, now);
        }
        let mut rows: Vec<StageProgress> = aggregates
            .into_iter()
            .map(|(stage, aggregate)| aggregate.finish(stage))
            .collect();
        rows.sort_by_key(|row| row.stage);
        StageSnapshot { rows }
    }
}

#[derive(Debug)]
struct Aggregate {
    unit: Option<StageUnit>,
    total: Option<u64>,
    pending: Option<u64>,
    queued: Option<u64>,
    active: u64,
    processed: u64,
    failed: u64,
    skipped: u64,
    cancelled: u64,
    current_processed: u64,
    current_total: Option<u64>,
    pending_eta: Option<u64>,
    rate: f64,
    rate_complete: bool,
    has_active: bool,
    latest_id: u64,
    latest_state: StageState,
    latest_fraction: Option<f32>,
    last_error: Option<String>,
    error_id: u64,
    eta: Option<Duration>,
}

impl Default for Aggregate {
    fn default() -> Self {
        Self {
            unit: None,
            total: Some(0),
            pending: Some(0),
            queued: Some(0),
            active: 0,
            processed: 0,
            failed: 0,
            skipped: 0,
            cancelled: 0,
            current_processed: 0,
            current_total: Some(0),
            pending_eta: Some(0),
            rate: 0.,
            rate_complete: true,
            has_active: false,
            latest_id: 0,
            latest_state: StageState::Idle,
            latest_fraction: None,
            last_error: None,
            error_id: 0,
            eta: None,
        }
    }
}

impl Aggregate {
    fn add(&mut self, id: u64, run: &RunState, now: Instant) {
        self.unit = Some(run.unit);
        add_optional(&mut self.total, run.total);
        self.processed = self.processed.saturating_add(run.processed);
        self.failed = self.failed.saturating_add(run.failed);
        self.skipped = self.skipped.saturating_add(run.skipped);
        self.cancelled = self.cancelled.saturating_add(run.cancelled);
        if id >= self.latest_id {
            self.latest_id = id;
            self.latest_state = run.state;
            self.latest_fraction = run.fraction();
        }
        if run.last_error.is_some() && id >= self.error_id {
            self.error_id = id;
            self.last_error = run.last_error.clone();
        }
        if run.state != StageState::Active {
            return;
        }
        self.has_active = true;
        add_optional(&mut self.pending, run.pending());
        add_optional(&mut self.queued, run.queued());
        add_optional(&mut self.pending_eta, run.pending());
        add_optional(&mut self.current_total, run.total);
        self.active = self.active.saturating_add(run.active());
        self.current_processed = self.current_processed.saturating_add(run.processed);
        if let Some(rate) = run.rate(now) {
            self.rate += rate;
        } else {
            self.rate_complete = false;
        }
        if self.rate_complete {
            self.eta = match (self.pending_eta, self.rate > 0.) {
                (Some(0), _) => Some(Duration::ZERO),
                (Some(pending), true) => {
                    Some(Duration::from_secs_f64((pending as f64 / self.rate).ceil()))
                }
                _ => None,
            };
        } else {
            self.eta = None;
        }
    }

    fn finish(self, stage: TaskStage) -> StageProgress {
        let fraction = if self.has_active {
            self.current_total
                .filter(|total| *total > 0)
                .map(|total| (self.current_processed as f32 / total as f32).clamp(0., 1.))
        } else {
            self.latest_fraction
        };
        StageProgress {
            stage,
            state: if self.has_active {
                StageState::Active
            } else {
                self.latest_state
            },
            unit: self.unit.unwrap_or(StageUnit::Files),
            total: self.total,
            pending: self.pending,
            queued: self.queued,
            active: self.active,
            processed: self.processed,
            failed: self.failed,
            skipped: self.skipped,
            cancelled: self.cancelled,
            fraction,
            eta: self.eta,
            last_error: self.last_error,
        }
    }
}

fn add_optional(target: &mut Option<u64>, value: Option<u64>) {
    match (target.as_mut(), value) {
        (Some(target), Some(value)) => *target = target.saturating_add(value),
        (Some(_), None) => *target = None,
        (None, _) => {}
    }
}

/// A worker-held run token. Dropping it finishes the run from its counters
/// unless the producer explicitly finished or cancelled it first.
pub struct StageRunGuard {
    registry: StageRegistry,
    id: u64,
    armed: AtomicBool,
}

impl StageRunGuard {
    pub fn new(registry: &StageRegistry, id: u64) -> Self {
        Self {
            registry: registry.clone(),
            id,
            armed: AtomicBool::new(true),
        }
    }

    pub fn start(&self, amount: u64) {
        self.registry.start(self.id, amount);
    }

    pub fn complete(&self, amount: u64) {
        self.registry.add_processed(self.id, amount);
    }

    pub fn fail(&self, amount: u64, error: Option<String>) {
        self.registry.add_failed(self.id, amount, error);
    }

}

impl Drop for StageRunGuard {
    fn drop(&mut self) {
        if self.armed.swap(false, Ordering::Relaxed) {
            self.registry.finish_current(self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_runs_aggregate_without_losing_work() {
        let registry = StageRegistry::default();
        let first = registry.begin(TaskStage::Thumbnails, Some(10), StageUnit::Files);
        let second = registry.begin(TaskStage::Thumbnails, Some(5), StageUnit::Files);
        registry.start(first, 10);
        registry.start(second, 5);
        registry.add_processed(first, 4);
        registry.add_processed(second, 2);
        registry.add_failed(second, 1, Some("bad image".into()));
        let snapshot = registry.snapshot();
        let row = &snapshot.rows[0];
        assert_eq!(row.pending, Some(8));
        assert_eq!(row.queued, Some(0));
        assert_eq!(row.active, 8);
        assert_eq!(row.processed, 6);
        assert_eq!(row.failed, 1);
        assert_eq!(row.last_error.as_deref(), Some("bad image"));
        registry.finish(first, StageOutcome::Completed);
        registry.finish(second, StageOutcome::Partial);
        let row = &registry.snapshot().rows[0];
        assert_eq!(row.pending, Some(0));
        assert_eq!(row.state, StageState::Partial);
    }

    #[test]
    fn indeterminate_work_has_no_fake_fraction_or_pending_count() {
        let registry = StageRegistry::default();
        let id = registry.begin(TaskStage::Downloads, None, StageUnit::Files);
        registry.start(id, 1);
        registry.set_processed(id, 3);
        registry.set_skipped(id, 2);
        let row = &registry.snapshot().rows[0];
        assert_eq!(row.pending, None);
        assert_eq!(row.fraction, None);
        assert_eq!(row.processed, 3);
        assert_eq!(row.skipped, 2);
    }

    #[test]
    fn eta_requires_recent_rate_samples() {
        let registry = StageRegistry::default();
        let id = registry.begin(TaskStage::Hashing, Some(100), StageUnit::Bytes);
        registry.start(id, 100);
        registry.set_processed(id, 10);
        assert_eq!(registry.snapshot().rows[0].eta, None);
        let now = Instant::now();
        {
            let mut inner = registry.inner.lock().unwrap();
            let run = inner.runs.get_mut(&id).unwrap();
            run.samples.clear();
            run.samples.push_back(RateSample {
                at: now - Duration::from_secs(5),
                processed: 10,
            });
            run.processed = 50;
            run.samples.push_back(RateSample {
                at: now,
                processed: 50,
            });
        }
        let snapshot = registry.snapshot();
        assert!(snapshot.rows[0].eta.is_some());
        assert!(snapshot.rows[0].eta.unwrap() >= Duration::from_secs(6));
    }

    #[test]
    fn active_runs_are_not_trimmed() {
        let registry = StageRegistry::default();
        for _ in 0..35 {
            registry.begin(TaskStage::MachineLearning, Some(1), StageUnit::Operations);
        }
        assert_eq!(
            registry.active_run_count_for_tab(ActivityTab::Tasks, None),
            35
        );
    }

    #[test]
    fn cancellation_and_stale_updates_are_idempotent() {
        let registry = StageRegistry::default();
        let cancelled = registry.begin(TaskStage::Thumbnails, Some(2), StageUnit::Files);
        {
            let guard = StageRunGuard::new(&registry, cancelled);
            guard.start(2);
            registry.cancel(cancelled);
        }
        registry.set_processed(cancelled, 99);
        registry.add_failed(cancelled, 1, Some("late failure".into()));
        registry.finish(cancelled, StageOutcome::Completed);
        let row = &registry.snapshot().rows[0];
        assert_eq!(row.state, StageState::Cancelled);
        assert_eq!(row.processed, 0);
        assert_eq!(row.failed, 0);
        assert_eq!(row.cancelled, 1);

        let completed = registry.begin(TaskStage::Hashing, Some(2), StageUnit::Bytes);
        registry.start(completed, 2);
        registry.add_processed(completed, 1);
        registry.finish(completed, StageOutcome::Completed);
        registry.add_processed(completed, 1);
        registry.cancel(completed);
        let snapshot = registry.snapshot();
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.stage == TaskStage::Hashing)
            .unwrap();
        assert_eq!(row.state, StageState::Completed);
        assert_eq!(row.processed, 1);
        assert_eq!(row.cancelled, 0);
    }

    #[test]
    fn clear_finished_preserves_only_active_runs() {
        let registry = StageRegistry::default();
        let finished = registry.begin(TaskStage::MachineLearning, Some(1), StageUnit::Files);
        let active = registry.begin(TaskStage::MachineLearning, Some(2), StageUnit::Files);
        registry.finish(finished, StageOutcome::Completed);
        registry.clear_finished_for_tab(ActivityTab::Tasks);
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.rows.len(), 1);
        assert_eq!(snapshot.rows[0].total, Some(2));
        assert_eq!(snapshot.rows[0].state, StageState::Active);
        assert_eq!(active, 2);
    }

    #[test]
    fn guard_drop_finishes_from_counters() {
        let registry = StageRegistry::default();
        let id = registry.begin(TaskStage::MediaMetadata, Some(2), StageUnit::Files);
        {
            let guard = StageRunGuard::new(&registry, id);
            guard.start(2);
            guard.complete(1);
            guard.fail(1, Some("decode failed".into()));
        }
        let row = &registry.snapshot().rows[0];
        assert_eq!(row.state, StageState::Partial);
        assert_eq!(row.processed, 1);
        assert_eq!(row.failed, 1);
    }
}
