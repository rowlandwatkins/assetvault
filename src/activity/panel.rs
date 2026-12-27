//! Tabbed Activity summary and stage-progress presentation.

use super::*;
use gpui_kit::StatefulInteractiveElement as _;

pub(super) fn current_count(activity: &Activity) -> usize {
    match activity.active_tab {
        ActivityTab::Tasks => activity
            .stages
            .active_run_count_for_tab(ActivityTab::Tasks, None),
        ActivityTab::Downloads => {
            activity.queued.len()
                + usize::from(activity.current.is_some())
                + activity
                    .stages
                    .active_run_count_for_tab(ActivityTab::Downloads, activity.current_stage_run)
        }
    }
}

pub(super) fn finished_job_count(activity: &Activity) -> usize {
    match activity.active_tab {
        ActivityTab::Tasks => activity.ml_jobs.len() - activity.ml_running_count(),
        ActivityTab::Downloads => activity.history.len(),
    }
}

pub(super) fn has_finished(activity: &Activity, snapshot: &StageSnapshot) -> bool {
    let stage_finished = snapshot.rows.iter().any(|row| {
        row.stage.tab() == activity.active_tab
            && row.state != StageState::Active
            && (row.total.is_some()
                || row.processed > 0
                || row.failed > 0
                || row.skipped > 0
                || row.cancelled > 0)
    });
    stage_finished
        || match activity.active_tab {
            ActivityTab::Tasks => activity
                .ml_jobs
                .iter()
                .any(|job| job.state != MlState::Running),
            ActivityTab::Downloads => !activity.history.is_empty(),
        }
}

pub(super) fn empty_message(tab: ActivityTab) -> &'static str {
    match tab {
        ActivityTab::Tasks => {
            "No local tasks yet. Process photos, scan faces, compute tags, or import into a vault. History lasts for this session only."
        }
        ActivityTab::Downloads if crate::edition::is_store() => {
            "No file checks yet. Verify a file from a saved model record. History lasts for this session only."
        }
        ActivityTab::Downloads => {
            "No downloads yet. Start a download, verify a file, or archive a model. History lasts for this session only."
        }
    }
}

pub(super) fn section_header(
    title: &str,
    count: usize,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .pt_2()
        .pb_1()
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(cx.theme().secondary_foreground)
                .child(format!("{title} · {count}")),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("this session"),
        )
        .into_any_element()
}

pub(super) fn finished_toggle(
    activity: &Activity,
    count: usize,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let expanded = activity.show_finished();
    Button::new("toggle-finished-activity")
        .xsmall()
        .ghost()
        .label(if expanded {
            format!("Hide finished jobs ({count})")
        } else {
            format!("Show finished jobs ({count})")
        })
        .on_click(cx.listener(|app, _, _, cx| {
            app.activity.toggle_finished();
            cx.notify();
        }))
        .into_any_element()
}

pub(super) fn tabs_and_summary(
    activity: &Activity,
    snapshot: &StageSnapshot,
    compact: bool,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let tab = activity.active_tab;
    let selected = match tab {
        ActivityTab::Tasks => 0,
        ActivityTab::Downloads => 1,
    };
    let eta = snapshot
        .rows
        .iter()
        .filter(|row| row.stage.tab() == tab)
        .filter_map(|row| row.eta)
        .max();
    let status_width = if compact { 64. } else { 80. };
    let value_width = if compact { 92. } else { 120. };
    let mut content = v_flex().w_full().child(
        TabBar::new("activity-workspace")
            .segmented()
            .selected_index(selected)
            .on_click(cx.listener(|app, index: &usize, _, cx| {
                app.activity.active_tab = ActivityTab::ALL[*index];
                cx.notify();
            }))
            .child(Tab::new().label("Tasks"))
            .child(Tab::new().label("Downloads")),
    );
    if let Some(summary) = eta_text(eta) {
        content = content.child(
            div()
                .px_3()
                .py_1()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(summary),
        );
    }
    let rows: Vec<StageProgress> = snapshot
        .rows
        .iter()
        .filter(|row| row.stage.tab() == tab)
        .cloned()
        .collect();
    if rows.is_empty() {
        return content.into_any_element();
    }
    content = content.child(
        h_flex()
            .w_full()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_xs()
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .child(div().flex_1().child("Task"))
            .child(div().w(px(status_width)).child("Status"))
            .child(div().w(px(value_width)).text_right().child("Pending"))
            .child(div().w(px(value_width)).text_right().child("Processed")),
    );
    for row in rows {
        content = content.child(stage_row(&row, status_width, value_width, cx));
    }
    content.into_any_element()
}

