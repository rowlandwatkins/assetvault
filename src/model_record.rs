//! Portable plaintext snapshots. Never serialize a provider response, download URL,
//! local path, or vault entry. Opening checks metadata only; file reads require explicit verification.
use super::*;
pub(crate) mod archive;
pub(crate) mod library;
mod preview;
mod verify;
use preview::Preview;
pub(crate) use preview::SelectedStill;
pub(crate) use verify::Check;
#[cfg(test)]
mod tests;
use ai_search::{AiResult, Resource, Site};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

const METADATA_LIMIT: u64 = 2 * 1024 * 1024;
const LIMIT: u64 = 8 * 1024 * 1024;
const INVALID: &str =
    "Invalid or unsupported model record. Choose a version 1 or 2 .assetvault.json file.";
const LARGE: &str = "Model record exceeds the supported size or number of entries.";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Permissions {
    no_credit: Option<bool>,
    commercial_use: Option<Vec<String>>,
    derivatives: Option<bool>,
    different_license: Option<bool>,
}
impl Permissions {
    pub fn from_listing(item: &serde_json::Value) -> Self {
        let commercial_use = match &item["allowCommercialUse"] {
            serde_json::Value::String(s) => Some(
                s.trim_matches(['{', '}'])
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            ),
            serde_json::Value::Array(a) => {
                a.iter().map(|v| v.as_str().map(str::to_owned)).collect()
            }
            _ => None,
        };
        Self {
            no_credit: item["allowNoCredit"].as_bool(),
            commercial_use,
            derivatives: item["allowDerivatives"].as_bool(),
            different_license: item["allowDifferentLicense"].as_bool(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct ListedFile {
    name: String,
    format: Option<String>,
    bytes: Option<u64>,
    sha256: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Record {
    schema: u32,
    site: Site,
    model_id: u64,
    version_id: u64,
    title: String,
    creator: String,
    model_type: String,
    version: String,
    base_model: Option<String>,
    triggers: Vec<String>,
    tags: Vec<String>,
    description: Option<String>,
    permissions: Permissions,
    files: Vec<ListedFile>,
    saved_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preview: Option<Preview>,
}

pub(crate) fn is_record(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.ends_with(".assetvault.json"))
}
impl Record {
    fn capture(row: &AiResult, index: usize, site: Site) -> Option<Self> {
        let Resource::Model(model) = &row.resource else {
            return None;
        };
        let v = model.versions.get(index)?;
        Some(Self {
            schema: 1,
            preview: None,
            site,
            model_id: model.id,
            version_id: v.id,
            title: row.label.clone(),
            creator: row.username.clone(),
            model_type: model.kind.clone(),
            version: v.name.clone(),
            base_model: v.base.clone(),
            triggers: v.triggers.clone(),
            tags: row.tags.clone(),
            description: model.description.clone(),
            permissions: model.permissions.clone(),
            files: v
                .files
                .iter()
                .map(|f| ListedFile {
                    name: f.name.clone(),
                    format: f.format.clone(),
                    bytes: f.size_kb.map(|k| (k * 1024.).round() as u64),
                    sha256: f.sha256.clone(),
                })
                .collect(),
            saved_at: chrono::Utc::now().to_rfc3339(),
        })
    }
    fn attach(&mut self, still: SelectedStill) -> Result<()> {
        self.preview = Some(Preview::encode(still)?);
        self.schema = 2;
        Ok(())
    }
    fn size_limit(&self) -> u64 {
        if self.preview.is_some() {
            LIMIT
        } else {
            METADATA_LIMIT
        }
    }
    fn validate(&self) -> Result<()> {
        if !matches!((self.schema, &self.preview), (1, None) | (2, Some(_)))
            || self.model_id == 0
            || self.version_id == 0
        {
            return Err(INVALID);
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.number == 0 || p.image_id == Some(0) || p.generation.len() > 64)
        {
            return Err(INVALID);
        }
        if self.files.len() > 128 || self.tags.len() > 2048 || self.triggers.len() > 2048 {
            return Err(LARGE);
        }
        Ok(())
    }
    fn save(&self, folder: &Path) -> Result<PathBuf> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|_| INVALID)?;
        if bytes.len() as u64 > self.size_limit() {
            return Err(LARGE);
        }
        let suffix = self
            .preview
            .as_ref()
            .map(Preview::suffix)
            .unwrap_or_default();
        let path = folder.join(format!(
            "civitai-{}-{}{suffix}.assetvault.json",
            self.model_id, self.version_id
        ));
        let mut temp = tempfile::NamedTempFile::new_in(folder)
            .map_err(|_| "Cannot create a record in this folder.")?;
        temp.write_all(&bytes)
            .and_then(|_| temp.as_file().sync_all())
            .map_err(|_| "Could not write the model record.")?;
        temp.persist_noclobber(&path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "This version already has a record here. Choose another folder to keep both."
            } else {
                "Could not publish the model record."
            }
        })?;
        Ok(path)
    }
    fn load(path: &Path) -> Result<Self> {
        if !is_record(path) || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(INVALID);
        }
        // Library scans also open records automatically. Don't follow a symlink or
        // block on a FIFO if a directory entry changed since enumeration.
        use rustix::fs::{Mode, OFlags, open};
        let flags =
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
        let file = std::fs::File::from(
            open(path, flags, Mode::empty()).map_err(|_| "Cannot open the selected record.")?,
        );
        let meta = file.metadata().map_err(|_| INVALID)?;
        if !meta.is_file() {
            return Err(INVALID);
        }
        if meta.len() > LIMIT {
            return Err(LARGE);
        }
        let mut bytes = Vec::new();
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read the selected record.")?;
        if bytes.len() as u64 > LIMIT {
            return Err(LARGE);
        }
        let record: Self = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        record.validate()?;
        if bytes.len() as u64 > record.size_limit() {
            return Err(LARGE);
        }
        Ok(record)
    }
    fn rows(&self, folder: &Path, checks: &mut HashMap<usize, Arc<Check>>) -> Vec<MetaEntry> {
        use MetaEntry::{Heading, Row};
        let mut rows = vec![
            Heading(self.title.clone()),
            Row("Creator".into(), self.creator.clone()),
            Row("Type".into(), self.model_type.clone()),
            Row("Model ID".into(), self.model_id.to_string()),
            Row("Version".into(), self.version.clone()),
            Row("Version ID".into(), self.version_id.to_string()),
            Row(
                "Source".into(),
                format!(
                    "https://{}/models/{}?modelVersionId={}",
                    self.site.host(),
                    self.model_id,
                    self.version_id
                ),
            ),
            Row("Saved".into(), self.saved_at.clone()),
        ];
        if let Some(base) = &self.base_model {
            rows.push(Row("Base model".into(), base.clone()));
        }
        for (label, values) in [("Trigger words", &self.triggers), ("Tags", &self.tags)] {
            if !values.is_empty() {
                rows.push(Row(label.into(), values.join(", ")));
            }
        }
        if let Some(preview) = &self.preview {
            preview.add_rows(&mut rows);
        }
        rows.push(Heading(format!(
            "Listed files ({}) · not embedded",
            self.files.len()
        )));
        for f in &self.files {
            rows.push(Row(
                f.format.clone().unwrap_or_else(|| "File".into()),
                f.name.clone(),
            ));
            let status = match f.inspect(folder) {
                Ok(check) => {
                    checks.insert(rows.len(), Arc::new(check));
                    "Present · hash not verified"
                }
                Err(reason) => reason,
            };
            rows.push(Row("Local copy".into(), status.into()));
            if let Some(n) = f.bytes {
                rows.push(Row("Listed size".into(), format_size(n)));
            }
            if let Some(hash) = &f.sha256 {
                rows.push(Row("Reported SHA-256".into(), hash.clone()));
            }
        }
        rows.push(Heading(
            "Reported permissions · check original licence before use".into(),
        ));
        let p = &self.permissions;
        for (key, value) in [
            ("No credit required", p.no_credit),
            ("Derivatives", p.derivatives),
            ("Different licence", p.different_license),
        ] {
            rows.push(Row(
                key.into(),
                match value {
                    Some(true) => "Yes",
                    Some(false) => "No",
                    None => "Unknown",
                }
                .into(),
            ));
        }
        rows.push(Row(
            "Commercial use".into(),
            match &p.commercial_use {
                Some(v) if !v.is_empty() => v.join(", "),
                Some(_) => "None listed".into(),
                None => "Unknown".into(),
            },
        ));
        if let Some(text) = &self.description {
            rows.push(Row("Description".into(), text.clone()));
        }
        rows
    }
}
pub(crate) struct View {
    heading: &'static str,
    notices: Vec<String>,
    checks: HashMap<usize, Arc<Check>>,
    entries: Vec<MetaEntry>,
    image: Option<Arc<gpui_kit::RenderImage>>,
}
impl View {
    fn from_record(record: &Record, folder: &Path) -> Self {
        let mut checks = HashMap::new();
        let entries = record.rows(folder, &mut checks);
        let mut notices = vec![];
        let image = record.preview.as_ref().and_then(Preview::decode);
        if image.is_none() && record.preview.is_some() {
            notices.push(
                "Embedded preview is damaged or unsupported. Metadata is still available.".into(),
            );
        }
        Self {
            heading: "Offline model record",
            notices,
            checks,
            entries,
            image,
        }
    }
    fn read(path: PathBuf) -> Result<Self> {
        let record = Record::load(&path)?;
        Ok(Self::from_record(&record, path.parent().ok_or(INVALID)?))
    }
}
impl PhotosApp {
    fn record_task(
        &mut self,
        task: impl FnOnce() -> Result<View> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let view = cx
                .background_executor()
                .spawn(async move { task() })
                .await
                .unwrap_or_else(|message| View {
                    heading: "Model record",
                    notices: vec![],
                    checks: HashMap::new(),
                    image: None,
                    entries: vec![MetaEntry::Message(message.into())],
                });
            this.update(cx, |app, cx| {
                app.model_record = Some(view);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    pub(crate) fn open_model_record(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.record_task(move || View::read(path), cx);
    }
    pub(crate) fn pick_model_record(&mut self, cx: &mut Context<Self>) {
        self.record_picker(None, cx);
    }
    pub(crate) fn save_model_record(
        &mut self,
        row: &AiResult,
        index: usize,
        site: Site,
        still: Option<SelectedStill>,
        cx: &mut Context<Self>,
    ) {
        if let Some(record) = Record::capture(row, index, site) {
            self.record_picker(Some((record, still)), cx);
        }
    }
    fn record_picker(
        &mut self,
        record: Option<(Record, Option<SelectedStill>)>,
        cx: &mut Context<Self>,
    ) {
        let saving = record.is_some();
        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: !saving,
            directories: saving,
            multiple: false,
            prompt: Some(
                if matches!(&record, Some((_, Some(_)))) {
                    "Save unencrypted preview and metadata"
                } else if saving {
                    "Save plaintext record here"
                } else {
                    "Open model record"
                }
                .into(),
            ),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |app, cx| {
                    if let Some((mut record, still)) = record {
                        app.record_task(
                            move || {
                                let scope = if let Some(still) = still {
                                    record.attach(still)?;
                                    "with preview"
                                } else {
                                    "metadata only"
                                };
                                let file = record.save(&path)?;
                                let mut view = View::from_record(&record, &path);
                                view.heading = "Model record saved";
                                view.notices.insert(
                                    0,
                                    format!(
                                        "Saved {} · {scope}",
                                        file.file_name().unwrap_or_default().to_string_lossy()
                                    ),
                                );
                                Ok(view)
                            },
                            cx,
                        )
                    } else {
                        app.open_model_record(path, cx)
                    }
                })
                .ok();
            }
        })
        .detach();
    }
    pub(crate) fn dismiss_record(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.model_record = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }
    pub(crate) fn render_model_record(
        &self,
        height: f32,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let view = self.model_record.as_ref()?;
        let mut body = v_flex().w_full().gap_3().pr_3();
        if let Some(image) = &view.image {
            let frame_height = (height * 0.39).clamp(140., 440.);
            let size = image.size(0);
            let aspect = size.width.0 as f32 / size.height.0 as f32;
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(frame_height))
                    .flex_shrink_0()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(gpui_kit::rgb(0x1a1a1a))
                    .child(
                        img(image.clone())
                            .w(px(frame_height * aspect))
                            .max_w_full()
                            .h(px(frame_height))
                            .object_fit(gpui_kit::ObjectFit::Contain),
                    ),
            );
        }
        for notice in &view.notices {
            body = body.child(div().text_sm().child(notice.clone()));
        }
        let mut entries = std::borrow::Cow::Borrowed(view.entries.as_slice());
        let mut actions = HashMap::new();
        for (&i, check) in &view.checks {
            let (status, action) = self.activity.check_state(check);
            if let MetaEntry::Row(_, value) = &mut entries.to_mut()[i] {
                *value = status;
            }
            actions.insert(i, action);
        }
        for (i, entry) in entries.iter().enumerate() {
            body = match entry {
                MetaEntry::Heading(s) => body.child(
                    div()
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(s.clone()),
                ),
                MetaEntry::Message(s) => body.child(div().text_sm().child(s.clone())),
                MetaEntry::Row(name, value) => body.child(
                    v_flex()
                        .gap_1()
                        .child(
                            h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(name.clone()),
                                )
                                .child(
                                    Button::new(("record-copy", i))
                                        .xsmall()
                                        .ghost()
                                        .icon(Icon::new(gpui_kit::assets::IconName::Copy))
                                        .tooltip("Copy value")
                                        .on_click(cx.listener({
                                            let value = value.clone();
                                            move |app, _, window, cx| {
                                                app.copy_metadata_text(value.clone(), window, cx)
                                            }
                                        })),
                                ),
                        )
                        .child(div().text_sm().child(value.clone())),
                ),
            };
            if let Some(action) = actions.remove(&i) {
                let check = view.checks[&i].clone();
                let (label, hint) = match action {
                    activity::CheckAction::Verify => (
                        "Verify local file",
                        "Read this file and compare its SHA-256 with the saved record. A match does not establish safety.",
                    ),
                    _ => (
                        "Cancel verification",
                        "Stop checking this file without changing it.",
                    ),
                };
                body = body.child(
                    Button::new(("verify-record-file", i))
                        .small()
                        .outline()
                        .label(label)
                        .tooltip(hint)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.check_action(check.clone(), &action, cx)
                        })),
                );
            }
        }
        let card = v_flex()
            .id("record-card")
            .w(px(660.))
            .max_w_full()
            .max_h(px((height - 64.).max(180.)))
            .p_4()
            .gap_3()
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .child(div().text_lg().child(view.heading))
                    .child(div().flex_1())
                    .children(
                        self.copy_all_metadata(&entries, cx)
                            .map(|button| div().w(px(184.)).child(button)),
                    )
                    .child(
                        Button::new("close-record")
                            .small()
                            .primary()
                            .label("Close")
                            .on_click(
                                cx.listener(|app, _, window, cx| app.dismiss_record(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("record-fields")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            );
        Some(
            div()
                .id("record-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::rgba(0x00000070))
                .on_click(cx.listener(|app, _, window, cx| app.dismiss_record(window, cx)))
                .child(card)
                .into_any_element(),
        )
    }
}
