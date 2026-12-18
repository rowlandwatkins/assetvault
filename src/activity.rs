//! Session-only activity. The downloader has a shared observer and database,
//! so run one immutable transfer at a time, even across workspaces.
use super::*;
use crate::civitai_download::Config;
use std::collections::VecDeque;
use std::time::Instant;

pub const DEFAULT_HEIGHT: f32 = 176.;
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
#[derive(Clone)]
enum Transfer {
    Media(Config),
    Weights(weights::Download),
}
impl Transfer {
    fn label(&self) -> String {
        match self {
            Self::Media(config) => {
                format!("{} · {}", config.mode.key(), config.identifiers.join(", "))
            }
            Self::Weights(job) => job.source.name.clone(),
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
#[derive(Default)]
pub struct Activity {
    open: bool,
    sequence: usize,
    queued: VecDeque<Job>,
    current: Option<(Job, Instant)>,
    history: VecDeque<Finished>,
    weights: Option<Arc<weights::Progress>>,
}
impl Activity {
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
}
impl PhotosApp {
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
                        .enqueue(Transfer::Weights(weights::Download { source, folder }));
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
            Some(Transfer::Weights(job)) => self.run_weights(job, cx),
            None => {}
        }
        cx.notify();
    }
    fn run_weights(&mut self, job: weights::Download, cx: &mut Context<Self>) {
        let progress = Arc::new(weights::Progress::default());
        self.activity.weights = Some(progress.clone());
        let worker = std::thread::spawn(move || job.run(&progress));
        cx.spawn(async move |this, cx| {
            while !worker.is_finished() {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                if this
                    .update(cx, |app, cx| {
                        if app.activity.open {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let (outcome, message) = match worker.join() {
                Ok(Ok(())) => (Outcome::Completed, "SHA-256 verified".into()),
                Ok(Err(weights::Failure::Cancelled)) => {
                    (Outcome::Cancelled, "Partial file discarded".into())
                }
                Ok(Err(weights::Failure::Error(reason))) => (Outcome::Failed, reason),
                Err(_) => (Outcome::Failed, "Download worker stopped".into()),
            };
            this.update(cx, |app, cx| {
                app.activity.weights = None;
                if let Some((job, _)) = app.activity.current.take() {
                    app.activity.record(job, outcome, message);
                }
                app.start_next_download(cx);
            })
            .ok();
        })
        .detach();
    }
    pub(crate) fn finish_download(&mut self, state: Outcome, cx: &mut Context<Self>) {
        if let Some((job, _)) = self.activity.current.take() {
            self.activity.record(
                job,
                state,
                format!(
                    "{} downloaded · {} skipped",
                    self.ai_browser.downloaded, self.ai_browser.skipped
                ),
            );
        }
        self.start_next_download(cx);
    }
    pub(crate) fn activity_button(&self, cx: &Context<Self>) -> Button {
        let a = &self.activity;
        let label = if a.current.is_some() {
            format!("Activity · {}", 1 + a.queued.len())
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
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let a = &self.activity;
        if !a.open {
            return None;
        }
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
                    .child(format!(
                        "{} running · {} queued",
                        usize::from(a.current.is_some()),
                        a.queued.len()
                    )),
            )
            .child(div().flex_1())
            .children((!a.history.is_empty()).then(|| {
                Button::new("clear-activity")
                    .xsmall()
                    .ghost()
                    .label("Clear history")
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.activity.history.clear();
                        cx.notify();
                    }))
            }))
            .child(
                Button::new("hide-activity")
                    .xsmall()
                    .ghost()
                    .label("Hide")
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
        if let Some((job, started)) = &a.current {
            let elapsed = started.elapsed().as_secs_f64();
            if let (Transfer::Weights(download), Some(progress)) = (&job.config, &a.weights) {
                use std::sync::atomic::Ordering::Relaxed;
                let done = progress.received.load(Relaxed);
                let total = download.source.bytes;
                let stopping = progress.cancel.load(Relaxed);
                let status = if stopping {
                    "Cancelling…".into()
                } else {
                    format!(
                        "{:.1}% · {} / {} · {}/s",
                        done as f64 * 100. / total as f64,
                        format_size(done),
                        format_size(total),
                        format_size((done as f64 / elapsed.max(0.1)) as u64)
                    )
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
                            cx.notify();
                        })),
                ),
            ));
        }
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
        if a.current.is_none() && a.history.is_empty() {
            rows = rows.child(
                div()
                    .py_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No transfers. Start a download in AI Browser to see it here."),
            );
        }
        Some(
            v_flex()
                .relative()
                .w_full()
                .flex_shrink_0()
                .h(px(height(
                    self.display.activity_height,
                    window.viewport_size().height.as_f32(),
                )))
                .overflow_hidden()
                .bg(cx.theme().background)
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
                        .child(rows),
                )
                .child(self.resize_handle(panels::Panel::Activity, cx))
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
        assert!(a.start_next().is_none());
        a.remove(2);
        assert_eq!(a.history[0].state, Outcome::Cancelled);
        assert!(a.history[0].job.config.label().ends_with(" · 2"));
        a.current.take();
        assert!(a.start_next().unwrap().label().ends_with(" · 3"));
    }
    #[test]
    fn panel_fits_short_windows() {
        assert_eq!(height(420., 500.), 260.);
        assert_eq!(height(420., 900.), 420.);
        assert_eq!(height(10., 900.), 96.);
    }
}
