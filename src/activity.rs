//! Session-only activity. The downloader has a shared observer and database,
//! so run one immutable transfer at a time, even across workspaces.
mod panel;
mod stages;
use super::*;
use crate::civitai_download::Config;
use crate::model_record::{Check, archive::Archive};
pub use stages::*;
use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

pub const DEFAULT_HEIGHT: f32 = 360.;
pub fn height(preferred: f32, viewport: f32) -> f32 {
    preferred
        .round()
        .clamp(96., 480.)
        .min((viewport - 240.).max(64.))
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Completed,
    Cancelled,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MlKind {
    Import,
    Faces,
    Tags,
}

impl MlKind {
    fn stage(self) -> TaskStage {
        match self {
            Self::Import => TaskStage::VaultImport,
            Self::Faces | Self::Tags => TaskStage::MachineLearning,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MlState {
    Running,
    Completed,
    Partial,
    Failed,
    Cancelled,
}

impl MlState {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Completed => "Completed",
            Self::Partial => "Partial",
            Self::Failed => "Failed",
            Self::Cancelled => "Cancelled",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MlJob {
    pub id: usize,
    #[allow(
        dead_code,
        reason = "intentionally retained for Activity job-type filtering"
    )]
    pub kind: MlKind,
    pub stage: TaskStage,
    pub stage_run: Option<u64>,
    cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    pub label: String,
    pub state: MlState,
    pub detail: String,
}
#[derive(Clone)]
enum Transfer {
    Media(Config),
    File(FileTask),
}
#[derive(Clone)]
enum FileTask {
    Download(weights::Download),
    Verify(Arc<Check>),
    Archive(Arc<Archive>),
}
impl FileTask {
    fn bytes(&self) -> u64 {
        match self {
            Self::Download(job) => job.source.bytes,
            Self::Verify(job) => job.bytes(),
            Self::Archive(job) => job.bytes(),
        }
    }
    fn run(&self, progress: &weights::Progress) -> Result<(), weights::Failure> {
        match self {
            Self::Download(job) => job.run(progress),
            Self::Verify(job) => job.run(progress),
            Self::Archive(job) => job.run(progress),
        }
    }
}
fn file_progress(total: u64, progress: &weights::Progress, elapsed: f64) -> String {
    if progress.cancel.load(Relaxed) {
        return "Cancelling…".into();
    }
    let done = progress.received.load(Relaxed);
    format!(
        "{:.1}% · {} / {} · {}/s",
        done as f64 * 100. / total.max(1) as f64,
        format_size(done),
        format_size(total),
        format_size((done as f64 / elapsed.max(0.1)) as u64)
    )
}

pub(crate) enum CheckAction {
    Verify,
    CancelQueued(usize),
    Cancel(Arc<weights::Progress>),
}
impl Job {
    fn checks(&self, check: &Arc<Check>) -> bool {
        matches!(&self.config,Transfer::File(FileTask::Verify(active)) if Arc::ptr_eq(check,active))
    }
}
impl Transfer {
    fn label(&self) -> String {
        match self {
            Self::Media(config) => {
                format!("{} · {}", config.mode.key(), config.identifiers.join(", "))
            }
            Self::File(FileTask::Download(job)) => job.source.name.clone(),
            Self::File(FileTask::Verify(job)) => format!("Verify · {}", job.name()),
            Self::File(FileTask::Archive(job)) => job.label(),
        }
    }
}
struct Job {
    id: usize,
    config: Transfer,
}
struct Finished {
    job: Job,
    state: Outcome,
    message: String,
}
pub struct Activity {
    open: bool,
    pub(crate) active_tab: ActivityTab,
    tasks_scroll: VirtualListScrollHandle,
    downloads_scroll: VirtualListScrollHandle,
    pub(crate) show_finished_tasks: bool,
    pub(crate) show_finished_downloads: bool,
    sequence: usize,
    queued: VecDeque<Job>,
    current: Option<(Job, Instant)>,
    history: VecDeque<Finished>,
    file_progress: Option<Arc<weights::Progress>>,
    ml_sequence: usize,
    pub(crate) ml_jobs: VecDeque<MlJob>,
    pub(crate) stages: StageRegistry,
    pub(crate) current_stage_run: Option<u64>,
}

impl Default for Activity {
    fn default() -> Self {
        Self {
            open: false,
            active_tab: ActivityTab::Tasks,
            tasks_scroll: VirtualListScrollHandle::new(),
            downloads_scroll: VirtualListScrollHandle::new(),
            show_finished_tasks: false,
            show_finished_downloads: false,
            sequence: 0,
            queued: VecDeque::new(),
            current: None,
            history: VecDeque::new(),
            file_progress: None,
            ml_sequence: 0,
            ml_jobs: VecDeque::new(),
            stages: StageRegistry::default(),
            current_stage_run: None,
        }
    }
}

impl Activity {
    // Check identity belongs to one opened record, not a reusable filename.
    pub(crate) fn check_state(&self, check: &Arc<Check>) -> (String, CheckAction) {
        if let Some((job, start)) = &self.current
            && job.checks(check)
            && let Some(p) = &self.file_progress
        {
            return (
                file_progress(check.bytes(), p, start.elapsed().as_secs_f64()),
                CheckAction::Cancel(p.clone()),
            );
        }
        if let Some(job) = self.queued.iter().find(|job| job.checks(check)) {
            return (
                "Queued for verification".into(),
                CheckAction::CancelQueued(job.id),
            );
        }
        let status = self
            .history
            .iter()
            .find(|f| f.job.checks(check))
            .map(|f| format!("{:?} · {}", f.state, f.message))
            .unwrap_or_else(|| "Present · hash not verified".into());
        (status, CheckAction::Verify)
    }
    fn enqueue(&mut self, config: Transfer) {
        self.sequence += 1;
        self.queued.push_back(Job {
            id: self.sequence,
            config,
        });
        self.open = true;
    }
    fn start_next(&mut self) -> Option<Transfer> {
        if self.current.is_some() {
            return None;
        }
        let job = self.queued.pop_front()?;
        let config = job.config.clone();
        self.current = Some((job, Instant::now()));
        Some(config)
    }
    pub(crate) fn begin_transfer_stage(
        &mut self,
        stage: TaskStage,
        total: Option<u64>,
        unit: StageUnit,
    ) -> u64 {
        let id = self.stages.begin(stage, total, unit);
        self.stages.start(id, total.unwrap_or(1));
        self.current_stage_run = Some(id);
        id
    }

    pub(crate) fn update_transfer_progress(&mut self, processed: u64, failed: u64, skipped: u64) {
        if let Some(run) = self.current_stage_run {
            self.stages.set_processed(run, processed);
            self.stages.set_failed(run, failed, None);
            self.stages.set_skipped(run, skipped);
        }
    }

    pub(crate) fn finish_transfer_stage(&mut self, outcome: Outcome) {
        if let Some(run) = self.current_stage_run.take() {
            match outcome {
                Outcome::Completed => self.stages.finish_current(run),
                Outcome::Failed => self.stages.finish(run, StageOutcome::Failed),
                Outcome::Cancelled => self.stages.cancel(run),
            }
        }
    }

    fn record(&mut self, job: Job, state: Outcome, message: String) {
        self.history.push_front(Finished {
            job,
            state,
            message,
        });
        self.history.truncate(30);
    }
    fn remove(&mut self, id: usize) {
        if let Some(i) = self.queued.iter().position(|job| job.id == id)
            && let Some(job) = self.queued.remove(i)
        {
            self.record(job, Outcome::Cancelled, "Removed from queue".into());
        }
    }

    /// Active and queued work across local tasks and downloads.
    pub(crate) fn pending_count(&self) -> usize {
        self.queued.len()
            + usize::from(self.current.is_some())
            + self.stages.active_run_count_except(self.current_stage_run)
    }

    pub(crate) fn list_scroll(&self) -> &VirtualListScrollHandle {
        match self.active_tab {
            ActivityTab::Tasks => &self.tasks_scroll,
            ActivityTab::Downloads => &self.downloads_scroll,
        }
    }

    pub(crate) fn show_finished(&self) -> bool {
        match self.active_tab {
            ActivityTab::Tasks => self.show_finished_tasks,
            ActivityTab::Downloads => self.show_finished_downloads,
        }
    }

    pub(crate) fn toggle_finished(&mut self) {
        match self.active_tab {
            ActivityTab::Tasks => self.show_finished_tasks = !self.show_finished_tasks,
            ActivityTab::Downloads => self.show_finished_downloads = !self.show_finished_downloads,
        }
    }

    pub(crate) fn clear_finished(&mut self) {
        match self.active_tab {
            ActivityTab::Tasks => self.clear_finished_ml(),
            ActivityTab::Downloads => {
                self.history.clear();
                self.stages.clear_finished_for_tab(ActivityTab::Downloads);
            }
        }
    }

    pub(crate) fn ml_start(
        &mut self,
        kind: MlKind,
        label: impl Into<String>,
        detail: impl Into<String>,
        total: Option<u64>,
        unit: StageUnit,
    ) -> usize {
        self.ml_sequence += 1;
        let id = self.ml_sequence;
        let stage = kind.stage();
        let stage_run = self.stages.begin(stage, total, unit);
        self.ml_jobs.push_front(MlJob {
            id,
            kind,
            stage,
            stage_run: Some(stage_run),
            cancel: None,
            label: label.into(),
            state: MlState::Running,
            detail: detail.into(),
        });
        self.trim_local_jobs();
        id
    }

    pub(crate) fn ml_work_start(&mut self, id: usize, amount: u64) {
        if let Some(run) = self
            .ml_jobs
            .iter()
            .find(|job| job.id == id)
            .and_then(|job| job.stage_run)
        {
            self.stages.start(run, amount);
        }
    }

    pub(crate) fn ml_progress(
        &mut self,
        id: usize,
        total: Option<u64>,
        processed: u64,
        failed: u64,
        skipped: u64,
    ) {
        if let Some(run) = self
            .ml_jobs
            .iter()
            .find(|job| job.id == id)
            .and_then(|job| job.stage_run)
        {
            if let Some(total) = total {
                self.stages.set_total(run, total);
            }
            self.stages.set_processed(run, processed);
            self.stages.set_failed(run, failed, None);
            self.stages.set_skipped(run, skipped);
        }
    }

    fn trim_local_jobs(&mut self) {
        let mut finished = 0;
        self.ml_jobs.retain(|job| {
            if job.state == MlState::Running {
                return true;
            }
            finished += 1;
            finished <= 30
        });
    }

    pub(crate) fn start_import(
        &mut self,
        total: usize,
        cancel: Arc<std::sync::atomic::AtomicBool>,
    ) -> usize {
        let id = self.ml_start(
            MlKind::Import,
            "Vault import",
            format!("0/{total}"),
            Some(total as u64),
            StageUnit::Files,
        );
        self.ml_jobs[0].cancel = Some(cancel);
        self.ml_work_start(id, 1);
        self.open = true;
        id
    }

    pub(crate) fn ml_update(&mut self, id: usize, detail: impl Into<String>) {
        if let Some(job) = self.ml_jobs.iter_mut().find(|job| job.id == id)
            && job.state == MlState::Running
        {
            job.detail = detail.into();
        }
    }

    pub(crate) fn ml_finish(&mut self, id: usize, state: MlState, detail: impl Into<String>) {
        let mut stage_run = None;
        if let Some(job) = self.ml_jobs.iter_mut().find(|job| job.id == id)
            && job.state == MlState::Running
        {
            job.state = state;
            job.cancel = None;
            job.detail = detail.into();
            stage_run = job.stage_run;
        }
        if let Some(run) = stage_run {
            match state {
                MlState::Running => {}
                MlState::Completed => self.stages.finish_current(run),
                MlState::Partial => self.stages.finish(run, StageOutcome::Partial),
                MlState::Failed => self.stages.finish(run, StageOutcome::Failed),
                MlState::Cancelled => self.stages.cancel(run),
            }
        }
        self.trim_local_jobs();
    }

    pub(crate) fn ml_running_count(&self) -> usize {
        self.ml_jobs
            .iter()
            .filter(|job| job.state == MlState::Running)
            .count()
    }

    pub(crate) fn clear_finished_ml(&mut self) {
        self.ml_jobs.retain(|job| job.state == MlState::Running);
        self.stages.clear_finished_for_tab(ActivityTab::Tasks);
    }
}
impl PhotosApp {
    pub(crate) fn sync_dock_badge(&self) {
        crate::dock::set_activity_count(self.activity.pending_count());
    }

    pub(crate) fn ml_start(
        &mut self,
        kind: MlKind,
        label: impl Into<String>,
        detail: impl Into<String>,
        total: Option<u64>,
        unit: StageUnit,
    ) -> usize {
        let id = self.activity.ml_start(kind, label, detail, total, unit);
        self.sync_dock_badge();
        id
    }

    pub(crate) fn ml_work_start(&mut self, id: usize, amount: u64) {
        self.activity.ml_work_start(id, amount);
    }

    pub(crate) fn ml_progress(
        &mut self,
        id: usize,
        total: Option<u64>,
        processed: u64,
        failed: u64,
        skipped: u64,
    ) {
        self.activity
            .ml_progress(id, total, processed, failed, skipped);
    }

    pub(crate) fn ml_update(&mut self, id: usize, detail: impl Into<String>) {
        self.activity.ml_update(id, detail);
    }

    pub(crate) fn ml_finish(&mut self, id: usize, state: MlState, detail: impl Into<String>) {
        self.activity.ml_finish(id, state, detail);
        self.sync_dock_badge();
    }

    pub(crate) fn check_action(
        &mut self,
        check: Arc<Check>,
        action: &CheckAction,
        cx: &mut Context<Self>,
    ) {
        match action {
            CheckAction::Verify => {
                if matches!(self.activity.check_state(&check).1, CheckAction::Verify) {
                    self.activity
                        .enqueue(Transfer::File(FileTask::Verify(check)));
                    self.start_next_download(cx);
                }
            }
            CheckAction::CancelQueued(id) => self.activity.remove(*id),
            CheckAction::Cancel(flag) => flag.cancel.store(true, Relaxed),
        }
        self.sync_dock_badge();
        cx.notify();
    }
    pub(crate) fn enqueue_archive(&mut self, job: Archive, cx: &mut Context<Self>) {
        self.activity
            .enqueue(Transfer::File(FileTask::Archive(Arc::new(job))));
        self.start_next_download(cx);
    }
    pub(crate) fn enqueue_download(&mut self, config: Config, cx: &mut Context<Self>) {
        self.activity.enqueue(Transfer::Media(config));
        self.start_next_download(cx);
    }
    pub(crate) fn choose_weight_folder(&mut self, source: weights::Source, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(format!("Download {}", format_size(source.bytes)).into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(folder) = paths.into_iter().next()
            {
                this.update(cx, |app, cx| {
                    app.activity
                        .enqueue(Transfer::File(FileTask::Download(weights::Download {
                            source,
                            folder,
                        })));
                    if app.ai_browser.detail.open {
                        app.model_back(cx);
                    }
                    app.start_next_download(cx);
                })
                .ok();
            }
        })
        .detach();
    }
    fn start_next_download(&mut self, cx: &mut Context<Self>) {
        match self.activity.start_next() {
            Some(Transfer::Media(config)) => self.run_download(config, cx),
            Some(Transfer::File(job)) => self.run_file_task(job, cx),
            None => {}
        }
        self.sync_dock_badge();
        cx.notify();
    }
    fn run_file_task(&mut self, job: FileTask, cx: &mut Context<Self>) {
        let verifying = matches!(job, FileTask::Verify(_));
        let archive = match &job {
            FileTask::Archive(a) => Some(a.clone()),
            _ => None,
        };
        let (stage, total) = match &job {
            FileTask::Download(download) => (TaskStage::Downloads, Some(download.source.bytes)),
            FileTask::Verify(_) | FileTask::Archive(_) => (TaskStage::Hashing, Some(job.bytes())),
        };
        self.activity
            .begin_transfer_stage(stage, total, StageUnit::Bytes);
        let progress = Arc::new(weights::Progress::default());
        self.activity.file_progress = Some(progress.clone());
        let shared = progress.clone();
        let worker = std::thread::spawn(move || job.run(&shared));
        cx.spawn(async move |this, cx| {
            while !worker.is_finished() {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                if this
                    .update(cx, |app, cx| {
                        if let Some(progress) = &app.activity.file_progress {
                            let received = progress.received.load(Relaxed);
                            app.activity.update_transfer_progress(received, 0, 0);
                        }
                        if app.activity.open || (verifying && app.model_record.is_some()) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let (outcome, message) = match worker.join() {
                Ok(Ok(())) if verifying => (Outcome::Completed, "SHA-256 matches record".into()),
                Ok(Ok(())) => (
                    Outcome::Completed,
                    archive
                        .as_ref()
                        .map(|a| a.summary(&progress))
                        .unwrap_or_else(|| "SHA-256 verified".into()),
                ),
                Ok(Err(weights::Failure::Cancelled)) if archive.is_some() => {
                    (Outcome::Cancelled, "Archive not published".into())
                }
                Ok(Err(weights::Failure::Cancelled)) if verifying => {
                    (Outcome::Cancelled, "Verification stopped".into())
                }
                Ok(Err(weights::Failure::Cancelled)) => {
                    (Outcome::Cancelled, "Partial file discarded".into())
                }
                Ok(Err(weights::Failure::Error(reason))) => (Outcome::Failed, reason),
                Err(_) => (Outcome::Failed, "File worker stopped".into()),
            };
            this.update(cx, |app, cx| {
                app.activity.finish_transfer_stage(outcome);
                app.activity.file_progress = None;
                if outcome == Outcome::Completed
                    && let Some(archive) = &archive
                {
                    app.refresh_archive_library(&archive.root, cx);
                }
                if let Some((job, _)) = app.activity.current.take() {
                    app.activity.record(job, outcome, message);
                }
                app.start_next_download(cx);
            })
            .ok();
        })
        .detach();
    }
    pub(crate) fn finish_download(
        &mut self,
        state: Outcome,
        warning: &str,
        cx: &mut Context<Self>,
    ) {
        self.activity.finish_transfer_stage(state);
        if let Some((job, _)) = self.activity.current.take() {
            self.activity.record(
                job,
                state,
                format!(
                    "{} downloaded · {} skipped{warning}",
                    self.ai_browser.downloaded, self.ai_browser.skipped
                ),
            );
        }
        self.start_next_download(cx);
    }
    pub(crate) fn activity_button(&self, cx: &Context<Self>) -> Button {
        let a = &self.activity;
        let pending = a.pending_count();
        let label = if pending > 0 {
            format!("Activity · {pending}")
        } else {
            "Activity".into()
        };
        Button::new("toggle-activity-panel")
            .xsmall()
            .ghost()
            .label(label)
            .tooltip("Show or hide background transfers")
            .on_click(cx.listener(|app, _, _, cx| {
                app.activity.open = !app.activity.open;
                cx.notify();
            }))
    }
    pub(crate) fn activity_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let a = &self.activity;
        #[cfg(target_os = "macos")]
        let glass_active = self.navigation_glass_is_active();
        #[cfg(not(target_os = "macos"))]
        let glass_active = false;
        let target_h = height(
            self.display.activity_height,
            window.viewport_size().height.as_f32(),
        );
        let progress = gpui_kit::base::transition(
            "activity-panel-progress",
            if a.open { 1_f32 } else { 0_f32 },
            gpui_kit::base::Transition::new(Duration::from_millis(180)).ease(ease_in_out_cubic),
            window,
            cx,
        );
        if !a.open && progress <= 0.001 {
            return None;
        }
        let anim_h = target_h * progress;
        let snapshot = a.stages.snapshot();
        let tab = a.active_tab;
        let compact = window.viewport_size().width.as_f32() < 700.;
        let current_count = panel::current_count(a);
        let show_current_section = match tab {
            ActivityTab::Tasks => a.ml_running_count() > 0,
            ActivityTab::Downloads => a.current.is_some() || !a.queued.is_empty(),
        };
        let finished_count = panel::finished_job_count(a);
        let finished_work_count = a.stages.finished_run_count_for_tab(tab);
        let has_finished = panel::has_finished(a, &snapshot);
        let has_summary = snapshot.rows.iter().any(|row| row.stage.tab() == tab);
        let ai = &self.ai_browser;
        let header = h_flex()
            .w_full()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_3()
            .py_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("Activity"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child({ format!("{current_count} active · {finished_work_count} finished") }),
            )
            .child(div().flex_1())
            .children(has_finished.then(|| {
                Button::new("clear-activity")
                    .xsmall()
                    .ghost()
                    .label("Clear history")
                    .tooltip("Clear finished work in this tab")
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.activity.clear_finished();
                        cx.notify();
                    }))
            }))
            .child(
                Button::new("hide-activity")
                    .xsmall()
                    .ghost()
                    .icon(Icon::new(IconName::Close))
                    .tooltip("Hide Activity")
                    .accessibility_label("Hide Activity")
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.activity.open = false;
                        cx.notify();
                    })),
            );
        let row = |job: &Job, state: String, action: Option<Button>| {
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .py_1()
                .border_t_1()
                .border_color(cx.theme().border)
                .text_xs()
                .child(div().w(px(170.)).truncate().child(format!(
                    "#{} · {}",
                    job.id,
                    job.config.label()
                )))
                .child(div().flex_1().min_w_0().truncate().child(state))
                .children(action)
        };
        let mut rows = v_flex().w_full();
        rows = rows.child(panel::tabs_and_summary(a, &snapshot, compact, cx));
        if show_current_section {
            rows = rows.child(panel::section_header(
                if tab == ActivityTab::Tasks {
                    "Local tasks"
                } else {
                    "Current downloads"
                },
                current_count,
                cx,
            ));
        }
        if current_count == 0 && !has_summary && finished_count == 0 {
            rows = rows.child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(panel::empty_message(tab)),
            );
        }
        if tab == ActivityTab::Downloads {
            if let Some((job, started)) = &a.current {
                let elapsed = started.elapsed().as_secs_f64();
                if let (Transfer::File(task), Some(progress)) = (&job.config, &a.file_progress) {
                    let stopping = progress.cancel.load(Relaxed);
                    let saved = progress.previews_done.load(Relaxed);
                    let status = match task {
                        FileTask::Archive(_)
                            if !stopping && progress.checking_existing.load(Relaxed) =>
                        {
                            format!(
                                "Checking existing files · {}",
                                file_progress(task.bytes(), progress, elapsed)
                            )
                        }
                        FileTask::Archive(archive) if !stopping && saved < archive.previews() => {
                            format!("Saving preview {} of {}", saved + 1, archive.previews())
                        }
                        FileTask::Archive(_) if !stopping && task.bytes() == 0 => {
                            "Saving record…".into()
                        }
                        _ => file_progress(task.bytes(), progress, elapsed),
                    };
                    let progress = progress.clone();
                    rows = rows.child(row(
                        job,
                        status,
                        Some(
                            Button::new(("stop-weights", job.id))
                                .small()
                                .outline()
                                .label("Cancel")
                                .disabled(stopping)
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    progress.cancel.store(true, Relaxed);
                                    cx.notify();
                                })),
                        ),
                    ));
                } else {
                    let rate = if elapsed >= 1. && ai.downloaded > 0 {
                        format!(" · {:.1} files/s", ai.downloaded as f64 / elapsed)
                    } else {
                        String::new()
                    };
                    let cancelling = ai
                        .cancel
                        .as_ref()
                        .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed));
                    let status = if cancelling {
                        "Cancelling…"
                    } else {
                        "Running"
                    };
                    rows = rows.child(row(
                        job,
                        format!(
                            "{status} · {} downloaded · {} skipped{rate} · {}",
                            ai.downloaded, ai.skipped, ai.current_status
                        ),
                        Some(
                            Button::new(("stop-transfer", job.id))
                                .small()
                                .outline()
                                .label("Cancel")
                                .disabled(cancelling)
                                .on_click(cx.listener(|app, _, _, cx| app.cancel_ai_download(cx))),
                        ),
                    ));
                }
            }
            for job in &a.queued {
                let id = job.id;
                rows = rows.child(row(
                    job,
                    "Queued".into(),
                    Some(
                        Button::new(("remove-transfer", id))
                            .small()
                            .outline()
                            .label("Cancel")
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.activity.remove(id);
                                app.sync_dock_badge();
                                cx.notify();
                            })),
                    ),
                ));
            }
            if !a.history.is_empty() {
                rows = rows.child(panel::finished_toggle(a, a.history.len(), cx));
                if a.show_finished() {
                    for item in &a.history {
                        let id = item.job.id;
                        let action = (item.state != Outcome::Completed).then(|| {
                            Button::new(("retry-transfer", id))
                                .small()
                                .outline()
                                .label("Retry")
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if let Some(i) = app
                                        .activity
                                        .history
                                        .iter()
                                        .position(|entry| entry.job.id == id)
                                        && let Some(entry) = app.activity.history.remove(i)
                                    {
                                        app.activity.enqueue(entry.job.config);
                                        app.start_next_download(cx);
                                    }
                                }))
                        });
                        rows = rows.child(row(
                            &item.job,
                            format!("{:?} · {}", item.state, item.message),
                            action,
                        ));
                    }
                }
            }
        }
        if tab == ActivityTab::Tasks {
            let ml_row = |job: &MlJob| {
                h_flex()
                    .w_full()
                    .gap_3()
                    .items_center()
                    .py_1()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_xs()
                    .child(div().w(px(170.)).truncate().child(format!(
                        "{} · {}",
                        job.stage.label(),
                        job.label
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(match job.state {
                                MlState::Failed => cx.theme().danger,
                                _ => cx.theme().foreground,
                            })
                            .child(format!("{} · {}", job.state.label(), job.detail)),
                    )
                    .children(job.cancel.clone().map(|flag| {
                        let stopping = flag.load(Relaxed);
                        Button::new(("cancel-import", job.id))
                            .xsmall()
                            .outline()
                            .label(if stopping { "Stopping…" } else { "Cancel" })
                            .disabled(stopping)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                flag.store(true, Relaxed);
                                cx.notify();
                            }))
                    }))
            };
            for job in a.ml_jobs.iter().filter(|job| job.state == MlState::Running) {
                rows = rows.child(ml_row(job));
            }
            let finished = a
                .ml_jobs
                .iter()
                .filter(|job| job.state != MlState::Running)
                .count();
            if finished > 0 {
                rows = rows.child(panel::finished_toggle(a, finished, cx));
                if a.show_finished() {
                    for job in a.ml_jobs.iter().filter(|job| job.state != MlState::Running) {
                        rows = rows.child(ml_row(job));
                    }
                }
            }
        }
        Some(
            div()
                .relative()
                .w_full()
                .flex_shrink_0()
                .overflow_hidden()
                .h(px(anim_h))
                .child(
                    v_flex()
                        .relative()
                        .w_full()
                        .flex_shrink_0()
                        .h(px(target_h))
                        .overflow_hidden()
                        .bg(if glass_active {
                            cx.theme().transparent
                        } else {
                            cx.theme().background
                        })
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(header)
                        .child(
                            div()
                                .id("transfer-list")
                                .flex_1()
                                .min_h_0()
                                .px_3()
                                .overflow_y_scroll()
                                .track_scroll(a.list_scroll())
                                .scrollbar(a.list_scroll(), ScrollbarAxis::Vertical)
                                .child(rows),
                        )
                        .children(
                            a.open
                                .then(|| self.resize_handle(panels::Panel::Activity, cx)),
                        ),
                )
                .into_any_element(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_is_serial_and_cancels_by_id() {
        let mut a = Activity::default();
        for id in 1..=3 {
            a.enqueue(Transfer::Media(Config::new(
                crate::civitai_download::Mode::ModelVersion,
                vec![id.to_string()],
            )));
        }
        assert!(a.start_next().unwrap().label().ends_with(" · 1"));
        assert_eq!(a.pending_count(), 3);
        assert!(a.start_next().is_none());
        a.remove(2);
        assert_eq!(a.pending_count(), 2);
        assert_eq!(a.history[0].state, Outcome::Cancelled);
        assert!(a.history[0].job.config.label().ends_with(" · 2"));
        a.current.take();
        assert!(a.start_next().unwrap().label().ends_with(" · 3"));
    }
    #[test]
    fn import_cancellation_survives_history_pressure() {
        let mut a = Activity::default();
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let id = a.start_import(10, flag.clone());
        for _ in 0..40 {
            let tag = a.ml_start(MlKind::Tags, "Tags", "", Some(1), StageUnit::Operations);
            a.ml_finish(tag, MlState::Completed, "Done");
        }
        a.clear_finished_ml();
        assert_eq!(a.ml_jobs.len(), 1);
        a.ml_jobs[0].cancel.as_ref().unwrap().store(true, Relaxed);
        assert!(flag.load(Relaxed));
        a.ml_finish(id, MlState::Cancelled, "Cancelled");
        assert!(a.ml_jobs[0].cancel.is_none());
    }

    #[test]
    fn ml_jobs_start_update_finish_and_clear() {
        let mut a = Activity::default();
        let id = a.ml_start(
            MlKind::Faces,
            "Faces · Pictures",
            "0/2 photos",
            Some(2),
            StageUnit::Files,
        );
        assert_eq!(a.ml_running_count(), 1);
        a.ml_update(id, "1/2 photos · 1 face(s)");
        assert_eq!(a.ml_jobs[0].detail, "1/2 photos · 1 face(s)");
        a.ml_finish(id, MlState::Completed, "2 photos · 3 face(s)");
        assert_eq!(a.ml_running_count(), 0);
        // A late completion must not overwrite a finished state.
        a.ml_finish(id, MlState::Failed, "late failure");
        assert_eq!(a.ml_jobs[0].state, MlState::Completed);
        let running = a.ml_start(
            MlKind::Tags,
            "Tags · a.jpg",
            "Computing…",
            Some(1),
            StageUnit::Operations,
        );
        a.ml_finish(running, MlState::Cancelled, "Cancelled");
        a.clear_finished_ml();
        assert!(a.ml_jobs.is_empty());
    }

    #[test]
    fn transfer_stages_track_bytes_and_outcomes() {
        let mut activity = Activity::default();
        let download =
            activity.begin_transfer_stage(TaskStage::Downloads, Some(100), StageUnit::Bytes);
        assert_eq!(activity.current_stage_run, Some(download));
        activity.update_transfer_progress(40, 0, 5);
        let snapshot = activity.stages.snapshot();
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.stage == TaskStage::Downloads)
            .unwrap();
        assert_eq!(row.pending, Some(55));
        assert_eq!(row.queued, Some(0));
        assert_eq!(row.active, 55);
        assert_eq!(row.processed, 40);
        assert_eq!(row.skipped, 5);
        assert!((row.fraction.unwrap() - 0.4).abs() < 0.0001);
        assert_eq!(row.stage.tab(), ActivityTab::Downloads);
        activity.finish_transfer_stage(Outcome::Completed);
        assert_eq!(activity.current_stage_run, None);
        assert_eq!(
            activity.stages.snapshot().rows[0].state,
            StageState::Completed
        );

        activity.begin_transfer_stage(TaskStage::Hashing, Some(80), StageUnit::Bytes);
        activity.update_transfer_progress(20, 2, 0);
        let snapshot = activity.stages.snapshot();
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.stage == TaskStage::Hashing)
            .unwrap();
        assert_eq!(row.pending, Some(58));
        activity.finish_transfer_stage(Outcome::Failed);
        let snapshot = activity.stages.snapshot();
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.stage == TaskStage::Hashing)
            .unwrap();
        assert_eq!(row.failed, 2);
        assert_eq!(row.pending, Some(0));
        assert_eq!(row.state, StageState::Failed);
    }

    #[test]
    fn clear_history_is_scoped_to_the_active_tab() {
        let mut activity = Activity::default();
        let local_done = activity.ml_start(
            MlKind::Tags,
            "Tags · local",
            "Computing",
            Some(1),
            StageUnit::Operations,
        );
        activity.ml_finish(local_done, MlState::Completed, "Done");
        activity.begin_transfer_stage(TaskStage::Downloads, Some(1), StageUnit::Files);
        activity.finish_transfer_stage(Outcome::Completed);
        activity.ml_start(
            MlKind::Faces,
            "Faces · active",
            "Scanning",
            Some(2),
            StageUnit::Files,
        );

        activity.active_tab = ActivityTab::Downloads;
        activity.clear_finished();
        let snapshot = activity.stages.snapshot();
        assert!(
            !snapshot
                .rows
                .iter()
                .any(|row| row.stage == TaskStage::Downloads)
        );
        assert_eq!(snapshot.rows.len(), 1);
        assert_eq!(snapshot.rows[0].total, Some(3));

        activity.active_tab = ActivityTab::Tasks;
        activity.clear_finished();
        let snapshot = activity.stages.snapshot();
        assert_eq!(snapshot.rows.len(), 1);
        assert_eq!(snapshot.rows[0].state, StageState::Active);
        assert_eq!(snapshot.rows[0].total, Some(2));
    }

    #[test]
    fn panel_fits_short_windows() {
        assert_eq!(height(420., 500.), 260.);
        assert_eq!(height(420., 900.), 420.);
        assert_eq!(height(10., 900.), 96.);
    }
}