fn eta_text(eta: Option<std::time::Duration>) -> Option<String> {
    let minutes = (eta?.as_secs_f64() / 60.).ceil() as u64;
    Some(if minutes >= 60 {
        format!("About {}h {:02}m left", minutes / 60, minutes % 60)
    } else {
        format!("About {} min left", minutes.max(1))
    })
}

fn commas(value: u64) -> String {
    let digits = value.to_string();
    let mut output = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            output.push(',');
        }
        output.push(character);
    }
    output
}

fn stage_value(value: Option<u64>, unit: StageUnit, pending: bool) -> String {
    let Some(value) = value else {
        return "—".into();
    };
    if pending && value == 0 {
        return "—".into();
    }
    match unit {
        StageUnit::Files => format!("{} files", commas(value)),
        StageUnit::Bytes => format_size(value),
        StageUnit::Operations => format!("{} ops", commas(value)),
    }
}

fn stage_row(
    row: &StageProgress,
    status_width: f32,
    value_width: f32,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let color = match row.state {
        StageState::Active | StageState::Completed => cx.theme().green,
        StageState::Partial => gpui_kit::rgb(0xb45309).into(),
        StageState::Failed => cx.theme().danger,
        StageState::Idle | StageState::Cancelled => cx.theme().muted_foreground,
    };
    let mut detail = format!(
        "{} queued · {} active · {} failed · {} skipped · {} cancelled",
        row.queued.map_or_else(|| "—".into(), commas),
        commas(row.active),
        commas(row.failed),
        commas(row.skipped),
        commas(row.cancelled),
    );
    if let Some(error) = &row.last_error {
        detail.push_str(&format!(" · {error}"));
    }
    v_flex()
        .w_full()
        .gap_1()
        .px_3()
        .py_1()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .text_xs()
                .child(div().flex_1().min_w_0().truncate().child(row.stage.label()))
                .child(
                    div()
                        .w(px(status_width))
                        .text_color(color)
                        .child(row.state.label()),
                )
                .child(div().w(px(value_width)).text_right().child(stage_value(
                    row.pending,
                    row.unit,
                    true,
                )))
                .child(div().w(px(value_width)).text_right().child(stage_value(
                    Some(row.processed),
                    row.unit,
                    false,
                ))),
        )
        .child(progress_bar(row.fraction, row.state, cx))
        .children(row.last_error.clone().map(|error| {
            div()
                .text_xs()
                .text_color(cx.theme().danger)
                .child(error)
                .into_any_element()
        }))
        .id(("activity-stage-row", row.stage as u64))
        .aria_label(detail)
        .into_any_element()
}

fn progress_bar(
    fraction: Option<f32>,
    state: StageState,
    cx: &Context<PhotosApp>,
) -> gpui_kit::AnyElement {
    let color = match state {
        StageState::Failed => cx.theme().danger,
        StageState::Partial => gpui_kit::rgb(0xb45309).into(),
        StageState::Completed => cx.theme().green,
        StageState::Cancelled | StageState::Idle => cx.theme().muted_foreground,
        StageState::Active => cx.theme().blue,
    };
    let track = div()
        .w_full()
        .h(px(3.))
        .rounded_full()
        .overflow_hidden()
        .bg(cx.theme().secondary);
    match fraction {
        Some(fraction) => track
            .child(
                div()
                    .h_full()
                    .w(gpui_kit::relative(fraction.clamp(0., 1.)))
                    .rounded_full()
                    .bg(color),
            )
            .into_any_element(),
        None => track.into_any_element(),
    }
}

#[cfg(test)]
mod panel_tests {
    #[test]
    fn activity_summary_is_hidden_without_an_eta_and_omits_redundant_status() {
        assert_eq!(super::eta_text(None), None);
        assert_eq!(
            super::eta_text(Some(std::time::Duration::from_secs(30))).as_deref(),
            Some("About 1 min left")
        );
        assert_eq!(
            super::eta_text(Some(std::time::Duration::from_secs(7_200))).as_deref(),
            Some("About 2h 00m left")
        );
    }
}
