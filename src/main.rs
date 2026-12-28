// Explorer should not allocate a console for the normal Windows GUI launch.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod activity;
mod activity_symbols;
mod ai_browser;
mod ai_search;
mod civitai_download;
mod clock;
mod command_palette;
mod dates;
mod display;
mod dock;
mod edition;
mod gallery;
mod glass;
mod image_text;
mod inspector;
mod inspector_preferences;
mod insights;
mod media;
#[cfg(feature = "mcp")]
mod mcp;
mod overview;
mod people;
mod person_details;
mod panels;
mod settings;
mod shell;
mod source_tree;
mod tags;
mod update;
mod vault;
#[cfg(target_os = "macos")]
mod vault_access;
mod vault_search;
mod vault_lifecycle;
mod vault_import;
mod weights;
mod model_record;
mod video;
mod faces;
mod folder_watch;
mod fsutil;
use vault_search::{Change as VaultChange, VaultView};

use display::{DEFAULT_SIZE, DisplayOptions, MAX_SIZE, MIN_SIZE};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::animation::ease_in_out_cubic;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, h_flex, v_flex,
    button::{Button, ButtonVariants as _},
    Icon, IconName, Sizable as _,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem},
    label::Label,
    scroll::{ScrollbarAxis, ScrollableElement as _},
    status_bar::StatusBar,
    tab::{Tab, TabBar},
    notification::Notification, WindowExt as _,
    v_virtual_list, VirtualListScrollHandle,
};
use gpui_kit::{
    px, rgb, size, App, AppContext, Context, Entity, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyBinding, Menu, MenuItem, ParentElement,
    StyledImage as _,
    Render, StatefulInteractiveElement as _, Styled,
    Window, div, img,
};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::path::{Path, PathBuf};
use std::rc::Rc;
#[cfg(target_os = "macos")]
use std::cell::Cell;
use std::time::Duration;

// ─── Actions ────────────────────────────────────────────────────────────────

gpui_kit::actions!(
    assetvault,
    [
        Quit,
        CloseViewer,
        OpenFolder,
        OpenModelLibrary,
        NewVault,
        NewFolder,
        LockVaults,
        About,
        CommandPalette,
        ShowImages,
        ShowAiBrowser,
        ShowPeople,
        OpenSettings,
        CheckForUpdates,
        HideApp,
        HideOthers,
        ShowAll,
        ToggleActivityBar,
        ToggleSidebar,
        ToggleMetadata,
        RestoreLayout,
        MinimizeWindow,
        ZoomWindow,
        ToggleFullScreen,
        UserGuide,
        AppearanceLight,
        AppearanceDark,
        ToggleAppearance,
        FocusSearch,
    ]
);

// ─── Icons & colours ────────────────────────────────────────────────────────
// Monochrome SVG icons (drawn in the tray of the gpui-kit Icon element with
// the theme's text colour). The lock and map-pin shapes are adapted from
// Lucide (ISC licence: https://lucide.dev).

const ICON_LOCK_CLOSED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"#;
const ICON_LOCK_OPEN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/></svg>"#;
const ICON_MAP_PIN: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0"/><circle cx="12" cy="10" r="3"/></svg>"#;

/// AI-generated badge background (pink-700; white text contrast ≥ 5:1).
fn ai_badge_bg() -> gpui_kit::Rgba {
    rgb(0xBE185D)
}

/// Render a monochrome SVG icon at `size` logical pixels in `color`.
fn svg_icon(data: &'static [u8], size: f32, color: gpui_kit::Hsla) -> gpui_kit::AnyElement {
    Icon::default()
        .data(data)
        .with_size(px(size))
        .text_color(color)
        .into_any_element()
}

/// Switch the light/dark appearance and refresh the menu bar check marks.
fn set_appearance(mode: gpui_kit::component::ThemeMode, cx: &mut App) {
    gpui_kit::component::Theme::change(mode, None, cx);
    cx.set_menus(build_app_menus(cx));
}

/// Name shown in the About dialog and app menu.
const APP_NAME: &str = "PrismVault";
/// Author shown in the About dialog.
const APP_AUTHOR: &str = "Rowland Watkins";
/// Short git hash of this build (set by `build.rs`).
const BUILD_HASH: &str = env!("ASSETVAULT_BUILD_HASH");

// ─── macOS app-menu helpers (AppKit hide / hide others / show all) ──────────

#[cfg(target_os = "macos")]
fn mac_nsapp_selector(selector: &str) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    // Only AppKit's NSApplication responds to these selectors; look the class
    // up dynamically so no AppKit bindings are needed.
    let Some(cls) = AnyClass::get(c"NSApplication") else {
        return;
    };
    unsafe {
        let app: *mut AnyObject = msg_send![cls, sharedApplication];
        if app.is_null() {
            return;
        }
        let nil: *mut AnyObject = std::ptr::null_mut();
        match selector {
            "hide" => {
                let _: () = msg_send![app, hide: nil];
            }
            "hideOthers" => {
                let _: () = msg_send![app, hideOtherApplications: nil];
            }
            "showAll" => {
                let _: () = msg_send![app, unhideAllApplications: nil];
            }
            _ => {}
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn mac_nsapp_selector(_selector: &str) {}

/// Build the native macOS menu bar: app menu (About, Services, Hide/Show,
/// Quit), File, Edit, View, Window and Help.
fn build_app_menus(cx: &App) -> Vec<Menu> {
    use gpui_kit::component::input;
    use gpui_kit::component::ActiveTheme as _;
    let dark = cx.theme().mode.is_dark();
    vec![
        Menu {
            name: APP_NAME.into(),
            items: vec![
                MenuItem::action(format!("About {APP_NAME}"), About),
                MenuItem::action("Check for Updates…", CheckForUpdates),
                MenuItem::separator(),
                MenuItem::action("Settings…", OpenSettings),
                MenuItem::separator(),
                MenuItem::os_submenu("Services", gpui_kit::SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action(format!("Hide {APP_NAME}"), HideApp),
                MenuItem::action("Hide Others", HideOthers),
                MenuItem::action("Show All", ShowAll),
                MenuItem::separator(),
                MenuItem::action(format!("Quit {APP_NAME}"), Quit),
            ],
            disabled: false,
        },
        Menu {
            name: "File".into(),
            items: [
                Some(MenuItem::action("Open…", OpenFolder)),
                (!edition::is_store()).then(|| MenuItem::action("Model Library", OpenModelLibrary)),
                Some(MenuItem::separator()),
                Some(MenuItem::action("New Vault…", NewVault)),
                Some(MenuItem::action("New Folder…", NewFolder)),
                Some(MenuItem::separator()),
                Some(MenuItem::action("Lock All Vaults", LockVaults)),
            ]
            .into_iter()
            .flatten()
            .collect(),
            disabled: false,
        },
        Menu {
            name: "Edit".into(),
            items: vec![
                MenuItem::action("Undo", input::Undo),
                MenuItem::action("Redo", input::Redo),
                MenuItem::separator(),
                MenuItem::action("Cut", input::Cut),
                MenuItem::action("Copy", input::Copy),
                MenuItem::action("Paste", input::Paste),
                MenuItem::separator(),
                MenuItem::action("Delete", input::Delete),
                MenuItem::action("Select All", input::SelectAll),
            ],
            disabled: false,
        },
        Menu {
            name: "View".into(),
            items: vec![
                MenuItem::action("Toggle Activity Bar", ToggleActivityBar),
                MenuItem::action("Toggle Sidebar", ToggleSidebar),
                MenuItem::action("Toggle Metadata Panel", ToggleMetadata),
                MenuItem::action("Restore Default Layout", RestoreLayout),
                MenuItem::separator(),
                MenuItem::Submenu(Menu {
                    name: "Appearance".into(),
                    items: vec![
                        MenuItem::action("Light", AppearanceLight).checked(!dark),
                        MenuItem::action("Dark", AppearanceDark).checked(dark),
                    ],
                    disabled: false,
                }),
            ],
            disabled: false,
        },
        Menu {
            name: "Window".into(),
            items: vec![
                MenuItem::action("Minimize", MinimizeWindow),
                MenuItem::action("Zoom", ZoomWindow),
                MenuItem::action("Toggle Full Screen", ToggleFullScreen),
            ],
            disabled: false,
        },
        Menu {
            name: "Help".into(),
            items: vec![
                MenuItem::action(format!("{APP_NAME} User Guide"), UserGuide),
                MenuItem::separator(),
                MenuItem::action(format!("About {APP_NAME}"), About),
            ],
            disabled: false,
        },
    ]
}

// ─── Constants ──────────────────────────────────────────────────────────────

const SIDEBAR_WIDTH: f32 = 160.0;
/// Width of the toolbar search box.
const SEARCH_W: f32 = 320.0;
/// Number of files processed per background batch (AI detection + thumbnails).
const PROCESS_BATCH: usize = 8;
/// Number of concurrent background processing workers.
const PROCESS_WORKERS: usize = 4;
/// Resolution of the interactive 3D viewer render.
const MODEL_RENDER_SIZE: u32 = 800;
const MAP_OVERLAY_W: u32 = 800;
const MAP_OVERLAY_H: u32 = 520;
/// Width of the right-hand metadata panel.
const META_PANEL_WIDTH: f32 = 300.0;
const SIDEBAR_ANIM_MS: u64 = 180;
const META_ANIM_MS: u64 = 180;
/// Height of the filename strip below the image.
const LABEL_H: f32 = 34.0;
const GAP: f32 = 8.0;
const CARD_RADIUS: f32 = 7.0;

// ─── Main (mirrors gpui-kit story app main.rs) ──────────────────────────────

fn main() {
    let mut arguments = std::env::args();
    let _ = arguments.next();
    match arguments.next().as_deref() {
        // The sandbox would refuse every folder an MCP client names.
        #[cfg(not(feature = "mcp"))]
        Some("mcp-stdio" | "--mcp-stdio") => {
            eprintln!("This version of PrismVault does not include the MCP server.");
            std::process::exit(2);
        }
        #[cfg(feature = "mcp")]
        Some("mcp-stdio" | "--mcp-stdio") => {
            if let Err(error) = mcp::run_stdio(arguments.collect()) {
                eprintln!("PrismVault MCP: {error}");
                std::process::exit(2);
            }
            return;
        }
        // Lets package tests confirm which edition an installed copy runs as.
        Some("--edition") => {
            println!("{}", if edition::is_store() { "store" } else { "standard" });
            return;
        }
        _ => {}
    }

    // The default component subset omits the activity and Display Options icons.
    let app = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);

    app.run(move |cx| {
        let launch = LaunchFolder::prepare(cx);
        gpui_kit::init(cx);
        cx.set_app_identity(edition::APP_ID, "PrismVault");
        cx.activate(true);

        cx.bind_keys([
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-q", Quit, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("alt-f4", Quit, None),
            KeyBinding::new("escape", CloseViewer, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-,", OpenSettings, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-,", OpenSettings, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-c", CommandPalette, Some("Browser")),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-shift-p", CommandPalette, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-o", OpenFolder, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-shift-l", OpenModelLibrary, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-shift-l", OpenModelLibrary, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-o", OpenFolder, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-n", NewVault, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-n", NewVault, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("shift-cmd-n", NewFolder, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("shift-ctrl-n", NewFolder, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-l", LockVaults, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-l", LockVaults, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-h", HideApp, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("alt-cmd-h", HideOthers, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("alt-cmd-a", ToggleActivityBar, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-alt-a", ToggleActivityBar, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("alt-cmd-s", ToggleSidebar, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-1", ShowImages, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-2", ShowAiBrowser, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-3", ShowPeople, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-4", OpenSettings, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-5", UserGuide, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-6", ToggleAppearance, Some("!Gallery")),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-1", ToggleSidebar, Some("!Gallery")),
            #[cfg(target_os = "macos")]
            KeyBinding::new("alt-cmd-i", ToggleMetadata, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-m", MinimizeWindow, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("ctrl-cmd-f", ToggleFullScreen, None),
            KeyBinding::new("shift-cmd-/", UserGuide, None),
            #[cfg(target_os = "macos")]
            KeyBinding::new("cmd-f", FocusSearch, None),
            #[cfg(not(target_os = "macos"))]
            KeyBinding::new("ctrl-f", FocusSearch, None),
        ]);
        cx.on_action(|_: &Quit, cx: &mut App| {
            cx.quit();
        });
        cx.on_action(|_: &HideApp, _cx: &mut App| mac_nsapp_selector("hide"));
        cx.on_action(|_: &HideOthers, _cx: &mut App| mac_nsapp_selector("hideOthers"));
        cx.on_action(|_: &ShowAll, _cx: &mut App| mac_nsapp_selector("showAll"));
        cx.on_action(|_: &AppearanceLight, cx: &mut App| {
            set_appearance(gpui_kit::component::ThemeMode::Light, cx)
        });
        cx.on_action(|_: &AppearanceDark, cx: &mut App| {
            set_appearance(gpui_kit::component::ThemeMode::Dark, cx)
        });
        cx.on_action(|_: &ToggleAppearance, cx: &mut App| {
            use gpui_kit::component::ActiveTheme as _;
            let next = if cx.theme().mode.is_dark() {
                gpui_kit::component::ThemeMode::Light
            } else {
                gpui_kit::component::ThemeMode::Dark
            };
            set_appearance(next, cx);
        });

        cx.set_menus(build_app_menus(cx));

        let window_size = size(px(1200.0), px(800.0));
        let window_bounds = gpui_kit::Bounds::centered(None, window_size, cx);

        gpui_kit::open_window(
            gpui_kit::WindowOptions {
                window_bounds: Some(gpui_kit::WindowBounds::Windowed(window_bounds)),
                window_min_size: Some(gpui_kit::Size {
                    width: px(shell::MIN_WINDOW_WIDTH),
                    height: px(320.),
                }),
                ..shell::window_options()
            },
            cx,
            move |window, cx| {
                let view = cx.new(|cx| PhotosApp::new(window, cx, launch));
                // GPUI's notification area does not exist during PhotosApp::new.
                // Confirm the installation only after the root is attached.
                let startup = view.downgrade();
                window.on_next_frame(move |window, cx| {
                    if let Ok(Some(version)) = startup.update(cx, |app, cx| app.confirm_update(cx)) {
                        window.push_notification(
                            Notification::success(format!("Updated to PrismVault {version}")),
                            cx,
                        );
                    }
                });
                let focus_handle = view.focus_handle(cx);
                window.defer(cx, move |window, cx| {
                    if window.focused(cx).is_none() {
                        focus_handle.focus(window, cx);
                    }
                });
                view
            },
        )
        .detach();
    });
}

// ─── PhotosApp ──────────────────────────────────────────────────────────────

struct PhotosApp {
    focus_handle: FocusHandle,
    scroll_handle: VirtualListScrollHandle,
    meta_scroll_handle: VirtualListScrollHandle,
    settings_scroll_handle: VirtualListScrollHandle,
    inspector_preferences: inspector_preferences::InspectorPreferences,
    image_text_edit: Option<image_text::ImageTextEdit>,
    command_palette: command_palette::CommandPaletteState,
    inspector_auto_opened: bool,
    #[cfg(target_os = "macos")]
    navigation_glass: Option<Rc<glass::NavigationGlass>>,
    /// Window transparency applied by the paint callback.
    #[cfg(target_os = "macos")]
    glass_window_active: Rc<Cell<bool>>,
    /// Root-surface transparency applied through the Base Root style.
    #[cfg(target_os = "macos")]
    glass_root_active: Cell<bool>,
    /// Desired state for the current render, before paint applies it.
    #[cfg(target_os = "macos")]
    glass_pending_active: bool,
    #[cfg(target_os = "macos")]
    navigation_glass_error: Option<String>,
    #[cfg(target_os = "macos")]
    activity_symbols: HashMap<activity_symbols::Symbol, activity_symbols::CachedSymbol>,
    folders: Vec<PathBuf>,
    current_folder: Option<usize>,
    files: Rc<Vec<media::scan::MediaFile>>,
    /// Row size cache: one entry per grid row (the virtual list indexes rows).
    row_sizes: Rc<Vec<gpui_kit::Size<gpui_kit::Pixels>>>,
    gallery: gallery::Gallery,
    /// Index into the filtered folder while the gallery is open.
    viewer: Option<usize>,
    /// Focus handle for the viewer overlay (so arrow keys / Esc work).
    viewer_focus: FocusHandle,
    /// Active metadata tab: 0 = File, 1 = EXIF.
    meta_tab: usize,
    /// Index into `files` of the file whose metadata is shown.
    selected: Option<usize>,
    /// Search box state (filters the grid by filename).
    search_input: Entity<InputState>,
    /// Lower-cased search query (empty = no filter).
    search_query: String,
    /// All scanned files in the current folder (unfiltered).
    all_files: Vec<media::scan::MediaFile>,
    /// Grid ordering key and direction.
    sort_key: SortKey,
    sort_asc: bool,
    source_filter: SourceFilter,
    date_generation: u64,
    dates_loading: bool,
    capture_dates: HashMap<String, dates::CaptureDate>,
    insights: insights::State,
    source_trees: HashMap<String, Entity<gpui_kit::component::tree::TreeState>>,
    source_section_focus: HashMap<String, FocusHandle>,
    source_count_transition: gpui_kit::base::TransitionState<f32>,
    source_scroll_handle: gpui_kit::ScrollHandle,
    source_selection: String,
    source_section_targets: HashMap<String, (bool, u64)>,
    pending_source_removals: Vec<source_tree::PendingSourceRemoval>,
    source_removal_generations: HashMap<String, u64>,
    source_animation_generation: u64,
    /// Cache of AI-generated detection results by path (lazy, computed on
    /// first sight of a grid cell).
    ai_cache: HashMap<PathBuf, bool>,
    /// Cache of HDR detection by path. `Some(true)` = HDR, `Some(false)` = SDR,
    /// and `None` = no badge (missing, non-HEIF, or unreadable data).
    hdr_cache: HashMap<PathBuf, Option<bool>>,
    /// Cache of GPS locations by path (None = no location data).
    location_cache: HashMap<PathBuf, Option<media::geo::GeoPoint>>,
    /// First-seen ("Added") times for files in the current folder scan.
    added_cache: HashMap<PathBuf, std::time::SystemTime>,
    /// In-memory mini-map render cache: (key, image). Never persisted.
    map_cache: Option<(String, Arc<gpui_kit::RenderImage>)>,
    /// Which grid location-pin badge is hovered (shows coordinates).
    hovered_pin: Option<String>,
    /// Enlarged, zoomable/pannable map overlay.
    map_overlay: Option<MapOverlay>,
    /// About dialog open.
    about_open: bool,
    settings_open: bool,
    settings_ai: bool,
    /// User Guide dialog open.
    guide_open: bool,
    /// Render cache for the enlarged map overlay.
    map_overlay_cache: Option<(String, Arc<gpui_kit::RenderImage>)>,
    /// True while a background folder scan is in flight.
    scanning: bool,
    /// Refreshes the open folder when its files change; dropping it stops.
    folder_watch: Option<gpui_kit::Task<()>>,
    /// Bumped on each folder load so stale scan results are ignored.
    scan_generation: u64,
    /// True while the background processing job (AI detection + thumbnails)
    /// is running over the current folder's files.
    processing: bool,
    progress_visible: bool,
    process_done: usize,
    folder_overview: overview::Overview,
    process_total: usize,
    process_generation: u64,
    media_metadata_run: Option<u64>,
    thumbnail_run: Option<u64>,
    /// Cached thumbnail file paths for files that have a thumbnail.
    thumb_ready: HashMap<PathBuf, PathBuf>,
    startup_preview: Option<FolderStartupPreview>,
    startup_images: HashMap<PathBuf, Arc<gpui_kit::RenderImage>>,
    /// HEIC/AVIF files whose viewer preview is currently being generated.
    preview_pending: HashSet<PathBuf>,
    /// Interactive 3D model for the viewer (rotatable with the mouse).
    model_view: Option<ModelView>,
    /// Unlocked vaults (encrypted `.pvlib` libraries).
    vaults: Vec<VaultSlot>,
    /// Selected vault (grid shows the vault instead of the folder).
    current_vault: Option<usize>,
    /// Modal state while creating a new vault.
    vault_prompt: Option<VaultPrompt>,
    /// True while external files are dragged over the vault grid.
    drop_hover: bool,
    /// Selected item index within the current vault (for metadata).
    selected_vault_item: Option<usize>,
    /// Focus the vault password field on the next frame.
    vault_focus_pending: bool,
    /// Open vault image viewer: (vault slot index, item index).
    vault_viewer: Option<(usize, usize)>,
    /// Decoded full image for the vault item being viewed.
    vault_view_image: Option<(vault::ItemId, Arc<gpui_kit::RenderImage>)>,
    /// Decode error for the vault item being viewed.
    vault_view_error: Option<String>,
    /// Password / confirmation fields for the vault prompt.
    vault_password: Entity<InputState>,
    vault_confirm: Entity<InputState>,
    /// Cached EXIF/metadata lines for `meta_cache_path`.
    meta_cache: Option<(PathBuf, Vec<String>)>,
    /// Creation time (birth time) of the file whose metadata is shown.
    meta_created: Option<std::time::SystemTime>,
    meta_dimensions: Option<(u32, u32)>,
    /// Number of columns in the grid (responsive to the window width).
    grid_cols: usize,
    /// Actual width can be smaller than the saved preference in narrow windows.
    grid_cell: f32,
    display: DisplayOptions,
    size_slider: Entity<SliderState>,
    reveal_selection: bool,
    /// Full name of the currently hovered grid card (tooltip hint).
    hovered_name: Option<String>,
    /// Selected section index in the User Guide dialog.
    guide_section: usize,
    /// Image viewer zoom (1.0 = fit to window) and pan offset in logical px.
    img_zoom: f32,
    img_pan: (f32, f32),
    /// Last mouse position while dragging an image in the viewer.
    img_drag: Option<(f32, f32)>,
    /// Active workspace: Image Browser or AI Browser.
    active_section: ai_browser::Section,
    /// AI Browser (CivitAI downloader) state.
    ai_browser: ai_browser::AiBrowserState,
    activity: activity::Activity,
    model_record: Option<model_record::View>,
    archive_review: Option<model_record::archive::Review>,
    /// Native libmpv player for the selected Civitai video (AI Browser).
    video_player: Option<video::VideoPlayer>,
    /// Local People / face clustering workspace.
    people: people::PeopleState,
    /// Vault entries are purged on edit/close; folder entries are purged on scans.
    property_face_crops: HashMap<people::PropertyFaceKey, Arc<gpui_kit::RenderImage>>,
    property_face_pending: HashSet<people::PropertyFaceKey>,
    property_face_generation: u64,
    /// In-memory semantic tag cache (model labels, never written to disk).
    tags: tags::TagState,
    /// Update manifest / download state.
    update: update::UpdateState,
    /// Gallery face-position editor state.
    face_edit: Option<gallery::FaceEdit>,
    /// Rename dialog requested from a gallery face context menu.
    pending_people_rename: Option<people::PersonKey>,
    /// Seek bar for the video viewer.
    video_slider: Entity<SliderState>,
}

/// One section of the in-app User Guide.
#[derive(Clone, Copy)]
struct GuideSection {
    title: &'static str,
    body: &'static str,
    /// Screenshot (JPEG bytes) shown under the text.
    image: &'static [u8],
}

/// User Guide contents (also mirrored in `docs/user-guide.md`).
const GUIDE_SECTIONS: &[GuideSection] = &[
    GuideSection {
        title: "Overview",
        body: "PrismVault browses image folders, 3D models and encrypted vaults, and includes an AI Browser for Civitai plus local People and tags. Toggle the activity bar with the button beside the window controls (⌥⌘A), with a smooth collapse animation. The rail shows blue symbols and activity names by default; Settings → Layout → Hide activity names switches to the compact icon-only rail. Use ⌘1–⌘6 for Image Browser, AI Browser, People, Settings, User Guide and light/dark appearance. ⌘1 also toggles Sources when already in Image Browser; ⌥⌘S remains the direct Sources shortcut. Gallery number-key zoom controls are preserved. Settings, User Guide and the light/dark toggle are at the bottom. Drag a side panel divider to resize it, or double-click to reset; hiding or showing sources/properties animates while the grid resizes smoothly. The left pane uses app-owned collapsible Library and Sources headers with right-aligned hover-only disclosure arrows, plus a GPUI-kit Tree for each section’s depth-indented children. Folder and vault rows use FolderOpen and LockKeyhole icons respectively. When no folders or vaults are open, SOURCES has no child rows and the main empty state says Add a Source to Get Started with an Open Source button. An existing but empty folder keeps This folder has no images and Open Folder. DATES provides No Date, On This Day, 2000s, 2010s and 2020s filters using EXIF capture dates in the current folder or unlocked vault, never filesystem timestamps. No Date means valid images with no EXIF capture date; unreadable and not-yet-loaded items are not misclassified. On This Day uses the current month/day over the current year and previous four years. PLACES remains an empty collapsible placeholder for later categorisation. PEOPLE lists indexed people, or No People when the current source has none. All Items clears search and People restrictions, Favorites uses existing stars, and Hidden shows only hidden items. Insights, directly beneath All Items, aggregates every open folder and unlocked vault into total/photo/video/favorite cards, EXIF capture-date coverage, photo-only capture charts, and an On This Day five-year anniversary list. Hovering a bar shows exactly one rounded bubble with its period and photo count while sibling bars in that chart fade to 25%. Photography Style ranks EXIF aperture, ISO and focal-length buckets; Cameras Used ranks camera models; Faces reports current scan coverage, items with and without faces, the maximum face count and common face counts. Missing EXIF, unscanned or stale face data are reported rather than estimated; locked vaults are excluded and hidden items are included. Use ↑/↓ to move through rows and ←/→ or click a header to collapse or expand it with animated height and opacity. Opening or adding a folder or vault returns to Image Browser and expands Sources with the same animation, cancelling temporary inspector displacement; new rows grow and removed rows shrink. Launching alone preserves a collapsed preference, and Reduced Motion is respected. A bottom + button opens New Chapter…, New Person…, New Group…, New Location… and New Source… with dividers; only New Source… is enabled and picks an existing folder, while the other items are disabled placeholders. Opposite the + button, a circular percentage indicator shows active processing for the selected source and hides when idle. The middle grid shows a responsive two-to-five-column thumbnail grid, the right pane shows the overview or metadata (File / EXIF / Tags / People, including detected face thumbnails) and a location mini-map, and the status bar shows the item count, processing progress and Activity for transfers and local tasks. Hovering a card shows its full name and expands the pin badge; single-click selects, double-click opens. Use the arrow keys to move the selection and Enter or Space to open.",
        image: include_bytes!("../assets/guide/01-overview.jpg"),
    },
    GuideSection {
        title: "Grid, badges and sorting",
        body: "Image Browser and AI Browser Models/Images/Videos grids use two to five columns, targeting comfortable card widths as the window and side panels change. GIF and 3D badges appear by default. HEIF images show SDR at the top-left after background analysis, with AI stacked below it when both are present; HDR stays below the format badge at the top-right. Unreadable or unsupported files show no dynamic-range badge. Use the Display Options sliders icon for filenames, extensions, format badges, AI and GPS indicators, and uncropped thumbnails, or open PrismVault → Settings (⌘,) to change these preferences, put search and sort on a second bar, choose a 12-hour or 24-hour clock, or restore defaults. Changes save automatically. A pink AI badge indicates a filename or metadata match, not proof of origin. A pin marks GPS data. The sort button next to the search box offers Date, Name, Size and File type, plus Reverse order. Clicking a folder or vault in the left pane switches the grid between folders and vaults. The offline Model Library keeps its own model-card size slider.",
        image: include_bytes!("../assets/guide/02-sort.jpg"),
    },
    GuideSection {
        title: "Searching",
        body: "Press ⌘F to search the current folder or unlocked vault by filename, including its extension. The count shows N of M items. The gallery follows the results and sort order. Clear with × or Clear search. Each unlocked vault keeps its own search and sort in memory until you close it. A vault permits one cooperating writer at a time; closing it clears related viewing state, and reselecting a vault clears a temporary People restriction.",
        image: include_bytes!("../assets/guide/03-search.jpg"),
    },
    GuideSection {
        title: "AI Browser: discovery",
        body: "Use File → Model Library (⇧⌘L) to open saved records offline. Choose a folder, search locally, and click a card to inspect it. Use the numbered arrow to cycle snapshots. All records filters by local weights, preview only or metadata only. Local means at least one listed SafeTensor is present, not checksum verified. The footer counts distinct files across the scanned library. Discover contacts Civitai. Its Models, Images and Videos tabs browse each feed in a responsive grid; the search field adapts to the tab (model, tag or creator on Models; uploader username on Images and Videos). Choose the site (civitai.red or civitai.com), a sort order, and use Refresh to reload. Paging loads automatically near the end of the grid; Retry page appears if it stalls. The count shows loaded items, not the whole catalogue. Only Discover sends search text to Civitai; HTTP 451 means the service is unavailable in your region.",
        image: include_bytes!("../assets/guide/15-ai-models.jpg"),
    },
    GuideSection {
        title: "AI Browser: filters & sorting",
        body: "Filters beside Sort narrows the current tab by time period, base model, model type and on-site generation flags. Choose chips, then Apply filters; Reset restores the last applied choices and Clear all filters immediately removes this tab's filters. Models, Images and Videos remember independent filter snapshots for the session. Use the sort menu beside the search box to choose each tab's order.",
        image: include_bytes!("../assets/guide/16-ai-filters.jpg"),
    },
    GuideSection {
        title: "AI Browser: model details & gallery",
        body: "Double-click a model or select Open model to inspect its versions and still previews. The filmstrip and ←/→ change previews; Details (I) shows or hides the version selector, files and Generation metadata. Copy individual fields or Copy all metadata; missing generation data is fetched by public image ID. Back and Forward (⌘[ / ⌘]) step through one entry; Esc returns to the grid. Image results use the same gallery. Save model record… writes metadata only. Save with preview… includes the selected still and available generation fields, including prompts. Both write unencrypted JSON without weights. Reopen via Image Browser → Open or AI Browser → Open record… and use Verify local file to compare a companion file with its listed SHA-256.",
        image: include_bytes!("../assets/guide/17-ai-details.jpg"),
    },
    GuideSection {
        title: "AI Browser: settings",
        body: "Settings → AI Browser (⌘,) chooses the catalogue site and shared Images/Videos ratings (PG, PG-13, R, X, XXX; PG only by default; NSFW only selects R, X and XXX for adults). Model previews remain PG-filtered. Changing the site or applicable ratings clears results and reloads when the AI Browser is visible. These settings do not change the folder downloader, which uses civitai.com.",
        image: include_bytes!("../assets/guide/18-ai-settings.jpg"),
    },
    GuideSection {
        title: "AI Browser: image & video tags",
        body: "Select an Images or Videos result to lazily load its tags from Civitai's internal tag endpoint. Tags are filtered by the selected ratings, cached in memory per site/image ID/ratings, and shown as clickable chips under Tags in the inspector; while loading it shows Loading…, and if the request fails it shows Unavailable without affecting other metadata. The public Civitai listing API does not include these tags. Model listings already include their own tags.",
        image: include_bytes!("../assets/guide/22-ai-image-tags.jpg"),
    },
    GuideSection {
        title: "AI Browser: Tag Viewer",
        body: "Click a tag chip to open the Tag Viewer: an Images feed filtered to that numeric Civitai tag ID, with Back to restore the previous AI Browser browse/query/sort and Refresh to reload the tag feed. Tags from tag-viewer results are clickable too, letting you chain tags while keeping the original Back destination. The public listing API accepts numeric tags= IDs; names alone are not used as the filter.",
        image: include_bytes!("../assets/guide/23-ai-tag-viewer.jpg"),
    },
    GuideSection {
        title: "AI Browser: User Viewer",
        body: "The Creator value in a model, image or video result is a clickable link. It opens the User Viewer: an Images feed for that uploader's username, with the same Back and Refresh controls. Switching between tags and creators replaces the active feed while keeping the original Back destination. Copy all metadata still includes the plain creator value.",
        image: include_bytes!("../assets/guide/24-ai-user-viewer.jpg"),
    },
    GuideSection {
        title: "AI Browser: downloads & Activity",
        body: "Archive model… saves a version to your Library. Select optional files, previews and generation fields, choose a library folder and click Start archive. Existing folders are not replaced. Select Add missing items to an existing archive to reuse matching files and add new previews. Download model file… queues an individual SafeTensor; PrismVault checks free space and verifies size and SHA-256 before publishing. Download version media… opens the media download review for images and videos. Start Download writes unencrypted files, metadata sidecars and a local tracking database — never a vault. Downloads refuse to overwrite media or sidecars; tracking is per destination, and tag downloads number same-day CSV reports rather than overwriting earlier ones. Activity reports sidecar conflicts separately. Activity in the status bar or toolbar has Tasks and Downloads tabs with stage summaries, progress bars and guarded ETAs, plus Cancel and Retry controls. On macOS the Dock tile shows a count badge while transfers are active or queued. Queue history and 30 outcomes live in memory for the session only.",
        image: include_bytes!("../assets/guide/19-ai-downloads.jpg"),
    },
    GuideSection {
        title: "Activity: Tasks and Downloads",
        body: "Activity's Tasks tab summarizes media metadata, thumbnails, machine learning and vault imports; Downloads summarizes transfers, hashing and archives. Pending means queued, active and retryable unfinished work; Processed counts successful completions only, with failed, cancelled and skipped work reported separately. Rows include progress bars in files, bytes or model operations, and an ETA appears only when recent throughput samples support it. Current jobs retain Cancel and Retry, finished jobs are collapsible, and Clear history applies only to the current tab. Face scans report total, new and known clustering assignments; these are assignments, not accuracy scores. Tag jobs are session-only and clear when the selection or vault changes; face scan results remain indexed as described in People.",
        image: include_bytes!("../assets/guide/25-activity-local-tasks.jpg"),
    },
    GuideSection {
        title: "People — local face recognition",
        body: "Click the People icon in the activity rail to detect, group and name faces in the current folder or unlocked vault. When no people are indexed, Sources shows No People and the workspace shows No People Yet, Add your first person to get started, and an Add Person... button. Add Person... opens a source picker if needed or starts the same local scan. Indexed names appear under PEOPLE and filter the grid to that person's photos. Rename and reassign sessions suspend Gallery shortcuts so letters including i and t enter the name normally; shortcuts resume after Save or Cancel. Vault scans count saved photos, including those with no faces. If Activity shows Partial or Failed, use Scan faces again to retry unsaved photos. Face detection and embeddings run locally on this computer (YuNet + SFace via ONNX Runtime on the CPU); nothing is uploaded. Choose Scan faces to index supported images; folder scans skip unchanged files and vault scans skip already-scanned items. Add missing person… opens a draggable new face box for empty or populated selections and inserts the confirmed face into the local folder index or encrypted vault bundle. Click a person card to filter the grid to that person's photos (clear with the Person chip beside search); click a person's name (including Unnamed person) to edit it inline, drag a person card onto another card to merge them, right-click a card to remove a false face capture (or all faces in the person), or click … to rename or merge clusters. Detected faces show native boxes in the Gallery, with name labels for named people. The properties People tab shows the selected photo's detected faces and thumbnails and reuses these scan, filter and naming actions. Folder data lives in the local faces.sqlite index; vault face bundles, cover crops and names stay encrypted inside .pvlib and only in memory while unlocked.",
        image: include_bytes!("../assets/guide/20-people.jpg"),
    },
    GuideSection {
        title: "Gallery",
        body: "Double-click an image or press Space to open the gallery. Browse with ←/→ or the filmstrip (T), toggle the inspector (I) or hide the controls (F). Drag either divider to resize, or double-click it to reset. Native full screen (⌃⌘F) is independent. Scroll or press +/− to zoom, drag to pan. Double-click to switch between fit (0) and actual pixels (1). Face boxes can be toggled with B or the eye button in the gallery bar; named faces show their name on hover. Click a face box to move or resize it, then Confirm position to re-embed and save the corrected face; right-click a face box to rename its person or move just that face to another or a new person. Press Esc or Space to return to the grid with the current item selected.",
        image: include_bytes!("../assets/guide/04-viewer.jpg"),
    },
    GuideSection {
        title: "3D models (STL, OBJ, 3MF)",
        body: "STL, OBJ and 3MF files get rendered thumbnails. Double-clicking one opens the interactive 3D viewer: drag to rotate, Shift-drag or right-drag to pan, scroll to zoom.",
        image: include_bytes!("../assets/guide/05-3d-viewer.jpg"),
    },
    GuideSection {
        title: "Metadata & EXIF",
        body: "With nothing selected, File summarises the entire folder or unlocked vault, including size, formats and metadata counts. Selecting an item reveals the File, EXIF and Tags icon tabs, with accessible names and descriptive tooltips. Press Esc in the grid to hide the tabs and return to the overview. The File tab shows name, kind, size, added/created/modified dates, location and path (plus AI indicators and, for vault items, Vault); Added is the vault import time or first folder-scan time. Name includes a favourite heart, Location includes map actions, and Path/Vault includes reveal and copy actions. Storage and Other start collapsed, with choices and folder favourites saved in inspector.json; vault favourites use encrypted star records. The EXIF tab shows the decoded metadata (EXIF, PNG text chunks, HEIC EXIF). Section chevrons rotate while height and opacity animate smoothly, with Reduce Motion respected and expanded state exposed to accessibility clients. The Tags tab includes Edit image text & keywords for captions and comma-separated keywords, stored in versioned folder sidecars or grouped encrypted vault concepts. The Tags tab runs local SigLIP 2 tagging (top five labels under Search model tags with scores) and the WD ViT Tagger v3 Danbooru model (rating, character and general tags — useful for Civitai JPGs with no EXIF); vault tags stay in memory and are never cached on disk. Labels are right-aligned and long values wrap across lines instead of being truncated; double-click any row to copy its full value.",
        image: include_bytes!("../assets/guide/06-exif.jpg"),
    },
    GuideSection {
        title: "Location & maps",
        body: "Photos with GPS data (EXIF or XMP) show a pin badge on the thumbnail and a Location row in the File tab. The bottom half of the metadata pane shows an offline mini-map (no network needed) with the coordinates and an 'Open in Maps' button. Click the mini-map for a larger map: drag to pan, scroll to zoom, arrow keys pan.",
        image: include_bytes!("../assets/guide/07-map-overlay.jpg"),
    },
    GuideSection {
        title: "New folders and vaults",
        body: "Use + New (or the File menu) to create a New Vault… (.pvlib encrypted library, ⌘N) or a New Folder… (⇧⌘N). Open (⌘O / Ctrl+O) accepts folders, existing .pvlib vaults and model records. On Windows and Linux, choose Open Folder… or Open Vault or Model Record… first. Right-click an Image Browser folder/vault image card (Shift+F10) for Open, Hide/Unhide, Reveal/Copy, Command… and folder/vault actions. Command… also opens with ⌘C (Ctrl+Shift+P on Linux/Windows) and filters live as you type; use ↑/↓, Enter and Esc. Settings → Show hidden images reveals hidden cards; folder hides use inspector.json and vault hides stay encrypted. Manage folders opens or removes Sources without deleting files from disk.",
        image: include_bytes!("../assets/guide/08-new-menu.jpg"),
    },
    GuideSection {
        title: "Vaults: lock and unlock",
        body: "Vaults appear in the left pane with a lock icon. Vault paths are remembered between launches (paths only — never passwords). Click a locked vault to enter its password. To lock it again, choose Lock above its photos, or press ⌘L to lock every open vault (Ctrl+L on Windows and Linux). Quitting also locks them. The first time you create a vault you choose a password (Argon2id key derivation, XChaCha20-Poly1305 encryption).",
        image: include_bytes!("../assets/guide/09-vault-unlock.jpg"),
    },
    GuideSection {
        title: "Browsing a vault",
        body: "Unlocked vaults show their items with the same badges (AI, location pin, format, 3D, HDR/SDR). Metadata, EXIF, AI detection, GPS and HDR detection are computed from the decrypted data in memory only; thumbnails and images are stored encrypted inside the vault. Use 'Add Photos…' or drag files from Finder onto the grid. Activity → Local tasks shows progress, skipped duplicates and failures. Cancel keeps committed items. Each original is limited to 512 MiB. Vault content never touches the plaintext disk caches.",
        image: include_bytes!("../assets/guide/10-vault-grid.jpg"),
    },
    GuideSection {
        title: "Vault image viewer",
        body: "Vaults use the same gallery controls as folders. The selected item is decrypted and decoded off the UI thread. The filmstrip uses encrypted thumbnails decoded in memory. Drag 3D models to rotate them.",
        image: include_bytes!("../assets/guide/11-vault-viewer.jpg"),
    },
    GuideSection {
        title: "Appearance (light & dark)",
        body: "Switch between the light and dark themes with the moon/sun button at the bottom of the activity rail (under User Guide), or via View → Appearance in the menu bar. In the Gallery the same toggle sits at the right of the Mac gallery title bar. The grid, metadata pane, dialogs and offline maps all adapt to the active theme. The choice applies for the current session.",
        image: include_bytes!("../assets/guide/14-dark-mode.jpg"),
    },
    GuideSection {
        title: "Updates & recovery",
        body: "PrismVault → Check for Updates or Settings → Updates verifies the signed GitHub Release manifest, downloads a core archive (preserving tag models after hash checks) or full archive, verifies checksums and stages a complete replacement beside the installation. Restart & Install exchanges the installation and relaunches; toasts announce availability, readiness, errors and the one-time updated notification. After a confirmed update, Show previous installation reveals the retained backup—quit before restoring it. macOS/Linux may move an older unchanged managed copy to Trash after three tracked launches; Windows backups are manual. Linux/Windows self-update requires a dedicated portable app folder separate from personal files. If upgrading from PrismVault 0.5.0–0.5.2, do not use the old Restart & Install: download the full package and install it once in a separate location, then update shortcuts. The SigLIP vision-pin transition also requires PrismVault 0.5.3 and earlier to install one full archive once before later core updates. Never open the same vault in both versions at once.",
        image: include_bytes!("../assets/guide/26-settings-updates.jpg"),
    },
    GuideSection {
        title: "Menus & About",
        body: "The PrismVault, File, Edit, View (Toggle Sidebar ⌥⌘S, Toggle Metadata Panel ⌥⌘I), Window and Help menus provide the usual macOS commands. PrismVault → Check for Updates… or Settings → Updates checks the signed GitHub Release manifest, stages a complete replacement and offers Restart & Install; see Updates & recovery for backup, migration and portable-folder rules. Help → About PrismVault shows the app icon, version, build hash and author. Help → PrismVault User Guide (⌘?) opens this guide. Packages include LICENSE and THIRD_PARTY_NOTICES.txt for bundled libraries and models.",
        image: include_bytes!("../assets/guide/12-about.jpg"),
    },
];

/// Guide wording that differs in the Store edition. A test keeps it matched.
const STORE_GUIDE_TEXT: &[(&str, &str)] = &[
    ("includes an AI Browser for Civitai plus local People and tags", "includes local People and tags"),
    ("Use ⌘1–⌘6 for Image Browser, AI Browser, People,", "Use ⌘1 and ⌘3–⌘6 for Image Browser, People,"),
    (" The offline Model Library keeps its own model-card size slider.", ""),
    ("accepts folders, existing .pvlib vaults and model records", "accepts folders and existing .pvlib vaults"),
    ("Open Vault or Model Record…", "Open Vault…"),
    ("Image Browser and AI Browser Models/Images/Videos grids use", "Image Browser grids use"),
    (" and the WD ViT Tagger v3 Danbooru model (rating, character and general tags — useful for Civitai JPGs with no EXIF)", ""),
];

/// The Store edition drops the catalogue and self-update sections.
fn guide_sections_for(store: bool) -> Vec<GuideSection> {
    if !store {
        return GUIDE_SECTIONS.to_vec();
    }
    GUIDE_SECTIONS
        .iter()
        .filter(|s| !s.title.starts_with("AI Browser") && s.title != "Updates & recovery")
        .map(|s| {
            let mut body = s.body.to_owned();
            for (from, to) in STORE_GUIDE_TEXT {
                body = body.replace(from, to);
            }
            if let Some(start) = body.find("PrismVault → Check for Updates")
                && let Some(end) = body.find("portable-folder rules.")
            {
                body.replace_range(start..end + "portable-folder rules.".len(), edition::STORE_UPDATES);
            }
            GuideSection { body: body.leak(), ..*s }
        })
        .collect()
}

fn guide_sections() -> &'static [GuideSection] {
    static SECTIONS: std::sync::OnceLock<Vec<GuideSection>> = std::sync::OnceLock::new();
    SECTIONS.get_or_init(|| guide_sections_for(edition::is_store()))
}

/// Lazily decoded screenshots for the User Guide.
fn guide_images() -> &'static [Option<Arc<gpui_kit::RenderImage>>] {
    static IMAGES: std::sync::OnceLock<Vec<Option<Arc<gpui_kit::RenderImage>>>> =
        std::sync::OnceLock::new();
    IMAGES.get_or_init(|| {
        guide_sections()
            .iter()
            .map(|section| decode_image(section.image))
            .collect()
    })
}

/// Compute the displayed position/size of a zoomed image inside a viewer
/// area of `avail_w × avail_h` (returns `None` when at fit zoom).
fn zoomed_image_rect(
    nat_w: f32,
    nat_h: f32,
    avail_w: f32,
    avail_h: f32,
    zoom: f32,
    pan: (f32, f32),
) -> Option<(f32, f32, f32, f32)> {
    if nat_w <= 0.0 || nat_h <= 0.0 || zoom <= 0. || zoom == 1. {
        return None;
    }
    let base = (avail_w / nat_w).min(avail_h / nat_h);
    let dw = nat_w * base * zoom;
    let dh = nat_h * base * zoom;
    let max_x = ((dw - avail_w) / 2.0).max(0.0);
    let max_y = ((dh - avail_h) / 2.0).max(0.0);
    let px = pan.0.clamp(-max_x, max_x);
    let py = pan.1.clamp(-max_y, max_y);
    let left = (avail_w - dw) / 2.0 + px;
    let top = (avail_h - dh) / 2.0 + py;
    Some((left, top, dw, dh))
}

/// One entry in the metadata panel: a group heading, a label/value row, or a
/// status message.
#[derive(Clone)]
enum MetaEntry {
    Heading(String),
    Row(String, String),
    Message(String),
}

/// Convert an EXIF tag name ("ExposureBiasValue", "GPSLatitude") into a
/// readable label ("Exposure Bias Value", "GPS Latitude").
fn humanize_label(label: &str) -> String {
    let chars: Vec<char> = label.chars().collect();
    let mut out = String::with_capacity(label.len() + 4);
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if i > 0 && c.is_uppercase() {
            let prev = chars[i - 1];
            let next = chars.get(i + 1).copied();
            let boundary = prev.is_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_uppercase() && next.is_some_and(|n| n.is_lowercase()));
            if boundary && !out.ends_with(' ') {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// Section an EXIF field belongs to (EXIF tab is grouped by section).
fn exif_group(label: &str) -> &'static str {
    if label.starts_with("GPS") {
        return "GPS";
    }
    match label {
        "Format" | "Dimensions" | "Bit depth" | "Color type" | "PixelXDimension"
        | "PixelYDimension" | "CompositeImage" | "ExifVersion" | "Orientation"
        | "ResolutionUnit" | "XResolution" | "YResolution" | "Software" => "Image",
        "Make" | "Model" | "LensMake" | "LensModel" | "LensSpecification"
        | "LensSerialNumber" | "CameraOwnerName" | "BodySerialNumber" => "Camera & Lens",
        "ApertureValue" | "BrightnessValue" | "ColorSpace" | "ExposureBiasValue"
        | "ExposureMode" | "ExposureProgram" | "ExposureTime" | "FNumber" | "Flash"
        | "FocalLength" | "FocalLengthIn35mmFilm" | "MeteringMode"
        | "PhotographicSensitivity" | "ISOSpeedRatings" | "MaxApertureValue"
        | "SensingMethod" | "SceneType" | "ShutterSpeedValue" | "WhiteBalance"
        | "DigitalZoomRatio" | "SubjectArea" | "SceneCaptureType" | "Contrast"
        | "Saturation" | "Sharpness" | "GainControl" | "CustomRendered"
        | "LightSource" => "Exposure",
        "DateTime" | "DateTimeOriginal" | "DateTimeDigitized" | "OffsetTime"
        | "OffsetTimeOriginal" | "OffsetTimeDigitized" | "SubSecTime"
        | "SubSecTimeOriginal" | "SubSecTimeDigitized" => "Dates & Times",
        "Title" | "Author" | "Description" | "Comment" | "Copyright" => "Text",
        "UserComment" => "Comment",
        _ => "Other",
    }
}

/// EXIF section ordering for the metadata table.
const EXIF_GROUPS: &[&str] = &[
    "Image",
    "Camera & Lens",
    "Exposure",
    "Dates & Times",
    "GPS",
    "Comment",
    "Text",
    "Other",
];

/// EXIF describes orientation by where the first row and column of pixels go.
/// Say how the photo is turned for display instead.
fn describe_orientation(value: String) -> String {
    match value.as_str() {
        "row 0 at top and column 0 at left" => "Normal",
        "row 0 at top and column 0 at right" => "Mirrored",
        "row 0 at bottom and column 0 at right" => "Rotated 180°",
        "row 0 at bottom and column 0 at left" => "Flipped vertically",
        "row 0 at left and column 0 at top" => "Mirrored, rotated 90° left",
        "row 0 at right and column 0 at top" => "Rotated 90° right",
        "row 0 at right and column 0 at bottom" => "Mirrored, rotated 90° right",
        "row 0 at left and column 0 at bottom" => "Rotated 90° left",
        _ => return value,
    }
    .to_string()
}

/// Turn raw EXIF/metadata lines ("Label: Value") into grouped, humanised
/// entries. Message-only results (errors / "no metadata") become a single
/// `Message` entry.
fn exif_entries(lines: Vec<String>, has_location: bool) -> Vec<MetaEntry> {
    let paired: Vec<(String, String)> = lines
        .iter()
        .filter_map(|line| line.split_once(": "))
        .map(|(l, v)| (l.to_string(), v.to_string()))
        .collect();
    if paired.is_empty() {
        let raw = lines.first().cloned().unwrap_or_default();
        if raw.is_empty()
            || raw.contains("No Exif data found")
            || raw.starts_with("No image metadata")
        {
            let msg = if has_location {
                "No EXIF metadata — location is shown in the File tab."
            } else {
                "This file has no EXIF metadata."
            };
            return vec![MetaEntry::Message(msg.to_string())];
        }
        return vec![MetaEntry::Message(raw)];
    }

    let mut groups: Vec<(&'static str, Vec<(String, String)>)> = Vec::new();
    for (label, value) in paired {
        let group = exif_group(&label);
        let human = humanize_label(&label);
        let value = if label == "Orientation" { describe_orientation(value) } else { value };
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, rows)) => rows.push((human, value)),
            None => groups.push((group, vec![(human, value)])),
        }
    }
    let mut entries = Vec::new();
    for name in EXIF_GROUPS {
        if let Some((_, mut rows)) = groups.iter().find(|(g, _)| g == name).cloned() {
            rows.sort_by_key(|row| row.0.to_lowercase());
            entries.push(MetaEntry::Heading((*name).to_string()));
            for (label, value) in rows {
                entries.push(MetaEntry::Row(label, value));
            }
        }
    }
    entries
}

/// Pick a "nice" scale-bar length for a map view: returns the label
/// ("100 km") and the bar width in logical pixels.
fn map_scale_bar(span_deg: f32, map_h_px: f32, map_w_px: f32) -> (String, f32) {
    let km_per_px = (span_deg / map_h_px.max(1.0)) * 111.32;
    let target = km_per_px * map_w_px * 0.32;
    let mut nice = 1.0_f32;
    for cand in [
        1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0,
    ] {
        if cand <= target {
            nice = cand;
        }
    }
    let px_w = (nice / km_per_px).clamp(18.0, map_w_px * 0.5);
    (format!("{nice:.0} km"), px_w)
}

/// Scale-bar pill drawn over a map (adaptive light/dark colours).
fn map_scale_overlay(
    span_deg: f32,
    map_h_px: f32,
    map_w_px: f32,
    dark: bool,
) -> gpui_kit::AnyElement {
    let (label, px_w) = map_scale_bar(span_deg, map_h_px, map_w_px);
    let fg = if dark {
        gpui_kit::hsla(0., 0., 1., 1.)
    } else {
        gpui_kit::hsla(0., 0., 0.05, 1.)
    };
    let bg = if dark {
        gpui_kit::rgba(0x1e293bd9)
    } else {
        gpui_kit::rgba(0xffffffd9)
    };
    div()
        .absolute()
        .bottom(px(6.))
        .left(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(4.))
        .py(px(2.))
        .rounded(px(3.))
        .bg(bg)
        .child(
            div()
                .w(px(px_w))
                .h(px(7.))
                .border_l_1()
                .border_r_1()
                .border_b_1()
                .border_color(fg),
        )
        .child(div().text_xs().text_color(fg).child(label))
        .into_any_element()
}

/// Small "N ↑" north indicator pill drawn over a map.
fn map_north_overlay(dark: bool) -> gpui_kit::AnyElement {
    let fg = if dark {
        gpui_kit::hsla(0., 0., 1., 1.)
    } else {
        gpui_kit::hsla(0., 0., 0.05, 1.)
    };
    let bg = if dark {
        gpui_kit::rgba(0x1e293bd9)
    } else {
        gpui_kit::rgba(0xffffffd9)
    };
    div()
        .absolute()
        .top(px(6.))
        .right(px(6.))
        .px(px(4.))
        .py(px(2.))
        .rounded(px(3.))
        .bg(bg)
        .text_xs()
        .text_color(fg)
        .child("N ↑")
        .into_any_element()
}

/// Human-readable size (bytes -> B/KB/MB/GB).
fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{} B", bytes)
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else {
        format!("{:.2} GB", b / (KB * KB * KB))
    }
}

/// Format a SystemTime as `YYYY-MM-DD HH:MM:SS UTC`, or with `H:MM:SS AM/PM`.
fn format_time(t: std::time::SystemTime, clock_24h: bool) -> String {
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if mo <= 2 { y + 1 } else { y };
    let clock = clock::format_clock(h as usize, m as u32, s as u32, clock_24h);
    format!("{year:04}-{mo:02}-{d:02} {clock} UTC")
}

/// Shorten a caption without discarding its ending (often the extension).
pub(crate) fn middle_ellipsis(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_owned();
    }
    if max_chars < 3 {
        return value.chars().take(max_chars).collect();
    }
    let left = (max_chars - 1).div_ceil(2);
    let right = (max_chars - 1) / 2;
    let start: String = value.chars().take(left).collect();
    let end: String = value.chars().skip(count - right).collect();
    format!("{start}…{end}")
}

type Badge = (&'static str, gpui_kit::Rgba);
type DynamicRangeBadges = (Option<Badge>, Option<Badge>);

/// Map a file extension to a short type badge (label, colour).
fn ext_badge(ext: &str, show_formats: bool) -> Option<Badge> {
    // Palette chosen so white badge text meets WCAG AA (≥ 4.5:1) contrast.
    Some(match ext {
        "gif" => ("GIF", rgb(0x15803D)),
        "stl" | "obj" | "3mf" => ("3D", rgb(0x0E7490)),
        _ if !show_formats => return None,
        "jpg" | "jpeg" => ("JPG", rgb(0xC2410C)),
        "png" => ("PNG", rgb(0x1D4ED8)),
        "webp" => ("WEBP", rgb(0x0F766E)),
        "heic" | "heif" => ("HEIC", rgb(0xA16207)),
        "avif" => ("AVIF", rgb(0xBE185D)),
        "bmp" => ("BMP", rgb(0x6D28D9)),
        "tif" | "tiff" => ("TIFF", rgb(0x475569)),
        _ => return None,
    })
}

/// Map an HDR detection result to a badge, honoring the format-badge preference.
/// `None` means no badge; `Some(false)` is a detected SDR image.
fn hdr_badge_style(detection: Option<bool>, show_formats: bool) -> Option<Badge> {
    if !show_formats {
        return None;
    }
    match detection {
        Some(true) => Some(("HDR", rgb(0x7E22CE))),
        Some(false) => Some(("SDR", rgb(0x475569))),
        None => None,
    }
}

/// Split dynamic-range badges by corner: SDR belongs top-left, HDR top-right.
fn dynamic_range_badges(
    detection: Option<bool>,
    show_formats: bool,
    cell: f32,
) -> DynamicRangeBadges {
    if !show_hdr_badge(cell) {
        return (None, None);
    }
    match hdr_badge_style(detection, show_formats) {
        Some(("SDR", color)) => (Some(("SDR", color)), None),
        Some(("HDR", color)) => (None, Some(("HDR", color))),
        _ => (None, None),
    }
}

fn compact_card(cell: f32) -> bool {
    cell < 100.
}

fn show_format_badge(cell: f32, is_gif: bool, is_3d: bool) -> bool {
    !compact_card(cell) || is_gif || is_3d
}

fn show_hdr_badge(cell: f32) -> bool {
    !compact_card(cell)
}

fn ai_indicator(flag: Option<bool>) -> &'static str {
    match flag {
        Some(true) => "Detected",
        Some(false) => "None detected",
        None => "Not yet available",
    }
}

#[test]
fn grid_badge_defaults() {
    assert!(ext_badge("jpg", false).is_none());
    assert_eq!(ext_badge("jpg", true).unwrap().0, "JPG");
    for ext in ["gif", "stl", "obj", "3mf"] {
        assert!(ext_badge(ext, false).is_some());
    }
    assert!(ext_badge("ply", true).is_none());
    assert!(ext_badge("unknown", true).is_none());
    assert_ne!(ai_indicator(None), ai_indicator(Some(false)));
}

#[test]
fn hdr_badge_defaults() {
    assert_eq!(hdr_badge_style(Some(true), true).unwrap().0, "HDR");
    assert_eq!(hdr_badge_style(Some(false), true).unwrap().0, "SDR");
    assert!(hdr_badge_style(None, true).is_none());
    assert!(hdr_badge_style(Some(true), false).is_none());

    let (sdr, hdr) = dynamic_range_badges(Some(false), true, 120.);
    assert_eq!(sdr.unwrap().0, "SDR");
    assert!(hdr.is_none());
    let (sdr, hdr) = dynamic_range_badges(Some(true), true, 120.);
    assert!(sdr.is_none());
    assert_eq!(hdr.unwrap().0, "HDR");
    assert_eq!(dynamic_range_badges(Some(false), true, 80.), (None, None));
    assert_eq!(dynamic_range_badges(Some(false), false, 120.), (None, None));
}

#[test]
fn compact_cards_keep_only_meaningful_format_badges() {
    assert!(!show_format_badge(80., false, false));
    assert!(show_format_badge(80., true, false));
    assert!(show_format_badge(80., false, true));
    assert!(show_format_badge(120., false, false));
    assert!(!show_hdr_badge(80.));
    assert!(show_hdr_badge(120.));
}

#[test]
fn middle_ellipsis_preserves_both_ends() {
    assert_eq!(middle_ellipsis("short.jpg", 32), "short.jpg");
    assert_eq!(middle_ellipsis("abcdefghij", 6), "abc…ij");
    assert_eq!(middle_ellipsis("abcdefghij", 5), "ab…ij");
    assert_eq!(middle_ellipsis("abcdefghij", 3), "a…j");
    assert_eq!(middle_ellipsis("abcdef", 0), "");
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceFilter {
    All,
    Favorites,
    Hidden,
    Date(dates::DateCategory),
}

/// Grid ordering key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Date,
    Name,
    Size,
    Type,
}

impl SortKey {
    const ALL: [SortKey; 4] = [SortKey::Date, SortKey::Name, SortKey::Size, SortKey::Type];

    fn label(self) -> &'static str {
        match self {
            SortKey::Date => "Date",
            SortKey::Name => "Name",
            SortKey::Size => "Size",
            SortKey::Type => "File type",
        }
    }

    /// The natural default direction for each key.
    fn default_asc(self) -> bool {
        match self {
            SortKey::Name | SortKey::Type => true,
            SortKey::Date | SortKey::Size => false,
        }
    }
}

struct StartupTile {
    cached: media::cache::StartupThumbnail,
    image: Arc<gpui_kit::RenderImage>,
}

struct FolderStartupPreview {
    tiles: Vec<StartupTile>,
    hidden_paths: BTreeSet<String>,
}

fn folder_startup_preview(
    executor: &gpui_kit::BackgroundExecutor,
    folder: PathBuf,
    hidden_paths: BTreeSet<String>,
) -> gpui_kit::Task<FolderStartupPreview> {
    executor.spawn(async move {
        let tiles = media::cache::startup_thumbnails(&folder, |path| {
            !hidden_paths.is_empty()
                && inspector_preferences::path_set_contains(&hidden_paths, path)
        }).into_iter().filter_map(|cached| {
            // Decode off the UI thread so the first frame carrying content
            // doesn't need another asset-load roundtrip.
            let rgba = media::thumb::decode_cached_thumbnail(&cached.thumbnail)?;
            let (width, height) = rgba.dimensions();
            let image = render_image_from_rgba(width, height, rgba.into_raw())?;
            Some(StartupTile { cached, image })
        }).collect();
        FolderStartupPreview { tiles, hidden_paths }
    })
}

#[derive(Clone)]
struct MediaWorkItem {
    file: media::scan::MediaFile,
    ai: Option<bool>,
    thumbnail: Option<PathBuf>,
    location: Option<Option<media::geo::GeoPoint>>,
    hdr: Option<Option<bool>>,
}

impl MediaWorkItem {
    fn new(file: media::scan::MediaFile) -> Self {
        let thumbnail = media::cache::scanned_thumb_path(&file);
        Self::with_thumbnail(file, thumbnail)
    }

    fn with_thumbnail(file: media::scan::MediaFile, thumbnail: Option<PathBuf>) -> Self {
        let ai = media::cache::load_ai_flag(&file.path);
        let location = media::cache::load_location(&file.path);
        let hdr = if file.is_heic() { media::cache::load_hdr(&file) } else { Some(None) };
        Self { file, ai, thumbnail, location, hdr }
    }

    fn needs_metadata(&self) -> bool {
        self.ai.is_none() || self.location.is_none() || self.hdr.is_none()
    }
}

type ProcessedMedia = (
    PathBuf,
    bool,
    Option<PathBuf>,
    Option<media::geo::GeoPoint>,
    Option<bool>,
);

/// Process one chunk of media files on a background worker: AI flag, thumbnail,
/// location, and HDR detection. Only HEIC/HEIF files are opened for HDR parsing.
fn process_chunk(
    files: Vec<MediaWorkItem>,
    metadata_run: Option<Arc<activity::StageRunGuard>>,
    thumbnail_run: Option<Arc<activity::StageRunGuard>>,
) -> Vec<ProcessedMedia> {
    let mut out = Vec::with_capacity(files.len());
    for item in files {
        let needs_metadata = item.needs_metadata();
        let needs_thumbnail = item.thumbnail.is_none();
        let MediaWorkItem { file, ai, thumbnail, location, hdr } = item;
        if needs_metadata
            && let Some(run) = &metadata_run
        {
            run.start(1);
        }
        if needs_thumbnail
            && let Some(run) = &thumbnail_run
        {
            run.start(1);
        }
        let path = &file.path;
        let is_ai = ai.unwrap_or_else(|| {
            let flag = media::metadata::is_ai_generated(path);
            media::cache::save_ai_flag(path, flag);
            flag
        });
        let thumb = thumbnail.or_else(|| {
            let jpeg = media::thumb::make_thumb(path)?;
            media::cache::save_thumb(path, &jpeg);
            media::cache::thumb_path(path)
        });
        if needs_thumbnail
            && let Some(run) = &thumbnail_run
        {
            if thumb.is_some() {
                run.complete(1);
            } else {
                run.fail(1, Some(format!("No thumbnail available for {}", path.display())));
            }
        }
        let location = location.unwrap_or_else(|| {
            let location = media::geo::location(path);
            media::cache::save_location(path, location);
            location
        });
        let hdr = match hdr {
            Some(cached) => Ok(cached),
            None => media::hdr::detect_heic_hdr(path).map(|info| {
                let result = info.map(|info| info.is_hdr);
                media::cache::save_hdr(&file, result);
                result
            }),
        };
        if needs_metadata
            && let Some(run) = &metadata_run
        {
            match &hdr {
                Ok(_) => run.complete(1),
                Err(error) => run.fail(1, Some(format!("Could not read HDR metadata for {}: {error}", path.display()))),
            }
        }
        out.push((file.path, is_ai, thumb, location, hdr.unwrap_or(None)));
    }
    out
}

/// A location pin glyph drawn with boxes (the bundle has no map-pin icon):
/// a ring with a dot and a short stem.
fn pin_icon(color: gpui_kit::Hsla) -> gpui_kit::AnyElement {
    svg_icon(ICON_MAP_PIN, 12.0, color)
}

/// Small dark pill with a white location pin, shown bottom-left of a
/// thumbnail when the image carries GPS coordinates. When `expanded` is
/// `Some`, it also shows the coordinate text (hover tooltip).
fn pin_badge(label_h: f32, expanded: Option<String>) -> gpui_kit::AnyElement {
    div()
        .absolute()
        .bottom(px(label_h + 4.))
        .left(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(2.))
        .rounded(px(3.))
        .bg(gpui_kit::rgba(0x000000b8))
        .px(px(3.))
        .py(px(2.))
        .child(pin_icon(gpui_kit::hsla(0., 0., 1., 1.)))
        .children(expanded.map(|text| {
            div()
                .text_xs()
                .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                .child(text)
                .into_any_element()
        }))
        .into_any_element()
}

/// Floating pill at the bottom of the grid showing the hovered card's full name.
fn hover_name_pill(name: String) -> gpui_kit::AnyElement {
    div()
        .absolute()
        .bottom(px(8.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .px_2()
                .py(px(3.))
                .rounded(px(4.))
                .bg(gpui_kit::rgba(0x000000d0))
                .max_w(px(720.))
                .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                .text_xs()
                .whitespace_normal()
                .text_center()
                .child(name),
        )
        .into_any_element()
}

/// Key used to track which pin badge is currently hovered.
fn pin_hover_key_folder(path: &Path) -> String {
    format!("f:{}", path.display())
}

fn pin_hover_key_vault(vault: usize, index: usize) -> String {
    format!("v:{vault}:{index}")
}

/// Padlock icon: closed for locked vaults, open for unlocked ones.
fn lock_icon(open: bool, color: gpui_kit::Hsla) -> gpui_kit::AnyElement {
    svg_icon(
        if open { ICON_LOCK_OPEN } else { ICON_LOCK_CLOSED },
        14.0,
        color,
    )
}

/// Item metadata for the vault grid.
fn vault_items(library: &vault::Library) -> Vec<VaultItem> {
    library
        .entries()
        .iter()
        .map(|entry| VaultItem {
            id: entry.id,
            name: entry.name.clone(),
            folded: entry.name.to_lowercase(),
            size: entry.blob_len,
            mtime: entry.original_mtime,
            added_at: entry.added_at,
            starred: entry.starred,
            hidden: entry.concepts.iter().any(|concept| concept == command_palette::HIDDEN_CONCEPT),
        })
        .collect()
}

/// Build a GPUI `RenderImage` from an RGBA pixel buffer.
///
/// GPUI's `RenderImage` stores pixels in **BGRA** byte order, so red and blue
/// must be swapped before handing RGBA data to it.
fn render_image_from_rgba(
    width: u32,
    height: u32,
    mut rgba: Vec<u8>,
) -> Option<Arc<gpui_kit::RenderImage>> {
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(width, height, rgba)?;
    Some(Arc::new(gpui_kit::RenderImage::new(vec![image::Frame::new(
        buf,
    )])))
}

/// Decode image bytes into an in-memory GPUI image.
fn decode_image(bytes: &[u8]) -> Option<Arc<gpui_kit::RenderImage>> {
    let decoded = media::thumb::decode_oriented(bytes)?.into_rgba8();
    let (width, height) = (decoded.width(), decoded.height());
    render_image_from_rgba(width, height, decoded.into_raw())
}

/// Decoded PNG rendering of `assets/icon.svg` (GPUI's `svg()` element only
/// paints a single-colour alpha mask, so the full-colour icon is shown from a
/// PNG generated from the SVG).
fn about_icon() -> Option<Arc<gpui_kit::RenderImage>> {
    static ICON: std::sync::OnceLock<Option<Arc<gpui_kit::RenderImage>>> =
        std::sync::OnceLock::new();
    ICON.get_or_init(|| decode_image(include_bytes!("../assets/icon-256.png")))
        .clone()
}

/// One item in an unlocked vault (metadata for the grid).
#[derive(Clone)]
struct VaultItem {
    id: vault::ItemId,
    name: String,
    folded: String,
    size: u64,
    mtime: u64,
    added_at: u64,
    starred: bool,
    hidden: bool,
}

/// An unlocked vault and its in-session (memory-only) caches.
struct VaultSession {
    library: vault::Library,
    import: Option<vault_import::Batch>,
    reader: Arc<vault::LibraryReader>,
    items: VaultView,
    search: Entity<InputState>,
    overview: overview::Overview,
    /// Decoded thumbnails by item id (memory only — never written to disk).
    thumbs: HashMap<vault::ItemId, Arc<gpui_kit::RenderImage>>,
    /// Cached AI-generated flag per item id.
    ai_flags: HashMap<vault::ItemId, bool>,
    /// Cached HDR detection per item id. `None` means no badge (memory only).
    hdr_flags: HashMap<vault::ItemId, Option<bool>>,
    /// Cached GPS location per item id (memory only — never written to disk).
    locations: HashMap<vault::ItemId, Option<media::geo::GeoPoint>>,
    /// Cached EXIF lines for the selected item.
    meta: Option<(vault::ItemId, Vec<String>)>,
    dimensions: Option<(u32, u32)>,
    /// Encrypted face bundles loaded from the vault into memory while unlocked.
    vault_faces: faces::vault::VaultFaceIndex,
    vault_faces_loaded: bool,
}

/// A vault in the left pane: known by path, unlocked or locked.
struct VaultSlot {
    path: PathBuf,
    name: String,
    session: Option<VaultSession>,
}

/// What the vault password modal is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum VaultPromptMode {
    Create,
    Unlock,
}

/// Modal state for the vault password prompt.
struct VaultPrompt {
    request: Option<gpui_kit::EntityId>,
    path: PathBuf,
    mode: VaultPromptMode,
    error: Option<String>,
}

/// One-time rename migration: move the persisted vault list, display
/// preferences and the disk caches from the previous `AssetVault` directories to
/// `assetvault` when the new locations don't exist yet.
fn migrate_legacy_dirs() {
    for base in [dirs::config_dir(), dirs::cache_dir()].into_iter().flatten() {
        let new = base.join("assetvault");
        if new.exists() {
            continue;
        }
        let old = base.join("AssetVault");
        if old.is_dir() {
            let _ = std::fs::rename(&old, &new);
        }
    }
}

/// Path of the persisted vault list (paths only — never passwords).
fn vault_list_file() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("assetvault")
        .join("vaults.json")
}

/// Restore locked vault shortcuts without touching the storage that holds them.
/// An offline volume must not hold up the browser or silently lose its shortcut.
fn load_vault_paths() -> Vec<PathBuf> {
    let Ok(data) = std::fs::read_to_string(vault_list_file()) else {
        return Vec::new();
    };
    decode_vault_paths(&data)
}

fn decode_vault_paths(data: &str) -> Vec<PathBuf> {
    serde_json::from_str::<Vec<String>>(data)
        .unwrap_or_default()
        .iter()
        .filter_map(|path| fsutil::decode_path(path))
        .filter(|path| !path.as_os_str().is_empty())
        .collect()
}

/// Persist the vault paths (paths only).
fn save_vault_paths(slots: &[VaultSlot]) {
    let paths = slots.iter().map(|slot| slot.path.as_path());
    if let Err(error) = write_vault_paths(&vault_list_file(), paths) {
        eprintln!("Cannot save the vault list: {error}");
    }
    #[cfg(target_os = "macos")]
    vault_access::remember(slots.iter().map(|slot| slot.path.as_path()));
}

/// Replace the list in one step so an interrupted save keeps the old shortcuts.
fn write_vault_paths<'a>(
    file: &Path,
    paths: impl Iterator<Item = &'a Path>,
) -> std::io::Result<()> {
    let parent = file.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(parent)?;
    let paths: Vec<String> = paths.map(fsutil::encode_path).collect();
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, &paths)?;
    tmp.persist(file)?;
    Ok(())
}

#[cfg(test)]
#[test]
fn saved_vault_shortcuts_survive_unavailable_storage() {
    let temp = tempfile::tempdir().unwrap();
    let list = temp.path().join("config/vaults.json");
    let offline = temp.path().join("offline.pvlib");
    assert!(!offline.exists());
    let paths = [offline.clone(), PathBuf::new()];
    write_vault_paths(&list, paths.iter().map(PathBuf::as_path)).unwrap();
    let data = std::fs::read_to_string(&list).unwrap();
    assert_eq!(decode_vault_paths(&data), vec![offline.clone()]);
    // Ordinary paths stay plain text, compatible with earlier releases.
    assert_eq!(
        serde_json::from_str::<Vec<PathBuf>>(&data).unwrap()[0],
        offline
    );
    assert!(decode_vault_paths("invalid").is_empty());
}

/// Display name for a vault path.
fn vault_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Vault")
        .to_string()
}

/// Interactive 3D model shown in the viewer (STL/OBJ/3MF).
/// State of the enlarged map overlay (opened by clicking the mini-map).
struct MapOverlay {
    view: media::map::MapView,
    point: media::geo::GeoPoint,
    last_pos: Option<(f32, f32)>,
}

struct ModelView {
    path: PathBuf,
    /// When the model belongs to a vault item: (vault slot index, item id).
    vault_item: Option<(usize, vault::ItemId)>,
    renderer: media::render3d::Renderer,
    image: Arc<gpui_kit::RenderImage>,
    /// Last mouse position while dragging.
    last_pos: Option<(f32, f32)>,
}

/// Render the current camera view to an in-memory image for GPUI.
fn render_frame_image(
    renderer: &media::render3d::Renderer,
) -> Option<Arc<gpui_kit::RenderImage>> {
    let frame = renderer.render()?;
    render_image_from_rgba(frame.width, frame.height, frame.pixels)
}

struct LaunchFolder {
    path: Option<PathBuf>,
    display: DisplayOptions,
    inspector_preferences: inspector_preferences::InspectorPreferences,
    preview: Option<gpui_kit::Task<FolderStartupPreview>>,
}

impl LaunchFolder {
    fn prepare(cx: &App) -> Self {
        migrate_legacy_dirs();
        let path = dirs::picture_dir().filter(|path| !path.as_os_str().is_empty());
        // In the sandbox this is a link to the real Pictures folder.
        #[cfg(target_os = "macos")]
        let path = path.map(|path| match vault_access::sandboxed() {
            true => path.canonicalize().unwrap_or(path),
            false => path,
        });
        let display = DisplayOptions::load();
        let inspector_preferences = inspector_preferences::InspectorPreferences::load();
        // Start the bounded cache lookup before initializing components or
        // opening a window. It need not wait for the full scan to get queued.
        let preview = path.as_ref().filter(|_| !display.show_hidden).map(|path| {
            folder_startup_preview(
                cx.background_executor(), path.clone(), inspector_preferences.hidden_paths.clone(),
            )
        });
        Self { path, display, inspector_preferences, preview }
    }
}

impl PhotosApp {
    fn new(window: &mut Window, cx: &mut Context<Self>, launch: LaunchFolder) -> Self {
        let LaunchFolder { path, display, inspector_preferences, preview } = launch;
        let size_slider = cx.new(|_| {
            SliderState::new().min(MIN_SIZE).max(MAX_SIZE).step(1.).default_value(display.size)
        });
        cx.subscribe(&size_slider, |app: &mut Self, _, event: &SliderEvent, cx| {
            match event {
                SliderEvent::Change(value) => app.resize_grid(value.start(), cx),
                SliderEvent::Release(_) => app.display.save(),
            }
        }).detach();
        let video_slider = cx.new(|_| {
            SliderState::new().min(0.).max(1.).step(0.05).default_value(0.)
        });
        cx.subscribe(&video_slider, |app: &mut Self, _, event: &SliderEvent, cx| {
            let Some(video) = app.video_player.as_mut() else { return; };
            match event {
                SliderEvent::Change(value) => {
                    video.dragging = true;
                    video.time = value.start() as f64;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    let target = value.start() as f64;
                    video.dragging = false;
                    video.time = target;
                    video.seek(target);
                    cx.notify();
                }
            }
        }).detach();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search images…")
        });
        let vault_password = cx.new(|cx| {
            InputState::new(window, cx).masked(true).placeholder("Password")
        });
        let vault_confirm = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder("Confirm password")
        });
        cx.subscribe(&search_input, |this: &mut Self, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let query = this.search_input.read(cx).value().trim().to_lowercase();
                if query != this.search_query {
                    this.search_query = query;
                    this.apply_filter();
                    this.scroll_handle
                        .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                    cx.notify();
                }
            }
        })
        .detach();
        // Pressing Enter in either vault password field submits the prompt.
        for input in [&vault_password, &vault_confirm] {
            cx.subscribe_in(
                input,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) && this.vault_prompt.is_some()
                    {
                        this.submit_vault_prompt(window, cx);
                    }
                },
            )
            .detach();
        }
        let command_palette = command_palette::CommandPaletteState::new(window, cx);
        cx.subscribe(&command_palette.input, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.command_palette.selected = 0;
                this.command_palette.error = None;
                cx.notify();
            }
        })
        .detach();
        // Default to the user's Pictures folder so the panel has content on launch.
        let folders: Vec<_> = path.into_iter().collect();
        let people = people::PeopleState::new(window, cx);
        cx.subscribe(&people.rename_input, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.save_people_rename(cx);
            }
        })
        .detach();
        let source_trees = source_tree::SOURCE_SECTIONS
            .into_iter()
            .map(|title| {
                (
                    title.to_string(),
                    cx.new(|cx| gpui_kit::component::tree::TreeState::new(cx)),
                )
            })
            .collect();
        let source_section_focus = source_tree::SOURCE_SECTIONS
            .into_iter()
            .map(|title| (title.to_string(), cx.focus_handle()))
            .collect();
        let mut app = Self {
            focus_handle: cx.focus_handle(),
            scroll_handle: VirtualListScrollHandle::new(),
            meta_scroll_handle: VirtualListScrollHandle::new(),
            settings_scroll_handle: VirtualListScrollHandle::new(),
            inspector_preferences,
            image_text_edit: None,
            command_palette,
            inspector_auto_opened: false,
            #[cfg(target_os = "macos")]
            navigation_glass: None,
            #[cfg(target_os = "macos")]
            glass_window_active: Rc::new(Cell::new(false)),
            #[cfg(target_os = "macos")]
            glass_root_active: Cell::new(false),
            #[cfg(target_os = "macos")]
            glass_pending_active: false,
            #[cfg(target_os = "macos")]
            navigation_glass_error: None,
            #[cfg(target_os = "macos")]
            activity_symbols: HashMap::new(),
            current_folder: (!folders.is_empty()).then_some(0),
            folders,
            files: Rc::new(Vec::new()),
            row_sizes: Rc::new(Vec::new()),
            gallery: Default::default(),
            viewer: None,
            viewer_focus: cx.focus_handle(),
            meta_tab: 0,
            selected: None,
            search_input,
            search_query: String::new(),
            all_files: Vec::new(),
            sort_key: SortKey::Name,
            sort_asc: true,
            source_filter: SourceFilter::All,
            date_generation: 0,
            dates_loading: false,
            capture_dates: HashMap::new(),
            insights: insights::State::default(),
            source_trees,
            source_section_focus,
            source_count_transition: Default::default(),
            source_scroll_handle: Default::default(),
            source_selection: source_tree::filter_tree_id(SourceFilter::All),
            source_section_targets: HashMap::new(),
            pending_source_removals: Vec::new(),
            source_removal_generations: HashMap::new(),
            source_animation_generation: 0,
            ai_cache: HashMap::new(),
            hdr_cache: HashMap::new(),
            location_cache: HashMap::new(),
            added_cache: HashMap::new(),
            map_cache: None,
            hovered_pin: None,
            map_overlay: None,
            map_overlay_cache: None,
            about_open: false,
            settings_open: false,
            settings_ai: false,
            guide_open: false,
            scanning: false,
            scan_generation: 0,
            processing: false,
            progress_visible: false,
            process_done: 0,
            folder_overview: overview::Overview::default(),
            process_total: 0,
            process_generation: 0,
            folder_watch: None,
            media_metadata_run: None,
            thumbnail_run: None,
            thumb_ready: HashMap::new(),
            startup_preview: None,
            startup_images: HashMap::new(),
            preview_pending: HashSet::new(),
            model_view: None,
            vaults: load_vault_paths()
                .into_iter()
                .map(|path| VaultSlot {
                    name: vault_name(&path),
                    path,
                    session: None,
                })
                .collect(),
            current_vault: None,
            vault_prompt: None,
            drop_hover: false,
            selected_vault_item: None,
            vault_focus_pending: false,
            vault_viewer: None,
            vault_view_image: None,
            vault_view_error: None,
            vault_password,
            vault_confirm,
            meta_cache: None,
            meta_created: None,
            meta_dimensions: None,
            grid_cols: 6,
            grid_cell: display.size,
            display,
            size_slider,
            reveal_selection: false,
            hovered_name: None,
            guide_section: 0,
            img_zoom: 1.0,
            img_pan: (0.0, 0.0),
            img_drag: None,
            active_section: ai_browser::Section::Images,
            ai_browser: ai_browser::AiBrowserState::new(window, cx, display.model_size),
            activity: Default::default(),
            model_record: None,
            archive_review: None,
            video_player: None,
            video_slider,
            people,
            property_face_crops: HashMap::new(),
            property_face_pending: HashSet::new(),
            property_face_generation: 0,
            tags: Default::default(),
            update: Default::default(),
            face_edit: None,
            pending_people_rename: None,
        };
        if app.current_folder.is_some() {
            app.load_folder_with_preview(preview, cx);
        }
        app.rebuild_source_tree(cx);
        app.sync_dock_badge();
        app
    }

    /// Open the full-screen viewer on the image at `index` in the current folder.
    fn open_viewer(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.gallery.start_item();
        self.face_edit = None;
        self.gallery.reassign = None;
        self.viewer = Some(index);
        self.selected = Some(index);
        self.meta_cache = None;
        self.hovered_name = None;
        self.reset_image_view();
        self.ensure_preview(cx);
        self.ensure_model_view(cx);
        self.viewer_focus.focus(window, cx);
        cx.notify();
    }

    /// Reset image zoom/pan (fit to window).
    fn reset_image_view(&mut self) {
        self.gallery.actual_pixels = false;
        self.img_zoom = 1.0;
        self.img_pan = (0.0, 0.0);
        self.img_drag = None;
    }

    /// Wheel zoom relative to Fit, allowing 1:1 even for small images.
    fn zoom_image(&mut self, delta: f32) {
        // Wheel up (negative delta) zooms in.
        let factor = (-delta * 0.002).exp();
        let Some(native) = self.gallery.native_zoom else { return };
        self.gallery.actual_pixels = false;
        self.img_zoom = (self.img_zoom * factor).clamp(native.min(1.), native.max(8.));
        if self.img_zoom <= 1. {
            self.img_pan = (0., 0.);
        }
    }

    /// Pan the zoomed image viewer (viewer-space pixels).
    fn pan_image(&mut self, dx: f32, dy: f32) {
        if self.img_zoom <= 1.001 {
            return;
        }
        self.img_pan.0 += dx;
        self.img_pan.1 += dy;
    }

    /// Ensure a viewer preview exists for the viewed image when its format
    /// isn't natively decodable (HEIC/HEIF/AVIF) — generated asynchronously
    /// with `sips` and cached.
    fn ensure_preview(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.viewer else { return };
        let Some(file) = self.files.get(idx) else { return };
        let path = file.path.clone();
        if !media::thumb::needs_preview(&path) {
            return;
        }
        if media::cache::preview_path(&path).is_some() {
            return;
        }
        if !self.preview_pending.insert(path.clone()) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let p = path.clone();
            let bytes = cx
                .background_executor()
                .spawn(async move { media::thumb::make_preview(&p) })
                .await;
            this.update(cx, |app, cx| {
                app.preview_pending.remove(&path);
                if let Some(b) = bytes {
                    media::cache::save_preview(&path, &b);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close_viewer(&mut self, cx: &mut Context<Self>) {
        if self.gallery_open() {
            self.reveal_selection = true;
            self.gallery = Default::default();
        }
        self.viewer = None;
        self.model_view = None;
        self.reset_image_view();
        self.vault_viewer = None;
        self.vault_view_image = None;
        self.vault_view_error = None;
        self.map_overlay = None;
        self.map_overlay_cache = None;
        self.about_open = false;
        self.guide_open = false;
        cx.notify();
    }

    /// Close the About dialog.
    fn close_about(&mut self, cx: &mut Context<Self>) {
        self.about_open = false;
        cx.notify();
    }

    /// Close the User Guide dialog.
    fn close_guide(&mut self, cx: &mut Context<Self>) {
        self.guide_open = false;
        cx.notify();
    }

    /// The in-app User Guide: a scrollable dialog with sections, text and
    /// embedded screenshots.
    fn render_user_guide(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if !self.guide_open {
            return None;
        }
        let images = guide_images();
        let count = guide_sections().len();
        let current = self.guide_section.min(count.saturating_sub(1));
        let section = &guide_sections()[current];

        // Left: table of contents.
        let nav: Vec<gpui_kit::AnyElement> = guide_sections()
            .iter()
            .enumerate()
            .map(|(ix, s)| {
                let active = ix == current;
                div()
                    .id(("guide-nav", ix))
                    .w_full()
                    .px_2()
                    .py(px(5.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .bg(if active {
                        cx.theme().secondary
                    } else {
                        cx.theme().transparent
                    })
                    .hover(|style| style.bg(cx.theme().secondary))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if active {
                                gpui_kit::FontWeight::BOLD
                            } else {
                                gpui_kit::FontWeight::NORMAL
                            })
                            .text_color(cx.theme().foreground)
                            .child(s.title),
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.guide_section = ix;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        // Right: current section (title, body, screenshot).
        let mut content = v_flex()
            .w_full()
            .gap_3()
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(cx.theme().foreground)
                    .child(section.title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().secondary_foreground)
                    .child(section.body),
            );
        if let Some(image) = images.get(current).and_then(|image| image.clone()) {
            content = content.child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w(px(690.))
                            .h(px(461.))
                            .rounded(px(6.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                img(image)
                                    .id(("guide-img", current))
                                    .size_full()
                                    .object_fit(gpui_kit::ObjectFit::Contain),
                            ),
                    ),
            );
        }

        Some(
            div()
                .id("guide-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui_kit::rgba(0x000000cc))
                .on_click(cx.listener(|app, _, window, cx| {
                    app.close_guide(cx);
                    app.focus_handle.focus(window, cx);
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            v_flex()
                                .id("guide-card")
                                .w(px(980.))
                                .max_w_full()
                                .h(px(660.))
                                .max_h_full()
                                .rounded(px(12.))
                                .overflow_hidden()
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .px_5()
                                        .py_3()
                                        .border_b_1()
                                        .border_color(cx.theme().border)
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::BOLD)
                                                .text_color(cx.theme().foreground)
                                                .child(format!(
                                                    "PrismVault User Guide  ·  {} of {}",
                                                    current + 1,
                                                    count
                                                )),
                                        )
                                        .child(
                                            Button::new("guide-close")
                                                .label("Close  (Esc)")
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.close_guide(cx);
                                                    app.focus_handle.focus(window, cx);
                                                })),
                                        ),
                                )
                                .child(
                                    h_flex()
                                        .flex_1()
                                        .min_h_0()
                                        .w_full()
                                        .items_stretch()
                                        .child(
                                            div()
                                                .w(px(230.))
                                                .h_full()
                                                .flex_shrink_0()
                                                .border_r_1()
                                                .border_color(cx.theme().border)
                                                .p_2()
                                                .child(
                                                    div()
                                                        .id("guide-nav-scroll")
                                                        .size_full()
                                                        .overflow_y_scroll()
                                                        .child(
                                                            v_flex()
                                                                .gap(px(2.))
                                                                .children(nav)
                                                                .into_any_element(),
                                                        ),
                                                ),
                                        )
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .h_full()
                                                .p_5()
                                                .gap_3()
                                                .child(
                                                    div()
                                                        .id("guide-scroll")
                                                        .flex_1()
                                                        .min_h_0()
                                                        .overflow_y_scroll()
                                                        .child(content),
                                                )
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .gap_3()
                                                        .child(
                                                            Button::new("guide-prev")
                                                                .label("‹ Previous")
                                                                .disabled(current == 0)
                                                                .on_click(cx.listener(
                                                                    |app, _, _, cx| {
                                                                        app.guide_section =
                                                                            app.guide_section
                                                                                .saturating_sub(1);
                                                                        cx.notify();
                                                                    },
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_xs()
                                                                .text_color(cx.theme().muted_foreground)
                                                                .child(format!(
                                                                    "{} of {}",
                                                                    current + 1,
                                                                    count
                                                                )),
                                                        )
                                                        .child(
                                                            Button::new("guide-next")
                                                                .label("Next ›")
                                                                .disabled(current + 1 >= count)
                                                                .on_click(cx.listener(
                                                                    |app, _, _, cx| {
                                                                        app.guide_section =
                                                                            (app.guide_section + 1)
                                                                                .min(
                                                                                    guide_sections()
                                                                                        .len()
                                                                                        - 1,
                                                                                );
                                                                        cx.notify();
                                                                    },
                                                                )),
                                                        ),
                                                ),
                                        ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_about(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        if !self.about_open {
            return None;
        }
        Some(
            div()
                .id("about-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui_kit::rgba(0x000000cc))
                .on_click(cx.listener(|app, _, window, cx| {
                    app.close_about(cx);
                    app.focus_handle.focus(window, cx);
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            v_flex()
                                .id("about-card")
                                .w(px(360.))
                                .p_6()
                                .items_center()
                                .gap_3()
                                .rounded(px(12.))
                                .bg(cx.theme().background)
                                .border_1()
                                .border_color(cx.theme().border)
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .children(about_icon().map(|icon| {
                                    img(icon)
                                        .id("about-icon")
                                        .w(px(128.))
                                        .h(px(128.))
                                        .object_fit(gpui_kit::ObjectFit::Contain)
                                        .into_any_element()
                                }))
                                .child(
                                    div()
                                        .text_xl()
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(APP_NAME),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("Version {}", env!("CARGO_PKG_VERSION"))),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(cx.theme().mono_font_family.clone())
                                        .text_color(cx.theme().muted_foreground)
                                        .child(format!("Build {BUILD_HASH}")),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().foreground)
                                        .child(format!("by {APP_AUTHOR}")),
                                )
                                .child(
                                    Button::new("about-close")
                                        .label("Close  (Esc)")
                                        .on_click(cx.listener(|app, _, window, cx| {
                    app.close_about(cx);
                    app.focus_handle.focus(window, cx);
                })),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Decrypt + decode a vault item off the UI thread and show it full-screen.
    fn show_vault_image(
        &mut self,
        vault_index: usize,
        item_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self
            .vaults
            .get(vault_index)
            .and_then(|slot| slot.session.as_ref())
        else {
            return;
        };
        let Some(item) = session.items.get(item_index).cloned() else {
            return;
        };
        let reader = session.reader.clone();
        self.begin_vault_gallery(vault_index, item_index, cx);
        self.viewer_focus.focus(window, cx);
        let id = item.id;
        let ext = item.name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        cx.spawn(async move |this, cx| {
            let decoded = cx
                .background_executor()
                .spawn(async move {
                    let bytes = reader
                        .bytes(&id)
                        .map_err(|error| format!("Unable to decrypt item: {error}"))?;
                    if let Some(image) = decode_image(&bytes) {
                        return Ok(image);
                    }
                    let jpeg = media::thumb::sips_jpeg_bytes(&bytes, &ext, 2560)
                        .ok_or_else(|| media::thumb::undecodable_message(&ext).to_string())?;
                    decode_image(&jpeg)
                        .ok_or_else(|| "Unable to decode this image format.".to_string())
                })
                .await;
            this.update(cx, |app, cx| {
                // Ignore stale results if the viewer moved on or closed.
                if let Some((vi, ii)) = app.vault_viewer {
                    let current = app
                        .vaults
                        .get(vi)
                        .and_then(|slot| slot.session.as_ref())
                        .and_then(|session| session.items.get(ii))
                        .map(|item| item.id);
                    if vi == vault_index && current == Some(id) {
                        match decoded {
                            Ok(image) => {
                                app.vault_view_image = Some((id, image));
                                app.vault_view_error = None;
                            }
                            Err(error) => {
                                app.vault_view_image = None;
                                app.vault_view_error = Some(error);
                            }
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Load and render the viewed 3D model (if the current file is STL/OBJ/3MF)
    /// so the viewer can rotate/pan/zoom it interactively.
    fn ensure_model_view(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.viewer else { return };
        let Some(file) = self.files.get(idx) else { return };
        if !file.is_3d() {
            self.model_view = None;
            return;
        }
        if self
            .model_view
            .as_ref()
            .is_some_and(|m| m.path == file.path)
        {
            return;
        }
        let Ok(mesh) = media::mesh::Mesh::load(&file.path) else {
            self.model_view = None;
            return;
        };
        let mut renderer = media::render3d::Renderer::new(MODEL_RENDER_SIZE, MODEL_RENDER_SIZE);
        renderer.load_mesh(mesh);
        let radius = renderer.model_radius().max(1e-4);
        let camera = media::render3d::Camera {
            distance: radius * 3.0,
            ..Default::default()
        };
        renderer.set_camera(camera);
        let Some(image) = render_frame_image(&renderer) else {
            self.model_view = None;
            return;
        };
        self.model_view = Some(ModelView {
            path: file.path.clone(),
            vault_item: None,
            renderer,
            image,
            last_pos: None,
        });
        cx.notify();
    }

    /// Orbit the model by a mouse delta (radians per pixel ~0.01).
    fn rotate_model(&mut self, dx: f32, dy: f32) {
        let Some(mv) = &mut self.model_view else { return };
        let mut camera = mv.renderer.camera();
        camera.yaw += dx * 0.01;
        camera.pitch = (camera.pitch + dy * 0.01).clamp(-1.5, 1.5);
        mv.renderer.set_camera(camera);
        if let Some(image) = render_frame_image(&mv.renderer) {
            mv.image = image;
        }
    }

    /// Pan the model by a mouse delta (scaled to the model radius).
    fn pan_model(&mut self, dx: f32, dy: f32) {
        let Some(mv) = &mut self.model_view else { return };
        let radius = mv.renderer.model_radius().max(1e-4);
        let mut camera = mv.renderer.camera();
        camera.pan_x -= dx * radius * 0.002;
        camera.pan_y += dy * radius * 0.002;
        mv.renderer.set_camera(camera);
        if let Some(image) = render_frame_image(&mv.renderer) {
            mv.image = image;
        }
    }

    /// Zoom the model (multiplicative on the camera distance).
    fn zoom_model(&mut self, delta: f32) {
        let Some(mv) = &mut self.model_view else { return };
        let radius = mv.renderer.model_radius().max(1e-4);
        let mut camera = mv.renderer.camera();
        camera.distance = (camera.distance * (1.0 - delta * 0.002))
            .clamp(radius * 0.6, radius * 20.0);
        mv.renderer.set_camera(camera);
        if let Some(image) = render_frame_image(&mv.renderer) {
            mv.image = image;
        }
    }

    /// Select a grid cell (shows its metadata in the right panel).
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(file) = self.files.get(index) {
            self.hovered_name = Some(file.display_name());
        }
        if self.selected != Some(index) {
            self.selected = Some(index);
            self.meta_cache = None;
            cx.notify();
        }
    }

    /// Copy a metadata value to the clipboard and show a brief confirmation.
    fn copy_metadata_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
        let shown = if text.chars().count() > 40 {
            format!("{}…", text.chars().take(40).collect::<String>())
        } else {
            text
        };
        window.push_notification(Notification::success(format!("Copied: {}", shown)), cx);
    }

    /// With no selection the File inspector shows the source overview.
    fn grid_shortcuts_active(&self, window: &Window, cx: &App) -> bool {
        if matches!(self.active_section, ai_browser::Section::AiBrowser | ai_browser::Section::People) {
            return false;
        }
        !self.active_search().is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
            && self.viewer.is_none() && self.model_view.is_none()
            && self.vault_viewer.is_none() && self.map_overlay.is_none()
            && self.vault_prompt.is_none() && !self.about_open && !self.settings_open
            && !self.guide_open && self.image_text_edit.is_none()
    }

    /// Index into `files` of the selected file, if any.
    fn meta_index(&self) -> Option<usize> {
        self.selected.filter(|i| *i < self.files.len())
    }

    /// Ensure `meta_cache` holds the EXIF/metadata lines for the current file.
    fn ensure_meta_lines(&mut self) {
        let Some(idx) = self.meta_index() else {
            self.meta_cache = None;
            return;
        };
        let path = self.files[idx].path.clone();
        let fresh = matches!(&self.meta_cache, Some((p, _)) if p == &path);
        if !fresh {
            let lines = media::metadata::read_metadata(&path);
            self.meta_created = std::fs::metadata(&path).ok().and_then(|m| m.created().ok());
            self.meta_dimensions = media::thumb::oriented_dimensions(&path);
            self.meta_cache = Some((path, lines));
        }
    }

    /// Offer a choice before opening a native picker on platforms whose
    /// dialogs cannot select both files and directories in one go.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cx.can_select_mixed_files_and_dirs() {
            self.pick_open_path(true, true, cx);
            return;
        }
        let (title, file) = if edition::is_store() {
            ("Open a source", "Open Vault…")
        } else {
            ("Open a source or model record", "Open Vault or Model Record…")
        };
        let choice = window.prompt(
            gpui_kit::PromptLevel::Info,
            title,
            None,
            &["Open Folder…", file, "Cancel"],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let (files, directories) = match choice.await {
                Ok(0) => (false, true),
                Ok(1) => (true, false),
                _ => return,
            };
            this.update(cx, |app, cx| app.pick_open_path(files, directories, cx))
                .ok();
        })
        .detach();
    }

    fn pick_open_path(&mut self, files: bool, directories: bool, cx: &mut Context<Self>) {
        if self.gallery_open() { self.close_viewer(cx); }
        let prompt = match (files, directories) {
            (true, true) if edition::is_store() => "Open a folder or vault",
            (true, false) if edition::is_store() => "Open a vault",
            (true, true) => "Open a folder, vault or model record",
            (true, false) => "Open a vault or model record",
            _ => "Open a folder",
        };
        let options = gpui_kit::PathPromptOptions {
            files,
            directories,
            multiple: false,
            prompt: Some(prompt.into()),
        };
        let rx = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                // Let AppKit finish dismissing the native panel before we raise
                // our own modal (otherwise the open dialog can linger on screen
                // behind the unlock prompt).
                cx.background_executor()
                    .spawn(async {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    })
                    .await;
                this.update(cx, |app, cx| {
                    for path in paths {
                        if path.is_dir() {
                            app.add_folder_path(path, cx);
                        } else if vault::is_vault_file(&path) {
                            app.open_vault(path, cx);
                        } else if !edition::is_store() && model_record::is_record(&path) {
                            app.open_model_record(path, cx);
                        }
                    }
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Register a vault path (if new) and unlock it — or ask for its password.
    fn open_vault(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let index = match self.vaults.iter().position(|slot| slot.path == path) {
            Some(i) => i,
            None => {
                self.vaults.push(VaultSlot {
                    path: path.clone(),
                    name: vault_name(&path),
                    session: None,
                });
                save_vault_paths(&self.vaults);
                self.vaults.len() - 1
            }
        };
        self.cancel_source_removal(&source_tree::vault_tree_id(index, &path));
        self.source_filter = SourceFilter::All;
        self.source_selection = source_tree::vault_tree_id(index, &path);
        self.reveal_sources_for_opened_item(cx);
        if self.vaults[index].session.is_some() {
            self.select_vault(index, cx);
        } else {
            self.vault_prompt = Some(VaultPrompt {
                request: None,
                path,
                mode: VaultPromptMode::Unlock,
                error: None,
            });
            self.vault_focus_pending = true;
            cx.notify();
        }
    }

    /// "+ New > New Folder…": pick a directory and add it to the folder list.
    fn new_folder(&mut self, cx: &mut Context<Self>) {
        if self.gallery_open() { self.close_viewer(cx); }
        let base = self
            .current_folder
            .and_then(|i| self.folders.get(i).cloned())
            .or_else(dirs::document_dir)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));
        let rx = cx.prompt_for_new_path(&base, Some("New Folder"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = std::fs::create_dir_all(&path);
                this.update(cx, |app, cx| {
                    app.add_folder_path(path, cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// "+ New > New Vault…": pick a destination `.pvlib` path, then ask for a
    /// password in the vault modal.
    fn begin_new_vault(&mut self, cx: &mut Context<Self>) {
        if self.gallery_open() { self.close_viewer(cx); }
        let base = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("/"));
        let rx = cx.prompt_for_new_path(&base, Some("New Vault.pvlib"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                // Let AppKit finish dismissing the save panel before showing
                // the password modal.
                cx.background_executor()
                    .spawn(async {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    })
                    .await;
                this.update(cx, |app, cx| {
                    app.vault_prompt = Some(VaultPrompt {
                        request: None,
                        path: vault::with_extension(path),
                        mode: VaultPromptMode::Create,
                        error: None,
                    });
                    app.vault_focus_pending = true;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn cancel_vault_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.vault_prompt = None;
        for editor in [&self.vault_password, &self.vault_confirm] {
            editor.update(cx, |state, cx| state.set_value("", window, cx));
        }
        self.vault_focus_pending = true;
        cx.notify();
    }

    /// Create or unlock the vault: validate the password, run Argon2 off the UI
    /// thread, then register the unlocked session.
    fn submit_vault_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = &self.vault_prompt else { return };
        if prompt.request.is_some() {
            return;
        }
        let path = prompt.path.clone();
        let mode = prompt.mode;
        let password = self.vault_password.read(cx).value().to_string();
        let confirm = self.vault_confirm.read(cx).value().to_string();

        if password.is_empty() {
            if let Some(p) = &mut self.vault_prompt {
                p.error = Some("Password must not be empty.".to_string());
            }
            cx.notify();
            return;
        }
        if mode == VaultPromptMode::Create && password != confirm {
            if let Some(p) = &mut self.vault_prompt {
                p.error = Some("Passwords do not match.".to_string());
            }
            cx.notify();
            return;
        }

        if let Some(p) = &mut self.vault_prompt {
            p.error = None;
        }
        self.vault_password
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.vault_confirm
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();

        let search = Self::new_vault_search(window, cx);
        if let Some(prompt) = &mut self.vault_prompt {
            prompt.request = Some(search.entity_id());
        }
        cx.spawn(async move |this, cx| {
            let open_path = path.clone();
            let opened = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(target_os = "macos")]
                    vault_access::restore(&open_path);
                    match mode {
                        VaultPromptMode::Create => {
                            vault::Library::create(&open_path, &password, false)
                        }
                        VaultPromptMode::Unlock => vault::Library::unlock(&open_path, &password),
                    }
                })
                .await;
            this.update(cx, |app, cx| {
                // A cancelled or superseded unlock must not reopen the vault.
                if app.vault_prompt.as_ref().and_then(|p| p.request) != Some(search.entity_id()) {
                    return;
                }
                match opened {
                    Ok(library) => match library.reader().map(Arc::new) {
                        Ok(reader) => {
                            let items = vault_items(&library);
                            let overview = overview::Overview::from_items(items.iter().map(|i| (i.name.as_str(), i.size)));
                            let mut view = VaultView::new(items);
                            view.set_show_hidden(app.display.show_hidden);
                            view.set_source_filter(app.source_filter);
                            let session = VaultSession {
                                import: None,
                                overview,
                                library,
                                reader,
                                items: view,
                                search,
                                thumbs: HashMap::new(),
                                ai_flags: HashMap::new(),
                                hdr_flags: HashMap::new(),
                                locations: HashMap::new(),
                                meta: None,
                                dimensions: None,
                                vault_faces: Default::default(),
                                vault_faces_loaded: false,
                            };
                            let index = match app.vaults.iter().position(|s| s.path == path) {
                                Some(i) => {
                                    app.vaults[i].session = Some(session);
                                    i
                                }
                                None => {
                                    app.vaults.push(VaultSlot {
                                        path: path.clone(),
                                        name: vault_name(&path),
                                        session: Some(session),
                                    });
                                    app.vaults.len() - 1
                                }
                            };
                            save_vault_paths(&app.vaults);
                            app.current_vault = Some(index);
                            app.start_vault_date_scan(index, cx);
                            app.source_filter = SourceFilter::All;
                            app.source_selection = source_tree::vault_tree_id(index, &path);
                            app.reveal_sources_for_opened_item(cx);
                            app.scroll_handle.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                            app.current_folder = None;
                            app.selected = None;
                            app.selected_vault_item = None;
                            app.meta_cache = None;
                            app.meta_created = None;
                            app.vault_prompt = None;
                            app.vault_focus_pending = true;
                            app.people.filter = None;
                            app.people.loaded_vault = None;
                            app.people.scan_error = None;
                            app.people.summaries.clear();
                            app.clear_tags();
                            app.kick_vault_ai_scan(index, cx);
                        }
                        Err(error) => {
                            if let Some(p) = &mut app.vault_prompt {
                                p.request = None;
                                p.error = Some(format!("{error}"));
                            }
                        }
                    },
                    Err(error) => {
                        if let Some(p) = &mut app.vault_prompt {
                            p.request = None;
                            p.error = Some(format!("{error}"));
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();

    }

    /// Select an unlocked vault (shows its items in the grid); a locked vault
    /// asks for its password instead.
    fn select_vault(&mut self, index: usize, cx: &mut Context<Self>) {
        self.insights.open = false;
        let Some(slot) = self.vaults.get(index) else { return };
        let path = slot.path.clone();
        let session_is_none = slot.session.is_none();
        self.source_filter = SourceFilter::All;
        self.source_selection = source_tree::vault_tree_id(index, &path);
        self.reveal_sources_for_opened_item(cx);
        if session_is_none {
            self.vault_prompt = Some(VaultPrompt {
                request: None,
                path,
                mode: VaultPromptMode::Unlock,
                error: None,
            });
            self.vault_focus_pending = true;
            cx.notify();
            return;
        }
        self.current_vault = Some(index);
        self.start_vault_date_scan(index, cx);
        self.change_vault_view(VaultChange::SourceFilter(SourceFilter::All), cx);
        if let Some(session) = &mut self.vaults[index].session {
            session.items.reset_person();
        }
        self.people.filter = None;
        self.people.loaded_vault = None;
        self.people.summaries.clear();
        self.clear_tags();
        self.vault_focus_pending = true;
        self.scroll_handle.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        self.current_folder = None;
        self.selected = None;
        self.selected_vault_item = None;
        self.meta_cache = None;
        self.meta_created = None;
        cx.notify();
    }

    /// Pick image files and add them to the selected vault (with a stored
    /// thumbnail so the grid can show them without decrypting full blobs).
    /// Pick image files and add them to the selected vault.
    fn add_photos_to_vault(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.active_vault() else { return };
        let session_id = session.search.entity_id();
        let options = gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add photos to vault".into()),
        };
        let rx = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                this.update(cx, |app, cx| {
                    if let Some(index) = app.vault_session_index(session_id) {
                        app.add_paths_to_vault(index, paths, cx);
                    }
                })
                    .ok();
            }
        })
        .detach();
    }

    /// Decode (and cache) the stored thumbnail for a vault item.
    fn vault_thumb(
        &mut self,
        vault: usize,
        item: &vault::ItemId,
    ) -> Option<Arc<gpui_kit::RenderImage>> {
        let session = self.vaults.get_mut(vault)?.session.as_mut()?;
        if let Some(image) = session.thumbs.get(item) {
            return Some(image.clone());
        }
        let bytes = session.reader.thumbnail_bytes(item)?;
        let image = decode_image(&bytes)?;
        session.thumbs.insert(*item, image.clone());
        Some(image)
    }

    /// Read the cached AI flag for a vault item (no decryption during render).
    fn vault_ai_cached(&self, vault: usize, item: &vault::ItemId) -> Option<bool> {
        self.vaults
            .get(vault)
            .and_then(|slot| slot.session.as_ref())
            .and_then(|session| session.ai_flags.get(item))
            .copied()
    }

    /// Read cached HDR detection for a vault item (no decryption during render).
    /// `None` means no badge; `Some(false)` is a detected SDR image.
    fn vault_hdr_cached(&self, vault: usize, item: &vault::ItemId) -> Option<bool> {
        self.vaults
            .get(vault)
            .and_then(|slot| slot.session.as_ref())
            .and_then(|session| session.hdr_flags.get(item))
            .copied()
            .flatten()
    }

    /// Decrypt vault blobs off the UI thread and cache AI-generated flags,
    /// GPS locations, and HDR detection (memory only, never disk caches).
    fn kick_vault_ai_scan(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(session) = self
            .vaults
            .get(index)
            .and_then(|slot| slot.session.as_ref())
        else {
            return;
        };
        let todo: Vec<vault::ItemId> = session
            .items
            .all()
            .iter()
            .filter(|item| {
                !session.ai_flags.contains_key(&item.id)
                    || !session.locations.contains_key(&item.id)
                    || !session.hdr_flags.contains_key(&item.id)
            })
            .map(|item| item.id)
            .collect();
        if todo.is_empty() {
            return;
        }
        let reader = session.reader.clone();
        cx.spawn(async move |this, cx| {
            for chunk in todo.chunks(8) {
                let ids = chunk.to_vec();
                let chunk_reader = reader.clone();
                let results = cx
                    .background_executor()
                    .spawn(async move {
                        ids.into_iter()
                            .filter_map(|id| match chunk_reader.bytes(&id) {
                                Ok(bytes) => Some((
                                    id,
                                    media::metadata::is_ai_generated_bytes(&bytes),
                                    media::geo::location_from_bytes(&bytes),
                                    media::hdr::detect_heic_hdr_bytes(&bytes)
                                        .map(|info| info.is_hdr),
                                )),
                                Err(_) => None,
                            })
                            .collect::<Vec<_>>()
                    })
                    .await;
                let current = this
                    .update(cx, |app, cx| {
                        // A removed slot shifts indices; an import replaces the reader.
                        let Some(session) = app.vaults.iter_mut()
                            .filter_map(|slot| slot.session.as_mut())
                            .find(|session| Arc::ptr_eq(&session.reader, &reader))
                        else { return false };
                        for (id, flag, location, hdr) in results {
                            if session.ai_flags.insert(id, flag).is_none() {
                                session.overview.record(flag, location.is_some());
                            }
                            session.locations.insert(id, location);
                            session.hdr_flags.insert(id, hdr);
                        }
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !current {
                    break;
                }
            }
        })
        .detach();
    }

    /// Read the cached GPS location for a vault item.
    fn vault_location_cached(
        &self,
        vault: usize,
        item: &vault::ItemId,
    ) -> Option<media::geo::GeoPoint> {
        self.vaults
            .get(vault)
            .and_then(|slot| slot.session.as_ref())
            .and_then(|session| session.locations.get(item))
            .copied()
            .flatten()
    }

    /// Render (or reuse) the offline mini-map for `point`.
    fn map_image(
        &mut self,
        point: media::geo::GeoPoint,
        width: u32,
        height: u32,
        dark: bool,
    ) -> Option<Arc<gpui_kit::RenderImage>> {
        let key = format!(
            "{:.4},{:.4},{width},{height},{}",
            point.lat,
            point.lon,
            if dark { "d" } else { "l" }
        );
        if let Some((cached_key, image)) = &self.map_cache
            && *cached_key == key
        {
            return Some(image.clone());
        }
        let frame = media::map::render(point, width, height, dark);
        let image = render_image_from_rgba(frame.width, frame.height, frame.rgba)?;
        self.map_cache = Some((key, image.clone()));
        Some(image)
    }

    /// Open the coordinate in the system maps application.
    fn open_location_in_maps(&self, point: media::geo::GeoPoint, cx: &App) {
        let url = format!(
            "https://maps.apple.com/?ll={:.6},{:.6}&q={:.6},{:.6}",
            point.lat, point.lon, point.lat, point.lon
        );
        cx.open_url(&url);
    }

    /// Open the enlarged, zoomable/pannable map overlay for `point`.
    fn open_map_overlay(
        &mut self,
        point: media::geo::GeoPoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.map_overlay = Some(MapOverlay {
            view: media::map::MapView::around(point, 12.0),
            point,
            last_pos: None,
        });
        self.map_overlay_cache = None;
        self.viewer_focus.focus(window, cx);
        cx.notify();
    }

    fn close_map_overlay(&mut self, cx: &mut Context<Self>) {
        self.map_overlay = None;
        self.map_overlay_cache = None;
        cx.notify();
    }

    /// Pan the enlarged map by a mouse delta (in overlay image pixels).
    fn pan_map_overlay(&mut self, dx: f32, dy: f32) {
        let Some(overlay) = &mut self.map_overlay else {
            return;
        };
        let deg_per_px = overlay.view.span_deg / MAP_OVERLAY_H as f32;
        let cos_lat = (overlay.view.center_lat as f32)
            .to_radians()
            .cos()
            .abs()
            .max(0.05);
        overlay.view.center_lat = (overlay.view.center_lat + (dy * deg_per_px) as f64)
            .clamp(-85.0, 85.0);
        let mut lon = overlay.view.center_lon + (dx * deg_per_px / cos_lat) as f64;
        while lon > 180.0 {
            lon -= 360.0;
        }
        while lon < -180.0 {
            lon += 360.0;
        }
        overlay.view.center_lon = lon;
        self.map_overlay_cache = None;
    }

    /// Zoom the enlarged map (positive delta zooms out).
    fn zoom_map_overlay(&mut self, delta: f32) {
        let Some(overlay) = &mut self.map_overlay else {
            return;
        };
        let factor = (-delta * 0.0025).exp();
        overlay.view.span_deg = (overlay.view.span_deg * factor).clamp(0.25, 120.0);
        self.map_overlay_cache = None;
    }

    fn map_overlay_image(&mut self, dark: bool) -> Option<Arc<gpui_kit::RenderImage>> {
        let view = self.map_overlay.as_ref()?.view;
        let key = format!(
            "{:.4},{:.4},{:.3},{}",
            view.center_lat,
            view.center_lon,
            view.span_deg,
            if dark { "d" } else { "l" }
        );
        if let Some((cached, image)) = &self.map_overlay_cache
            && *cached == key
        {
            return Some(image.clone());
        }
        let frame = media::map::render_view(&view, MAP_OVERLAY_W, MAP_OVERLAY_H, dark);
        let image = render_image_from_rgba(frame.width, frame.height, frame.rgba)?;
        self.map_overlay_cache = Some((key, image.clone()));
        Some(image)
    }

    /// Lazily decrypt + parse EXIF for the selected vault item (cached in
    /// memory on the session).
    fn ensure_vault_meta(&mut self, cx: &mut Context<Self>) {
        let Some(vault_index) = self.current_vault else {
            return;
        };
        let Some(item_index) = self.selected_vault_item else {
            return;
        };
        let Some(session) = self
            .vaults
            .get(vault_index)
            .and_then(|slot| slot.session.as_ref())
        else {
            return;
        };
        let Some(item) = session.items.get(item_index) else {
            return;
        };
        if matches!(&session.meta, Some((id, _)) if *id == item.id) {
            return;
        }
        let id = item.id;
        let reader = session.reader.clone();
        // Mark as in-flight so subsequent frames don't respawn the task.
        if let Some(session) = self
            .vaults
            .get_mut(vault_index)
            .and_then(|slot| slot.session.as_mut())
        {
            session.meta = Some((id, Vec::new()));
            session.dimensions = None;
        }
        cx.spawn(async move |this, cx| {
            let (lines, dimensions) = cx
                .background_executor()
                .spawn(async move {
                    match reader.bytes(&id) {
                        Ok(bytes) => {
                            let dimensions = media::thumb::memory_dimensions(&bytes);
                            let lines = media::metadata::read_metadata_lines(&bytes).unwrap_or_else(|error| {
                                vec![format!("Unable to read image metadata: {error}")]
                            });
                            (lines, dimensions)
                        }
                        Err(error) => (vec![format!("Unable to decrypt item: {error}")], None),
                    }
                })
                .await;
            this.update(cx, |app, cx| {
                if let Some(session) = app
                    .vaults
                    .get_mut(vault_index)
                    .and_then(|slot| slot.session.as_mut())
                    && matches!(&session.meta, Some((cur, _)) if *cur == id)
                {
                    session.meta = Some((id, lines));
                    session.dimensions = dimensions;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Load a mesh from decrypted bytes, dispatching on the file extension.
    fn mesh_from_bytes(name: &str, bytes: &[u8]) -> Option<media::mesh::Mesh> {
        let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "stl" => media::mesh::Mesh::from_stl_bytes(bytes).ok(),
            "obj" => media::mesh::Mesh::from_obj_bytes(bytes).ok(),
            "3mf" => media::mesh::Mesh::from_3mf_bytes(bytes).ok(),
            _ => None,
        }
    }

    /// Open the interactive 3D viewer for a vault item (blob decrypted on a
    /// background thread).
    fn open_vault_model_item(&mut self, vault_index: usize, item_index: usize, cx: &mut Context<Self>) {
        self.hovered_name = None;
        let Some(session) = self
            .vaults
            .get(vault_index)
            .and_then(|slot| slot.session.as_ref())
        else {
            return;
        };
        let Some(item) = session.items.get(item_index).cloned() else {
            return;
        };
        if !media::scan::is_supported_3d(Path::new(&item.name)) {
            return;
        }
        let reader = session.reader.clone();
        let path = self.vaults[vault_index].path.clone();
        self.begin_vault_gallery(vault_index, item_index, cx);
        cx.spawn(async move |this, cx| {
            let built = cx
                .background_executor()
                .spawn(async move {
                    let bytes = reader.bytes(&item.id).ok()?;
                    let mesh = Self::mesh_from_bytes(&item.name, &bytes)?;
                    let mut renderer =
                        media::render3d::Renderer::new(MODEL_RENDER_SIZE, MODEL_RENDER_SIZE);
                    renderer.load_mesh(mesh);
                    let radius = renderer.model_radius().max(1e-4);
                    let camera = media::render3d::Camera {
                        distance: radius * 3.0,
                        ..Default::default()
                    };
                    renderer.set_camera(camera);
                    let image = render_frame_image(&renderer)?;
                    Some((renderer, image, item.id))
                })
                .await;
            this.update(cx, |app, cx| {
                if !app.vault_viewer.is_some_and(|(vi, i)| vi == vault_index
                    && app.vaults.get(vi).and_then(|slot| slot.session.as_ref())
                        .and_then(|s| s.items.get(i)).is_some_and(|current| current.id == item.id)) {
                    return;
                }
                match built {
                    Some((renderer, image, id)) => {
                        app.model_view = Some(ModelView {
                            path: path.clone(),
                            vault_item: Some((vault_index, id)),
                            renderer,
                            image,
                            last_pos: None,
                        });
                    }
                    None => {
                        app.vault_view_error = Some("Unable to render this model.".into());
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Start a background scan of the current folder (non-recursive). The
    /// result is applied on the main thread when it completes; a newer load
    /// supersedes an older in-flight scan (see `scan_generation`).
    fn load_current_folder(&mut self, cx: &mut Context<Self>) {
        self.load_folder_with_preview(None, cx);
    }

    fn load_folder_with_preview(
        &mut self, preview: Option<gpui_kit::Task<FolderStartupPreview>>, cx: &mut Context<Self>,
    ) {
        self.clear_tags();
        self.people.filter = None;
        self.people.loaded_folder = None;
        self.people.pending_folder = None;
        self.people.summaries.clear();
        self.added_cache.clear();
        self.startup_preview = None;
        self.startup_images.clear();
        self.scan_generation = self.scan_generation.wrapping_add(1);
        let generation = self.scan_generation;
        let dir = self.current_folder.and_then(|i| self.folders.get(i).cloned());
        match dir {
            Some(dir) => {
                self.scanning = true;
                self.watch_folder(dir.clone(), cx);
                if self.can_show_startup_preview() {
                    let task = preview.unwrap_or_else(|| folder_startup_preview(
                        cx.background_executor(), dir.clone(), self.inspector_preferences.hidden_paths.clone(),
                    ));
                    self.load_startup_preview(task, generation, cx);
                }
                cx.notify();
                let date_dir = dir.clone();
                let hidden_paths = self.inspector_preferences.hidden_paths.clone();
                let task = cx
                    .background_executor()
                    .spawn(async move {
                        let files = media::scan::scan_dir_shallow(&dir);
                        let summary = overview::Overview::from_items(files.iter().map(|f| (f.name(), f.size)));
                        media::cache::save_startup_folder(&dir, &files, |path| {
                            !hidden_paths.is_empty()
                                && inspector_preferences::path_set_contains(&hidden_paths, path)
                        });
                        (files, summary)
                    });
                cx.spawn(async move |this, cx| {
                    let (files, summary) = task.await;
                    this.update(cx, |app, cx| {
                        if app.scan_generation == generation {
                            app.all_files = files.clone();
                            if let Some(preview) = app.startup_preview.take() {
                                app.seed_startup_thumbnails(preview);
                            }
                            app.folder_overview = summary;
                            app.scanning = false;
                            app.apply_filter();
                            app.start_processing(cx);
                            app.start_folder_date_scan(date_dir, files, cx);
                            app.ensure_people_loaded(cx);
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
            None => {
                self.folder_watch = None;
                self.all_files.clear();
                self.scanning = false;
                self.cancel_date_scan();
                self.apply_filter();
                cx.notify();
            }
        }
    }

    fn can_show_startup_preview(&self) -> bool {
        self.scanning
            && self.current_vault.is_none()
            && self.files.is_empty()
            && self.sort_key == SortKey::Name && self.sort_asc
            && self.source_filter == SourceFilter::All && self.search_query.is_empty()
            && !self.display.show_hidden
    }

    fn load_startup_preview(
        &self, task: gpui_kit::Task<FolderStartupPreview>, generation: u64, cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let preview = task.await;
            this.update(cx, |app, cx| {
                if app.scan_generation != generation || app.current_vault.is_some()
                    || preview.tiles.is_empty()
                    || preview.hidden_paths != app.inspector_preferences.hidden_paths
                {
                    return;
                }
                if app.can_show_startup_preview() {
                    app.startup_preview = Some(preview);
                    cx.notify();
                } else if !app.scanning {
                    // The full scan can win the race on fast storage. Still
                    // hand the validated images to the live grid.
                    app.seed_startup_thumbnails(preview);
                    cx.notify();
                }
            }).ok();
        }).detach();
    }

    fn seed_startup_thumbnails(&mut self, preview: FolderStartupPreview) {
        for StartupTile { cached, image } in preview.tiles {
            if media::scan::find_scanned_file(&self.all_files, &cached.file.path).is_some_and(|current| {
                current.mtime == cached.file.mtime && current.size == cached.file.size
            }) {
                self.startup_images.insert(cached.file.path.clone(), image);
                self.thumb_ready.insert(cached.file.path, cached.thumbnail);
            }
        }
    }

    fn render_startup_preview(
        &self, cell: f32, cols: usize, inset: f32, cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let preview = self.startup_preview.as_ref()?;
        if !self.can_show_startup_preview() || preview.hidden_paths != self.inspector_preferences.hidden_paths {
            return None;
        }
        Some(v_flex().size_full().overflow_hidden().gap(px(GAP)).px(px(inset)).py_4()
            .children(preview.tiles.chunks(cols).map(|row| {
                h_flex().gap(px(GAP)).children(row.iter().map(|item| {
                    v_flex().w(px(cell)).flex_shrink_0()
                        .child(img(item.image.clone()).w_full().h(px(cell)).rounded(px(CARD_RADIUS))
                            .object_fit(self.thumbnail_fit()))
                        .children(self.display.filenames.then(|| div().h(px(self.label_height()))
                            .text_center().text_xs().truncate()
                            .text_color(cx.theme().foreground).child(item.cached.file.display_name())))
                }))
            })).into_any_element())
    }

    fn load_folder_added_times(&self, cx: &mut Context<Self>) {
        let generation = self.scan_generation;
        let paths: Vec<_> = self.all_files.iter().map(|file| file.path.clone()).collect();
        let task = cx.background_executor().spawn(async move {
            paths.into_iter().filter_map(|path| {
                media::cache::remember_added(&path).map(|time| (path, time))
            }).collect::<HashMap<_, _>>()
        });
        cx.spawn(async move |this, cx| {
            let added = task.await;
            this.update(cx, |app, cx| {
                if app.scan_generation == generation {
                    app.added_cache = added;
                    cx.notify();
                }
            }).ok();
        }).detach();
    }

    /// Start the background processing pipeline for the current folder: for
    /// every file in `all_files`, compute the AI-generated flag and generate a
    /// thumbnail (both disk-cached), in batches, updating progress for the
    /// bottom-bar progress bar. A newer call supersedes an older job.
    fn start_processing(&mut self, cx: &mut Context<Self>) {
        self.process_generation = self.process_generation.wrapping_add(1);
        let generation = self.process_generation;
        let scan_generation = self.scan_generation;
        let total = self.all_files.len();
        if let Some(run) = self.media_metadata_run.take() {
            self.activity.stages.cancel(run);
        }
        if let Some(run) = self.thumbnail_run.take() {
            self.activity.stages.cancel(run);
        }
        self.processing = total > 0;
        self.progress_visible = false;
        self.process_done = 0;
        self.process_total = total;
        cx.notify();
        if total == 0 {
            self.sync_dock_badge();
            return;
        }
        self.sync_dock_badge();
        // Reuse the cached thumbnails for the first screen before planning
        // the rest of the folder. Use display order, not directory order.
        let (first, rest) = media::scan::prioritize_visible(&self.all_files, &self.files, 32);
        let first = cx.background_executor().spawn(async move {
            first.into_iter().map(|file| {
                let thumb = media::cache::scanned_thumb_path(&file);
                (file, thumb)
            }).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let first = first.await;
            if !this.update(cx, |app, cx| {
                if app.scan_generation != scan_generation || app.process_generation != generation {
                    return false;
                }
                for (file, thumb) in &first {
                    if let Some(thumb) = thumb {
                        app.thumb_ready.insert(file.path.clone(), thumb.clone());
                    }
                }
                app.load_folder_added_times(cx);
                cx.notify();
                true
            }).unwrap_or(false) {
                return;
            }
            // Only create Activity stages for files that need work. Reuse
            // the first-screen thumbnail lookups in the full plan.
            let (work, metadata_total, thumbnail_total) = cx.background_executor().spawn(async move {
                let work: Vec<_> = first.into_iter()
                    .map(|(file, thumb)| MediaWorkItem::with_thumbnail(file, thumb))
                    .chain(rest.into_iter().map(MediaWorkItem::new))
                    .collect();
                let metadata_total = work.iter().filter(|item| item.needs_metadata()).count();
                let thumbnail_total = work.iter().filter(|item| item.thumbnail.is_none()).count();
                (work, metadata_total, thumbnail_total)
            }).await;
            let Some((metadata_run, thumbnail_run)) = this.update(cx, |app, cx| {
                if app.scan_generation != scan_generation || app.process_generation != generation {
                    return None;
                }
                let begin = |stage, count| (count > 0).then(|| {
                    app.activity.stages.begin(stage, Some(count as u64), activity::StageUnit::Files)
                });
                app.media_metadata_run = begin(activity::TaskStage::MediaMetadata, metadata_total);
                app.thumbnail_run = begin(activity::TaskStage::Thumbnails, thumbnail_total);
                let guard = |id| Arc::new(activity::StageRunGuard::new(&app.activity.stages, id));
                let runs = (app.media_metadata_run.map(guard), app.thumbnail_run.map(guard));
                app.sync_dock_badge();
                if metadata_total > 0 || thumbnail_total > 0 {
                    // Delay the indicator, not the work. A cache-only pass
                    // never shows a processing progress bar.
                    let delay = cx.background_executor().timer(Duration::from_millis(400));
                    cx.spawn(async move |this, cx| {
                        delay.await;
                        this.update(cx, |app, cx| {
                            if app.processing && app.process_generation == generation {
                                app.progress_visible = true;
                                cx.notify();
                            }
                        })
                        .ok();
                    }).detach();
                }
                cx.notify();
                Some(runs)
            }).ok().flatten() else { return; };
            let chunks: Vec<Vec<MediaWorkItem>> = work
                .chunks(PROCESS_BATCH)
                .map(|c| c.to_vec())
                .collect();
            let mut idx = 0usize;
            while idx < chunks.len() {
                // Spawn up to PROCESS_WORKERS chunk tasks; they run concurrently
                // on the background pool while we await them in order.
                let end = (idx + PROCESS_WORKERS).min(chunks.len());
                let mut tasks = Vec::new();
                for chunk in &chunks[idx..end] {
                    let chunk = chunk.clone();
                    let metadata = metadata_run.clone();
                    let thumbnail = thumbnail_run.clone();
                    tasks.push(
                        cx.background_executor()
                            .spawn(async move { process_chunk(chunk, metadata, thumbnail) }),
                    );
                }
                let mut results = Vec::new();
                for task in tasks {
                    results.extend(task.await);
                }
                let done = results.len();
                let keep_going = this
                    .update(cx, |app, cx| {
                        if app.scan_generation != scan_generation || app.process_generation != generation {
                            return false;
                        }
                        for (path, is_ai, thumb, location, hdr) in results {
                            app.folder_overview.record(is_ai, location.is_some());
                            app.ai_cache.insert(path.clone(), is_ai);
                            app.location_cache.insert(path.clone(), location);
                            app.hdr_cache.insert(path.clone(), hdr);
                            if let Some(t) = thumb {
                                app.thumb_ready.insert(path, t);
                            }
                        }
                        app.process_done = (app.process_done + done).min(app.process_total);
                        if app.process_done >= app.process_total {
                            app.processing = false;
                        }
                        cx.notify();
                        app.process_generation == generation && app.processing
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
                idx = end;
            }
            this.update(cx, |app, cx| {
                if app.process_generation == generation {
                    app.processing = false;
                    app.media_metadata_run = None;
                    app.thumbnail_run = None;
                    app.sync_dock_badge();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Sort `all_files`, apply the search query, and refresh the row-size cache
    /// and selection.
    /// Recompute the virtual-list row sizes from the current files and column count.
    fn rebuild_row_sizes(&mut self) {
        let cols = self.grid_cols.max(1);
        let rows = self.files.len().div_ceil(cols);
        let row_h = self.grid_cell + self.label_height() + GAP;
        self.row_sizes = Rc::new(vec![size(px(self.grid_cell), px(row_h)); rows]);
    }

    fn thumbnail_fit(&self) -> gpui_kit::ObjectFit {
        if self.display.fit {
            gpui_kit::ObjectFit::Contain
        } else {
            gpui_kit::ObjectFit::Cover
        }
    }

    fn label_height(&self) -> f32 {
        if self.display.filenames { LABEL_H } else { 0. }
    }

    fn resize_grid(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.round().clamp(MIN_SIZE, MAX_SIZE);
        if size != self.display.size {
            self.display.size = size;
            self.reveal_selection = true;
            cx.notify();
        }
    }

    fn set_card_size(&mut self, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.resize_grid(size, cx);
        let size = self.display.size;
        self.size_slider.update(cx, |state, cx| state.set_value(size, window, cx));
        self.display.save();
    }

    fn grid_zoom_controls(&self, compact: bool, cx: &Context<Self>) -> gpui_kit::AnyElement {
        use ai_browser::catalogue::{MODEL_MIN, MODEL_MAX, MODEL_WIDTH};
        let models = self.active_section == ai_browser::Section::AiBrowser && self.ai_browser.library.active;
        if self.active_section == ai_browser::Section::Images
            || (self.active_section == ai_browser::Section::AiBrowser && !models)
        {
            return div().into_any_element();
        }
        let (slider, value, min, max, default) = if models {
            (&self.ai_browser.model_slider, self.display.model_size, MODEL_MIN, MODEL_MAX, MODEL_WIDTH)
        } else {
            (&self.size_slider, self.display.size, MIN_SIZE, MAX_SIZE, DEFAULT_SIZE)
        };
        let set = move |app: &mut Self, size: f32, window: &mut Window, cx: &mut Context<Self>| {
            if models {
                let size = size.clamp(min, max);
                app.display.model_size = size;
                app.ai_browser.model_slider.update(cx, |state,cx|state.set_value(size, window, cx));
                app.display.save();
                cx.notify();
            } else {app.set_card_size(size, window, cx);}
        };
        h_flex()
            .items_center()
            .gap_1()
            .child(Button::new("grid-zoom-out").ghost().xsmall()
                .icon(Icon::new(IconName::Minus))
                .disabled(value <= min)
                .tooltip("Smaller thumbnails (−)")
                .on_click(cx.listener(move |app, _, window, cx| {
                    set(app, value - 16., window, cx)
                })))
            .child(div().id("thumbnail-size").w(px(if compact { 72. } else { 112. }))
                .child(Slider::new(slider).accessibility_label("Thumbnail size"))
                .on_click(cx.listener(move |app, event: &gpui_kit::ClickEvent, window, cx| {
                    if event.click_count() == 2 {
                        set(app, default, window, cx);
                    }
                })))
            .child(Button::new("grid-zoom-in").ghost().xsmall()
                .icon(Icon::new(IconName::Plus))
                .disabled(value >= max)
                .tooltip("Larger thumbnails (+)")
                .on_click(cx.listener(move |app, _, window, cx| {
                    set(app, value + 16., window, cx)
                })))
            .child(
                Button::new("reset-thumbnail-size")
                    .ghost()
                    .xsmall()
                    .w(px(56.))
                    .label(format!("{value:.0} px"))
                    .tooltip("Reset thumbnail size")
                    .on_click(cx.listener(move |app, _, window, cx| {
                        set(app, default, window, cx);
                    })),
            )
            .into_any_element()
    }

    /// Rebuild the virtual list only when its geometry changes.
    fn set_grid_layout(&mut self, cols: usize, cell: f32) {
        let cols = cols.clamp(1, 64);
        if cols != self.grid_cols || cell != self.grid_cell {
            self.grid_cols = cols;
            self.grid_cell = cell;
            self.rebuild_row_sizes();
        }
    }

    /// Clear the search box and show all items again.
    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(session) = self.active_vault() {
            session.search.update(cx, |state, cx| state.set_value("", window, cx));
            self.change_vault_view(VaultChange::Query(String::new()), cx);
            return;
        }
        self.search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        if !self.search_query.is_empty() {
            self.search_query.clear();
            self.apply_filter();
            cx.notify();
        }
    }

    /// Move the grid selection with the arrow keys (clamped, no row wrap).
    fn grid_move(&mut self, dx: isize, dy: isize, cx: &mut Context<Self>) {
        let cols = self.grid_cols.max(1) as isize;
        if let Some(vi) = self.current_vault {
            let len = self
                .vaults
                .get(vi)
                .and_then(|slot| slot.session.as_ref())
                .map(|session| session.items.len())
                .unwrap_or(0);
            if len == 0 {
                return;
            }
            let cur = self.selected_vault_item.unwrap_or(0).min(len - 1) as isize;
            let next = if dy != 0 {
                (cur + dy * cols).clamp(0, len as isize - 1)
            } else {
                let col = cur % cols;
                let new_col = (col + dx).clamp(0, cols - 1);
                (cur - col + new_col).clamp(0, len as isize - 1)
            } as usize;
            if self.selected_vault_item != Some(next) {
                self.selected_vault_item = Some(next);
                let selected_name = self.vaults.get(vi)
                    .and_then(|slot| slot.session.as_ref())
                    .and_then(|session| session.items.get(next))
                    .map(|item| item.name.clone());
                if let Some(name) = selected_name {
                    self.hovered_name = Some(name);
                }
                let row = next / self.grid_cols.max(1);
                self.scroll_handle
                    .scroll_to_item(row, gpui_kit::ScrollStrategy::Nearest);
                cx.notify();
            }
        } else {
            let len = self.files.len();
            if len == 0 {
                return;
            }
            let cur = self.selected.unwrap_or(0).min(len - 1) as isize;
            let next = if dy != 0 {
                (cur + dy * cols).clamp(0, len as isize - 1)
            } else {
                let col = cur % cols;
                let new_col = (col + dx).clamp(0, cols - 1);
                (cur - col + new_col).clamp(0, len as isize - 1)
            } as usize;
            if self.selected != Some(next) {
                let row = next / self.grid_cols.max(1);
                self.select(next, cx);
                self.scroll_handle
                    .scroll_to_item(row, gpui_kit::ScrollStrategy::Nearest);
                cx.notify();
            }
        }
    }

    /// Open the currently selected grid item (Enter / Space).
    pub(crate) fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(vi) = self.current_vault {
            let Some(idx) = self.selected_vault_item else {
                return;
            };
            let Some(item) = self
                .vaults
                .get(vi)
                .and_then(|slot| slot.session.as_ref())
                .and_then(|session| session.items.get(idx))
                .cloned()
            else {
                return;
            };
            if media::scan::is_supported_3d(Path::new(&item.name)) {
                self.open_vault_model_item(vi, idx, cx);
            } else {
                self.show_vault_image(vi, idx, window, cx);
            }
        } else if let Some(idx) = self.selected
            && idx < self.files.len()
        {
            self.open_viewer(idx, window, cx);
        }
    }

    fn apply_filter(&mut self) {
        let mut view: Vec<media::scan::MediaFile> = self.all_files.clone();
        match self.sort_key {
            SortKey::Name => view.sort_by_cached_key(|file| file.display_name().to_lowercase()),
            SortKey::Date => view.sort_by_key(|file| file.mtime),
            SortKey::Size => view.sort_by_key(|file| file.size),
            SortKey::Type => view.sort_by(|a, b| {
                let ea = a.extension().unwrap_or_default();
                let eb = b.extension().unwrap_or_default();
                ea.cmp(&eb).then_with(|| {
                    a.display_name()
                        .to_lowercase()
                        .cmp(&b.display_name().to_lowercase())
                })
            }),
        }
        if !self.sort_asc {
            view.reverse();
        }
        if !self.search_query.is_empty() {
            let q = self.search_query.clone();
            view.retain(|f| f.display_name().to_lowercase().contains(&q));
        }
        let today = dates::today();
        match self.source_filter {
            SourceFilter::All => {}
            SourceFilter::Favorites => view.retain(|file| {
                inspector_preferences::path_set_contains(
                    &self.inspector_preferences.favorite_paths,
                    &file.path,
                )
            }),
            SourceFilter::Hidden => view.retain(|file| {
                inspector_preferences::path_set_contains(
                    &self.inspector_preferences.hidden_paths,
                    &file.path,
                )
            }),
            SourceFilter::Date(category) => view.retain(|file| {
                if !media::scan::is_supported_image(&file.path) {
                    return false;
                }
                let key = inspector_preferences::path_key(&file.path);
                let Some(capture) = self.capture_dates.get(&key) else {
                    return false;
                };
                dates::matches(category, *capture, today)
            }),
        }
        if self.source_filter != SourceFilter::Hidden
            && !self.display.show_hidden
            && !self.inspector_preferences.hidden_paths.is_empty()
        {
            view.retain(|file| {
                !inspector_preferences::path_set_contains(
                    &self.inspector_preferences.hidden_paths,
                    &file.path,
                )
            });
        }
        if let Some(filter) = &self.people.filter {
            view.retain(|f| filter.paths.contains(&faces::index::path_key(&f.path)));
        }
        self.files = Rc::new(view);
        self.rebuild_row_sizes();
        if let Some(i) = self.selected
            && i >= self.files.len()
        {
            self.selected = None;
            self.meta_cache = None;
            self.meta_created = None;
        }
    }

    /// Change the sort key (setting its natural direction if the key changed).
    fn set_sort_key(&mut self, key: SortKey, cx: &mut Context<Self>) {
        if self.current_vault.is_some() {
            self.change_vault_view(VaultChange::Sort(key), cx);
        } else if self.sort_key != key {
            self.sort_key = key;
            self.sort_asc = key.default_asc();
            self.apply_filter();
            self.scroll_handle
                .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// Flip the sort direction.
    fn reverse_sort(&mut self, cx: &mut Context<Self>) {
        if self.current_vault.is_some() {
            self.change_vault_view(VaultChange::Reverse, cx);
            return;
        }
        self.sort_asc = !self.sort_asc;
        self.apply_filter();
        self.scroll_handle
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        cx.notify();
    }

    /// Remove a folder from the left pane. If it was the current folder, the
    /// next folder (or none) becomes current and the grid reloads.
    fn remove_folder(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.folders.len() {
            return;
        }
        self.insights.open = false;
        self.stage_folder_removal(index, cx);
        self.folders.remove(index);
        let was_current = self.current_folder == Some(index);
        self.current_folder = match self.current_folder {
            Some(current) if current == index => {
                if self.folders.is_empty() {
                    None
                } else {
                    Some(current.min(self.folders.len() - 1))
                }
            }
            Some(current) if current > index => Some(current - 1),
            other => other,
        };
        if was_current {
            self.load_current_folder(cx);
        }
        self.source_filter = SourceFilter::All;
        self.source_selection = self
            .current_folder
            .map(|index| source_tree::folder_tree_id(index, &self.folders[index]))
            .unwrap_or_else(|| source_tree::filter_tree_id(SourceFilter::All));
        self.rebuild_source_tree(cx);
        cx.notify();
    }

    fn select_folder(&mut self, index: usize, cx: &mut Context<Self>) {
        self.insights.open = false;
        if self.current_folder != Some(index)
            || self.current_vault.is_some()
            || self.source_filter != SourceFilter::All
        {
            self.vault_focus_pending = self.current_vault.is_some();
            self.current_vault = None;
            self.selected_vault_item = None;
            self.selected = None;
            self.meta_cache = None;
            self.meta_created = None;
            self.current_folder = Some(index);
            self.source_filter = SourceFilter::All;
            self.source_selection = source_tree::folder_tree_id(index, &self.folders[index]);
            self.load_current_folder(cx);
            self.scroll_handle.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            self.reveal_sources_for_opened_item(cx);
            cx.notify();
        }
    }
}

impl Focusable for PhotosApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl PhotosApp {
    fn render_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if std::mem::take(&mut self.command_palette.focus_pending) {
            if self.command_palette.open {
                self.command_palette
                    .input
                    .update(cx, |state, cx| state.focus(window, cx));
            } else {
                self.focus_handle.focus(window, cx);
            }
        }
        if self.active_section == ai_browser::Section::People {
            return self.render_people_workspace(window, cx);
        }
        if std::mem::take(&mut self.vault_focus_pending) {
            if self.vault_prompt.is_some() {
                self.vault_password.update(cx, |state, cx| state.focus(window, cx));
            } else {
                // Restore the keyboard route (including ⌘F) after dropping the prompt.
                self.focus_handle.focus(window, cx);
            }
        }
        let vault_mode = self.active_section == ai_browser::Section::AiBrowser;
        if vault_mode && self.ai_browser.library.active {
            return self.render_model_library(window, cx);
        }
        if vault_mode && self.ai_browser.show_downloads {
            let downloads = self.render_ai_downloads(window, cx);
            return self.render_shell(downloads, window, cx);
        }
        if vault_mode && self.ai_browser.detail.open {
            let is_video = self
                .ai_browser
                .selected_result
                .and_then(|i| self.ai_browser.results.get(i))
                .is_some_and(|r| matches!(r.resource, ai_search::Resource::Video));
            if is_video {
                if let Some(detail) = self.render_video_detail(window, cx) { return detail; }
                self.ai_browser.detail.open = false;
                self.stop_video();
            } else {
                if let Some(detail) = self.render_model_detail(window, cx) { return detail; }
                self.ai_browser.detail.open = false;
            }
        }
        let mut panel_prefs = self.display.panels;
        if vault_mode {
            panel_prefs.collapsed = true;
        }
        let rail_progress = self.rail_progress(window, cx);
        let layout = panel_prefs.layout_with_rail(
            window.viewport_size().width.as_f32(),
            panel_prefs.activity_rail_width(window.viewport_size().width.as_f32()) * rail_progress,
        );
        // Stable value transition so opening/closing the right pane is smooth
        // (and reversible mid-flight), with the grid resizing alongside it.
        let meta_progress = gpui_kit::base::transition(
            "meta-panel-progress",
            if layout.inspector { 1_f32 } else { 0_f32 },
            gpui_kit::base::Transition::new(Duration::from_millis(META_ANIM_MS))
                .ease(ease_in_out_cubic),
            window,
            cx,
        );
        let sources_target = if self.display.panels.collapsed { 0_f32 } else { 1_f32 };
        let sources_progress = if vault_mode {
            0_f32
        } else {
            gpui_kit::base::transition(
                "sources-panel-progress",
                sources_target,
                gpui_kit::base::Transition::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                    .ease(ease_in_out_cubic),
                window,
                cx,
            )
        };
        let anim_inspector_width = layout.inspector_width * meta_progress;
        let sources_adjust = if vault_mode {
            0_f32
        } else {
            layout.source_width * (sources_target - sources_progress)
        };
        let grid_layout = panels::Layout {
            grid_width: (layout.grid_width
                + sources_adjust
                + layout.inspector_width * (layout.inspector as u8 as f32 - meta_progress))
                .max(1.),
            ..layout
        };
        let (inspector_width, reveal) = if self.gallery_open() {
            let progress = self.gallery_inspector_progress(window, cx);
            if progress <= 0. {
                return self.render_gallery(None, window, cx);
            }
            let vp = window.viewport_size();
            (self.display.gallery_size.constrained(vp.width.as_f32(), vp.height.as_f32()).inspector, progress)
        } else {
            (layout.inspector_width, 1.)
        };
        let model_cards = vault_mode && self.ai_browser.models_visible();
        let label_h = self.label_height();
        // Shared folder, vault and Discover grids respond to available space.
        // The offline Model Library has a separate renderer and size slider.
        let (cell, desired_cols, grid_inset) = {
            let cols = panels::responsive_grid_columns(grid_layout.grid_width);
            let (cell, inset) = grid_layout.fixed_grid_metrics(cols, GAP);
            (cell, cols, inset)
        };
        let card_h = if model_cards { (cell * 4. / 3.).round() + 76. } else {cell + label_h};
        let row_h = px(card_h + GAP);
        let total_items = self.files.len();
        let window_w = px(layout.width);
        let window_h = window.viewport_size().height;
        let dark = cx.theme().mode.is_dark();

        // Cards resize smoothly while the responsive column count changes.
        self.set_grid_layout(desired_cols, cell);
        let grid_cols = self.grid_cols;
        if std::mem::take(&mut self.reveal_selection) {
            let selected = if vault_mode { self.ai_browser.selected_result } else if self.current_vault.is_some() { self.selected_vault_item } else { self.selected };
            if let Some(index) = selected {
                let scroll = if vault_mode { &self.ai_browser.grid_scroll } else { &self.scroll_handle };
                scroll.scroll_to_item(index / grid_cols, gpui_kit::ScrollStrategy::Nearest);
            }
        }

        // ── Toolbar ──
        // The metadata-panel toggle sits on the grid/panel divider, so we need
        // the window width and the panel width.
        let right_w = px(anim_inspector_width);
        let mut count_label = if vault_mode {
            if let Some(secs) = self.ai_browser.retry_remaining {
                if self.ai_browser.results.is_empty() {
                    format!("Rate limited · retrying in {secs}s")
                } else {
                    format!(
                        "{} · retrying in {secs}s",
                        self.ai_browser.loaded()
                    )
                }
            } else if self.ai_browser.loading && self.ai_browser.results.is_empty() {
                if self.ai_browser.search_query.trim().is_empty() {
                    format!("Loading {}…", self.ai_browser.browse.label().to_lowercase())
                } else {
                    "Searching CivitAI…".to_string()
                }
            } else if self.ai_browser.results.is_empty() {
                "No results".to_string()
            } else if self.ai_browser.error.is_some() {
                format!("{} · page failed", self.ai_browser.loaded())
            } else if self.ai_browser.loading_more {
                format!("{} · loading more…", self.ai_browser.loaded())
            } else {
                self.ai_browser.loaded()
            }
        } else if self.dates_loading && self.active_date_category().is_some() {
            "Reading capture dates…".to_string()
        } else if let Some(session) = self.active_vault() {
            session.items.count_label()
        } else if self.current_vault.is_some() {
            "Locked".to_string()
        } else if self.scanning {
            "Scanning folder…".to_string()
        } else if self.search_query.is_empty() && total_items == self.all_files.len() {
            format!("{} items", total_items)
        } else {
            format!("{} of {} items", total_items, self.all_files.len())
        };
        if !vault_mode && !self.dates_loading && self.active_date_category().is_some() {
            let unreadable = self.date_unreadable_count();
            if unreadable > 0 {
                count_label.push_str(&format!(" · {unreadable} unreadable"));
            }
        }

        let compact = window_w.as_f32() < 680.;
        let (sort_key_now, ascending) = self.active_vault()
            .map(|session| (session.items.key, session.items.asc))
            .unwrap_or((self.sort_key, self.sort_asc));
        let sort_weak = cx.entity().downgrade();
        let sort_button = Button::new("sort-menu")
            .outline()
            .small()
            .icon(Icon::new(if ascending {
                IconName::SortAscending
            } else {
                IconName::SortDescending
            }))
            .label(sort_key_now.label())
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for key in SortKey::ALL {
                    let weak = sort_weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(key.label())
                            .checked(key == sort_key_now)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |app, cx| app.set_sort_key(key, cx)).ok();
                            }),
                    );
                }
                let weak = sort_weak.clone();
                menu = menu.separator().item(
                    PopupMenuItem::new("Reverse order").on_click(move |_, _, cx| {
                        weak.update(cx, |app, cx| app.reverse_sort(cx)).ok();
                    }),
                );
                menu
            });

        let source_title = if vault_mode {
            "AI Browser".to_string()
        } else if let Some(slot) = self.current_vault.and_then(|i| self.vaults.get(i)) {
            slot.name.clone()
        } else {
            self.current_folder
                .and_then(|i| self.folders.get(i))
                .map(|path| path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned())
                .unwrap_or_else(|| "PrismVault".into())
        };
        let search_width = if self.display.separate_search { SEARCH_W.min(layout.width - 128.) } else {
            (window_w.as_f32() - 520.).clamp(100., SEARCH_W)
        };
        let mut sort_button = Some(sort_button);
        let mut vault_search_controls = |app: &mut PhotosApp, cx: &mut Context<PhotosApp>| {
            let sort_button = sort_button.take()?;
            app.active_search().map(|search| {
                h_flex().gap_2().items_center()
                    .child(div().w(px(search_width)).child(Input::new(search)
                        .cleanable(true).prefix(Icon::new(IconName::Search)
                            .with_size(px(14.)).text_color(cx.theme().muted_foreground))))
                    .child(sort_button)
                    .into_any_element()
            })
        };
        let ai_bar_search_width = (window_w.as_f32() - 830.).clamp(245., SEARCH_W + 110.);
        let mut search_controls = if vault_mode {
            None
        } else {
            let people_chip = self.people.filter.as_ref().map(|filter| {
                let label = filter.label.clone();
                Button::new("people-filter-clear")
                    .outline()
                    .small()
                    .icon(Icon::new(IconName::User))
                    .label(format!("Person: {label}"))
                    .tooltip("Show all items in this folder")
                    .on_click(cx.listener(|app, _, _, cx| app.clear_people_filter(cx)))
            });
            vault_search_controls(self, cx).map(|row| {
                h_flex()
                    .gap_2()
                    .items_center()
                    .children(people_chip)
                    .child(row)
                    .into_any_element()
            })
        };
        let search_bar = if !vault_mode && self.display.separate_search {
            search_controls.take().map(|controls| {
                h_flex().w_full().justify_center().py_1().border_b_1()
                    .border_color(cx.theme().border).child(controls)
            })
        } else { None };
        let ai_content_bar = vault_mode.then(|| -> gpui_kit::AnyElement {
            if let Some(view) = self.ai_browser.feed_view.clone() {
                let loading = self.ai_browser.loading
                    || self.ai_browser.retry_remaining.is_some();
                return h_flex()
                    .w_full()
                    .justify_center()
                    .flex_wrap()
                    .flex_shrink_0()
                    .py_1()
                    .px_4()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        Button::new("feed-viewer-back")
                            .small()
                            .outline()
                            .icon(Icon::new(IconName::ChevronLeft))
                            .label("Back")
                            .tooltip("Return to the previous AI Browser search")
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.close_feed_view(window, cx)
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(view.title()),
                    )
                    .child(
                        Button::new("feed-viewer-refresh")
                            .small()
                            .outline()
                            .label(if self.ai_browser.error.is_some() {
                                "Retry"
                            } else {
                                "Refresh"
                            })
                            .disabled(loading)
                            .on_click(cx.listener(|app, _, _, cx| app.start_ai_search_now(cx))),
                    )
                    .into_any_element();
            }
            let selected = match self.ai_browser.browse {
                ai_search::BrowseTab::Models => 0,
                ai_search::BrowseTab::Images => 1,
                ai_search::BrowseTab::Videos => 2,
            };
            h_flex()
                .w_full()
                .justify_center()
                .flex_wrap()
                .flex_shrink_0()
                .py_1()
                .px_4()
                .gap_2()
                .items_center()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    TabBar::new("ai-browse-tabs")
                        .segmented()
                        .selected_index(selected)
                        .on_click(cx.listener(|app, ix: &usize, window, cx| {
                            let next = match *ix {
                                0 => ai_search::BrowseTab::Models,
                                1 => ai_search::BrowseTab::Images,
                                _ => ai_search::BrowseTab::Videos,
                            };
                            app.select_ai_browse_tab(next, window, cx);
                        }))
                        .child(Tab::new().label("Models"))
                        .child(Tab::new().label("Images"))
                        .child(Tab::new().label("Videos")),
                )
                .child(self.ai_search_controls(cx, ai_bar_search_width))
                .into_any_element()
        });
        let top_bar = gpui_kit::component::toolbar::Toolbar::new("main-toolbar");
        #[cfg(not(target_os = "macos"))]
        let top_bar = top_bar.child(self.activity_toggle(cx));
        let top_bar = top_bar
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(if vault_mode {
                Button::new("ai-downloads").small().outline()
                    .icon(Icon::new(gpui_kit::assets::IconName::Download))
                    .label(if self.ai_browser.running {"Downloading…"} else {"Media downloads"})
                    .on_click(cx.listener(|app,_,_,cx| {app.ai_browser.show_downloads=true;cx.notify();}))
            } else {
                Button::new("open-folder")
                    .small()
                    .primary()
                    .icon(Icon::new(IconName::FolderOpen))
                    .label(if compact { "" } else { "Open" })
                    .tooltip_with_action(
                        if edition::is_store() { "Open folder or vault" } else { "Open folder, vault or model record" },
                        &OpenFolder,
                        None,
                    )
                    .on_click(cx.listener(|app, _, window, cx| app.open(window, cx)))
            })
            .children(vault_mode.then(|| Button::new("open-record").small().ghost()
                .icon(Icon::new(IconName::FolderOpen)).label(if compact {""} else {"Open record…"})
                .tooltip("Open an offline .assetvault.json model record")
                .on_click(cx.listener(|app,_,_,cx|app.pick_model_record(cx)))))
            .content(if vault_mode {
                if self.ai_browser.detail.forward.is_some() {
                    Button::new("model-forward").small().ghost().label("Forward →")
                        .tooltip("Return to the gallery")
                        .on_click(cx.listener(|app,_,window,cx| {app.focus_handle.focus(window,cx);app.model_forward(cx);})).into_any_element()
                } else { div().into_any_element() }
            } else {
                let weak = cx.entity().downgrade();
                Button::new("new-menu")
                    .outline()
                    .icon(Icon::new(IconName::Plus))
                    .label(if compact { "" } else { "New" })
                    .tooltip_with_action("New Vault", &NewVault, None)
                    .dropdown_menu(move |menu, _, _| {
                        let vault_weak = weak.clone();
                        let folder_weak = weak.clone();
                        menu.item(
                            PopupMenuItem::new("New Vault…").on_click(move |_, _, cx| {
                                vault_weak
                                    .update(cx, |app, cx| app.begin_new_vault(cx))
                                    .ok();
                            }),
                        )
                        .item(
                            PopupMenuItem::new("New Folder…").on_click(move |_, _, cx| {
                                folder_weak
                                    .update(cx, |app, cx| app.new_folder(cx))
                                    .ok();
                            }),
                        )
                    })
                    .into_any_element()
            })
            .content(if vault_mode { self.ai_mode_tabs(cx) } else {
                div().flex_1().min_w_0().overflow_hidden().text_ellipsis()
                    .text_center().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(source_title.clone()).into_any_element()
            })
            .content(h_flex().items_center().children(search_controls))
            .content({
                let weak = cx.entity().downgrade();
                let display = self.display;
                Button::new("display-options").ghost().small()
                    .icon(Icon::new(gpui_kit::assets::IconName::SlidersHorizontal))
                    .tooltip("Display Options")
                    .dropdown_menu(move |mut menu, _, _| {
                        let mut display = display;
                        for (label, field) in settings::GRID_OPTIONS {
                            let weak = weak.clone();
                            menu = menu.item(PopupMenuItem::new(label).checked(*field(&mut display))
                                .on_click(move |_, _, cx| {
                                    weak.update(cx, |app, cx| app.toggle_display(field, cx)).ok();
                                }));
                        }
                        let weak = weak.clone();
                        menu.separator().item(PopupMenuItem::new("Settings…")
                            .on_click(move |_, window, cx| {
                                weak.update(cx, |app, cx| app.show_settings(window, cx)).ok();
                            }))
                    })
            });
        #[cfg(not(target_os = "macos"))]
        let top_bar = top_bar
            .children((!vault_mode).then(|| self.metadata_toggle(layout.inspector, cx)));
        // ── Left panel: animated GPUI-kit Tree sections ──
        let mut sections = v_flex().w_full();
        for title in source_tree::SOURCE_SECTIONS {
            sections = sections.child(self.render_source_section(title, window, cx));
        }
        let mut left_panel = v_flex()
            .w(px(layout.source_width))
            .flex_shrink_0()
            .h_full()
            .child(
                div()
                    .id("source-sections-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.source_scroll_handle)
                    .scrollbar(&self.source_scroll_handle, ScrollbarAxis::Vertical)
                    .child(sections),
            );
        left_panel = left_panel.child(
            div()
                .border_t_1()
                .border_color(cx.theme().border)
                .p_2()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child({
                            let weak = cx.entity().downgrade();
                            Button::new("sidebar-new")
                                .ghost()
                                .xsmall()
                                .flex_shrink_0()
                                .icon(Icon::new(IconName::Plus).with_size(px(14.)))
                                .accessibility_label("New")
                                .tooltip("New chapter, person, group, location or source")
                                .dropdown_menu(move |menu, _, _| {
                                    source_tree::source_creation_menu(menu, weak.clone())
                                })
                        })
                        .child(self.render_selected_source_progress(cx)),
                ),
        );

        // Width follows the shared progress so the responsive grid scales
        // continuously with the source panel instead of snapping.
        let panel_anim = div()
            .relative()
            .flex_shrink_0()
            .h_full()
            .overflow_hidden()
            .border_r_1()
            .border_color(if sources_progress > 0.001 {
                cx.theme().border
            } else {
                cx.theme().transparent
            })
            .w(px(layout.source_width * sources_progress))
            .child(left_panel)
            .children(
                (!self.display.panels.collapsed && sources_progress >= 0.999).then(|| {
                    self.resize_handle(panels::Panel::Grid(panels::Side::Sources), cx)
                }),
            );

        if self.insights.open {
            return insights::render_workspace(self, panel_anim, window, cx);
        }

        // ── Right panel: metadata (File / EXIF tabs) ──
        // Read/compute the EXIF lines lazily for the current file.
        if !vault_mode {
            self.ensure_vault_meta(cx);
            self.ensure_meta_lines();
        }
        // The online inspector must never inherit a local selection or GPS map.
        let local_vault = self.current_vault.filter(|_| !vault_mode);
        let meta_index = self.meta_index();
        let meta_file = if self.current_vault.is_some() || vault_mode {
            None
        } else {
            meta_index.map(|i| self.files[i].clone())
        };
        let vault_sel: Option<(String, VaultItem, Vec<String>)> =
            local_vault.and_then(|vi| {
                let slot = self.vaults.get(vi)?;
                let session = slot.session.as_ref()?;
                let item = session.items.get(self.selected_vault_item?)?.clone();
                let lines = session
                    .meta
                    .as_ref()
                    .filter(|(id, _)| *id == item.id)
                    .map(|(_, lines)| lines.clone())
                    .unwrap_or_default();
                Some((slot.path.to_string_lossy().to_string(), item, lines))
            });
        let selected_point: Option<media::geo::GeoPoint> = if let Some((vi, id)) = local_vault
            .zip(self.selected_vault_item)
            .and_then(|(vi, si)| {
                let slot = self.vaults.get(vi)?;
                let session = slot.session.as_ref()?;
                Some((vi, session.items.get(si)?.id))
            })
        {
            self.vault_location_cached(vi, &id)
        } else {
            meta_file.as_ref().and_then(|file| {
                self.location_cache
                    .get(file.path.as_path())
                    .copied()
                    .flatten()
            })
        };

        // Build the metadata entries for the active tab; rendered as a
        // two-column table (double-click a row copies its value).
        let mut entries: Vec<MetaEntry> = Vec::new();
        let mut message: Option<String> = None;
        let favorite_file = meta_file.clone();
        let favorite_item = vault_sel.as_ref().map(|(_, item, _)| item.clone());
        let tag_source = if !vault_mode && self.meta_tab == 2 {
            if let Some((_, item, _)) = &vault_sel {
                Some(tags::TagSource::Vault(item.id))
            } else {
                meta_file
                    .as_ref()
                    .map(|file| tags::TagSource::File(file.path.clone()))
            }
        } else {
            None
        };
        if let Some(source) = tag_source.clone() {
            self.ensure_tags_for(source, cx);
        }
        let ai_selected: Option<ai_search::AiResult> = if vault_mode {
            self.ai_browser
                .selected_result
                .and_then(|i| self.ai_browser.results.get(i))
                .cloned()
        } else {
            None
        };
        let inspecting_item = meta_file.is_some() || vault_sel.is_some();
        let property_people_rows = if self.meta_tab == 3 && !vault_mode {
            Some(self.render_property_people(
                meta_file.as_ref(),
                vault_sel.as_ref(),
                window,
                cx,
            ))
        } else {
            None
        };
        let mut ai_media_tags: Option<ai_browser::MediaTags> = None;
        if let Some(result) = &ai_selected {
            self.request_ai_media_tags(result, cx);
            let site = self.display.ai_site;
            let ratings = self.display.ai_ratings;
            let media_tags = self.ai_browser.media_tags_state(site, ratings, result).cloned();
            entries = result.inspector_rows(self.ai_browser.version_index, media_tags.as_ref());
            ai_media_tags = media_tags;
        } else if vault_mode {
            entries.push(MetaEntry::Heading("Civitai".into()));
            entries.push(MetaEntry::Row("Loaded".into(), self.ai_browser.results.len().to_string()));
            entries.push(MetaEntry::Heading(if model_cards {"Select a model to inspect its versions and files."} else {"Select a result to see its details."}.into()));
        } else {
        match (self.meta_tab, &meta_file, vault_sel) {
            (_, _, Some((vault_path, item, lines))) => match self.meta_tab {
                0 => {
                    entries = inspector::FileDetails {
                        name: item.name.clone(),
                        size: item.size,
                        dimensions: self.current_vault.and_then(|i| self.vaults.get(i)?.session.as_ref()?.dimensions),
                        lines: &lines,
                        ai: self.current_vault.and_then(|i| self.vault_ai_cached(i, &item.id)),
                        point: selected_point,
                        added: (item.added_at > 0)
                            .then(|| std::time::UNIX_EPOCH + Duration::from_secs(item.added_at)),
                        created: None,
                        modified: std::time::UNIX_EPOCH + Duration::from_secs(item.mtime),
                        storage: ("Vault", vault_path),
                    }.entries(self.display.clock_24h);
                }
                2 => {
                    entries = tag_source
                        .as_ref()
                        .map(|source| self.tag_entries_for(source))
                        .unwrap_or_else(|| vec![MetaEntry::Message("Select an image to see model tags.".into())]);
                }
                _ => {
                    if lines.is_empty() {
                        message = Some("Reading metadata…".to_string());
                    } else {
                        let is_err = lines.len() == 1
                            && (lines[0].starts_with("Unable to read image metadata")
                                || lines[0].starts_with("Unable to decrypt item"));
                        if is_err {
                            message = Some(lines[0].clone());
                        } else {
                            entries.extend(exif_entries(lines, selected_point.is_some()));
                        }
                    }
                }
            },
            (_, None, None) => {
                if let Some(session) = self.current_vault.and_then(|i| self.vaults.get(i))
                    .and_then(|slot| slot.session.as_ref()) {
                    entries = session.overview.entries(source_title, true);
                } else if self.current_vault.is_some() {
                    message = Some("Unlock this vault to see its overview.".into());
                } else if self.current_folder.is_none() {
                    message = Some("Open a folder or vault to see its overview.".into());
                } else if self.scanning {
                    message = Some("Scanning folder…".into());
                } else {
                    entries = self.folder_overview.entries(source_title, false);
                }
            }
            (0, Some(file), None) => {
                entries = inspector::FileDetails {
                    name: file.display_name(),
                    size: file.size,
                    dimensions: self.meta_dimensions,
                    lines: self.meta_cache.as_ref().map_or(&[], |(_, lines)| lines.as_slice()),
                    ai: self.ai_cache.get(&file.path).copied(),
                    point: selected_point,
                    added: self
                        .added_cache
                        .get(&file.path)
                        .copied()
                        .or_else(|| media::cache::added_time(&file.path)),
                    created: self.meta_created,
                    modified: file.mtime,
                    storage: (
                        "Path",
                        crate::fsutil::display_os_str(file.path.as_os_str()),
                    ),
                }.entries(self.display.clock_24h);
            }
            (2, Some(_), None) => {
                entries = tag_source
                    .as_ref()
                    .map(|source| self.tag_entries_for(source))
                    .unwrap_or_else(|| vec![MetaEntry::Message("Select an image to see model tags.".into())]);
            }
            (_, Some(_), None) => {
                // EXIF tab
                let lines = self
                    .meta_cache
                    .as_ref()
                    .map(|(_, l)| l.clone())
                    .unwrap_or_default();
                let is_message = lines.is_empty()
                    || (lines.len() == 1
                        && (lines[0].starts_with("Unable to read image metadata")
                            || lines[0].starts_with("No image metadata found")));
                if is_message {
                    let raw = lines.first().cloned().unwrap_or_default();
                    if raw.starts_with("Unable to read image metadata")
                        && !raw.contains("No Exif data found")
                    {
                        message = Some(raw);
                    } else {
                        entries.extend(exif_entries(Vec::new(), selected_point.is_some()));
                    }
                } else {
                    entries.extend(exif_entries(lines, selected_point.is_some()));
                }
            }
        }
        }

        if self.meta_tab == 2
            && inspecting_item
            && let Ok(text) = self.current_image_text(favorite_file.as_ref(), favorite_item.as_ref())
        {
            if !text.caption.is_empty() {
                entries.push(MetaEntry::Heading("Image text".into()));
                entries.push(MetaEntry::Row("Caption".into(), text.caption));
            }
            if !text.keywords.is_empty() {
                entries.push(MetaEntry::Heading("Keywords".into()));
                entries.push(MetaEntry::Row(
                    "Keywords".into(),
                    text.keywords.into_iter().collect::<Vec<_>>().join(", "),
                ));
            }
        }

        if property_people_rows.is_some() {
            entries.clear();
            message = None;
        }
        let copy_metadata = if inspecting_item || ai_selected.is_some() {
            self.copy_all_metadata(&entries, cx)
        } else { None };
        let mut meta_rows: Vec<gpui_kit::AnyElement> = Vec::new();
        if self.meta_tab == 2 && inspecting_item {
            meta_rows.push(
                self.image_text_edit_button(favorite_file.clone(), favorite_item.clone(), cx)
                    .into_any_element(),
            );
        }
        if let Some(msg) = message {
            meta_rows.push(
                div()
                    .w_full()
                    .py(px(4.))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(msg)
                    .into_any_element(),
            );
        }
        let mut row_ix = 0usize;
        let clock_progress = clock::roll_progress("meta-clock", self.display.clock_24h, window, cx);
        let mut heading_ix = 0usize;
        let mut sections = Vec::new();
        let mut current_section: Option<(String, usize, bool)> = None;
        for entry in entries {
            match entry {
                MetaEntry::Message(msg) => {
                    meta_rows.push(
                        div()
                            .w_full()
                            .py(px(4.))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(msg)
                            .into_any_element(),
                    );
                }
                MetaEntry::Heading(title) => {
                    let ix = heading_ix;
                    let first = heading_ix == 0;
                    heading_ix += 1;
                    if let Some((previous_title, previous_ix, previous_first)) = current_section.take() {
                        sections.push(inspector::MetaSection {
                            title: previous_title,
                            index: previous_ix,
                            first: previous_first,
                            rows: std::mem::take(&mut meta_rows),
                        });
                    }
                    current_section = Some((title, ix, first));
                }
                MetaEntry::Row(label, value) => {
                    let ix = row_ix;
                    row_ix += 1;
                    if label == "Creator"
                        && let Some(result) = &ai_selected
                        && !result.username.is_empty()
                    {
                        let clicked = result.username.clone();
                        meta_rows.push(
                            h_flex()
                                .w_full()
                                .items_start()
                                .gap_2()
                                .py(px(6.))
                                .child(
                                    div()
                                        .w(px(104.))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .id(gpui_kit::ElementId::NamedInteger(
                                            "ai-user-link".into(),
                                            ix as u64,
                                        ))
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(cx.theme().blue)
                                        .cursor_pointer()
                                        .hover(|style| style.underline())
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.open_user_viewer(clicked.clone(), window, cx)
                                        }))
                                        .child(value),
                                )
                                .into_any_element(),
                        );
                        continue;
                    }
                    if label == "Tags"
                        && let Some(ai_browser::MediaTags::Ready(tags)) = &ai_media_tags
                        && !tags.is_empty()
                    {
                        let tags = tags.clone();
                        let mut chips = h_flex().flex_1().min_w_0().flex_wrap().gap_1();
                        for (ti, tag) in tags.into_iter().enumerate() {
                            let clicked = tag.clone();
                            chips = chips.child(
                                div()
                                    .id(gpui_kit::ElementId::NamedInteger(
                                        "ai-tag-link".into(),
                                        ((ix as u64) << 16) | ti as u64,
                                    ))
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(10.))
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().blue)
                                    .cursor_pointer()
                                    .hover(|style| style.bg(cx.theme().border))
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.open_tag_viewer(clicked.clone(), window, cx)
                                    }))
                                    .child(tag.name),
                            );
                        }
                        meta_rows.push(
                            h_flex()
                                .w_full()
                                .items_start()
                                .gap_2()
                                .py(px(6.))
                                .child(
                                    div()
                                        .w(px(104.))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(chips)
                                .into_any_element(),
                        );
                        continue;
                    }
                    if label == "Name" && self.meta_tab == 0 && inspecting_item {
                        let item = favorite_item.as_ref();
                        let favorite = self.is_favorite(meta_file.as_ref(), item);
                        let file = favorite_file.clone();
                        let item = item.cloned();
                        let action = if favorite {
                            "Remove from favorites"
                        } else {
                            "Add to favorites"
                        };
                        meta_rows.push(
                            h_flex()
                                .id(("meta-row", ix))
                                .w_full()
                                .items_center()
                                .gap_2()
                                .py(px(6.))
                                .child(
                                    div()
                                        .w(px(104.))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_right()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .whitespace_normal()
                                        .child(value),
                                )
                                .child(
                                    Button::new("favorite-item")
                                        .small()
                                        .ghost()
                                        .icon(Icon::new(IconName::Heart).with_size(px(18.)))
                                        .text_color(if favorite {
                                            cx.theme().blue
                                        } else {
                                            cx.theme().muted_foreground
                                        })
                                        .tooltip(action)
                                        .accessibility_label(action)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.toggle_favorite(file.clone(), item.clone(), window, cx);
                                        })),
                                )
                                .into_any_element(),
                        );
                        continue;
                    }
                    if label == "Location" && let Some(point) = selected_point {
                        let copy_val = value.clone();
                        let copy_action = copy_val.clone();
                        meta_rows.push(
                            h_flex()
                                .id(("meta-row", ix))
                                .w_full()
                                .items_start()
                                .gap_2()
                                .py(px(6.))
                                .child(
                                    div()
                                        .w(px(104.))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_right()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .whitespace_normal()
                                                .child(value),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new(("map-overlay-action", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::new(IconName::Map))
                                                        .tooltip("Open map overlay")
                                                        .accessibility_label("Open map overlay")
                                                        .on_click(cx.listener(move |app, _, window, cx| {
                                                            cx.stop_propagation();
                                                            app.open_map_overlay(point, window, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("system-maps-action", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::new(IconName::ExternalLink))
                                                        .tooltip("Open in system Maps")
                                                        .accessibility_label("Open in system Maps")
                                                        .on_click(cx.listener(move |app, _, _, cx| {
                                                            cx.stop_propagation();
                                                            app.open_location_in_maps(point, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("copy-location-action", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::new(IconName::Copy))
                                                        .tooltip("Copy coordinates")
                                                        .accessibility_label("Copy coordinates")
                                                        .on_click(cx.listener(move |app, _, window, cx| {
                                                            cx.stop_propagation();
                                                            app.copy_metadata_text(copy_action.clone(), window, cx);
                                                        })),
                                                ),
                                        ),
                                )
                                .on_click(cx.listener(move |app, event: &gpui_kit::ClickEvent, window, cx| {
                                    if event.click_count() >= 2 {
                                        app.copy_metadata_text(copy_val.clone(), window, cx);
                                    }
                                }))
                                .into_any_element(),
                        );
                        continue;
                    }
                    if (label == "Path" || label == "Vault") && inspecting_item {
                        let path = PathBuf::from(&value);
                        let copy_val = value.clone();
                        let copy_action = copy_val.clone();
                        meta_rows.push(
                            h_flex()
                                .id(("meta-row", ix))
                                .w_full()
                                .items_start()
                                .gap_2()
                                .py(px(6.))
                                .child(
                                    div()
                                        .w(px(104.))
                                        .flex_shrink_0()
                                        .text_xs()
                                        .text_right()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_xs()
                                                .whitespace_normal()
                                                .child(value),
                                        )
                                        .child(
                                            h_flex()
                                                .gap_1()
                                                .child(
                                                    Button::new(("reveal-path-action", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::new(IconName::ExternalLink))
                                                        .tooltip("Reveal in file manager")
                                                        .accessibility_label("Reveal in file manager")
                                                        .on_click(cx.listener(move |_, _, _, cx| {
                                                            cx.stop_propagation();
                                                            cx.reveal_path(&path);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("copy-path-action", ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(Icon::new(IconName::Copy))
                                                        .tooltip("Copy path")
                                                        .accessibility_label("Copy path")
                                                        .on_click(cx.listener(move |app, _, window, cx| {
                                                            cx.stop_propagation();
                                                            app.copy_metadata_text(copy_action.clone(), window, cx);
                                                        })),
                                                ),
                                        ),
                                )
                                .on_click(cx.listener(move |app, event: &gpui_kit::ClickEvent, window, cx| {
                                    if event.click_count() >= 2 {
                                        app.copy_metadata_text(copy_val.clone(), window, cx);
                                    }
                                }))
                                .into_any_element(),
                        );
                        continue;
                    }
                    let copy_val = value.clone();
                    let rolling = clock::is_rolling(clock_progress, self.display.clock_24h)
                        && matches!(label.as_str(), "Added" | "Created" | "Modified");
                    let shown = match rolling.then(|| clock::split_time(&value)).flatten() {
                        // Wraps between words, as the plain text does.
                        Some((date, times)) => h_flex()
                            .flex_wrap()
                            .gap_x(px(3.))
                            .child(date.to_string())
                            .child(clock::roll(times, clock_progress, 12., 19., clock::Align::Left, window))
                            .child("UTC")
                            .into_any_element(),
                        None => value.into_any_element(),
                    };
                    meta_rows.push(
                        h_flex()
                            .id(("meta-row", ix))
                            .w_full()
                            .items_start()
                            .gap_2()
                            .py(px(6.))
                            .cursor_pointer()
                            .rounded(px(4.))
                            .hover(|style| style.bg(cx.theme().secondary))
                            .child(
                                div()
                                    .w(px(104.))
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_right()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .whitespace_normal()
                                    .text_color(cx.theme().foreground)
                                    .child(shown),
                            )
                            .on_click(cx.listener(move |app, event: &gpui_kit::ClickEvent, window, app_cx| {
                                if event.click_count() >= 2 {
                                    app.copy_metadata_text(copy_val.clone(), window, app_cx);
                                }
                            }))
                            .into_any_element(),
                    );
                }
            }
        }

        if let Some((title, index, first)) = current_section.take() {
            sections.push(inspector::MetaSection {
                title,
                index,
                first,
                rows: std::mem::take(&mut meta_rows),
            });
        }
        for section in sections {
            meta_rows.push(self.render_meta_section(section, window, cx));
        }
        if let Some(rows) = property_people_rows {
            meta_rows = rows;
        }

        let map_w = inspector_width as u32 - 24;
        let map_h = (((window_h.as_f32() - 76.0) * 0.5) - 104.0).clamp(140.0, 420.0) as u32;
        // A single retained transition reverses smoothly on rapid selection changes.
        // Anchor the strip to the bottom of a clipped slot so the overview moves
        // up with it. Remove the controls entirely when the slot closes.
        let show_tabs = inspecting_item || self.meta_tab == 3;
        let tab_height = gpui_kit::base::transition(
            "inspector-tab-height",
            if show_tabs { 48.0_f32 } else { 0.0 },
            gpui_kit::base::Transition::new(Duration::from_millis(150)),
            window,
            cx,
        );
        let right_panel = v_flex()
            .w(px(inspector_width))
            .flex_shrink_0()
            .h_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .children((!vault_mode && tab_height > 0.).then(|| {
                let tabs_width = (inspector_width - 16.).clamp(216., 288.);
                let tabs = TabBar::new("meta-tabs")
                    .segmented()
                    .w(px(tabs_width))
                    .selected_index(self.meta_tab)
                    .on_click(cx.listener(move |app, ix: &usize, _, cx| {
                        if inspecting_item || app.meta_tab == 3 {
                            app.meta_tab = *ix;
                            cx.notify();
                        }
                    }))
                    .child(inspector::meta_tab(0))
                    .child(inspector::meta_tab(1))
                    .child(inspector::meta_tab(2))
                    .child(inspector::meta_tab(3));
                div()
                    .relative()
                    .flex_shrink_0()
                    .h(px(tab_height))
                    .overflow_hidden()
                    .child(
                        div().absolute().bottom_0().w_full().p_2()
                            .flex()
                            .justify_center()
                            .border_b_1().border_color(cx.theme().border)
                            .child(tabs),
                    )
            }))
            .child(
                div()
                    .id(if vault_mode {"ai-details-scroll"} else if inspecting_item { "meta-scroll" } else { "overview-scroll" })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.meta_scroll_handle)
                    .scrollbar(&self.meta_scroll_handle, ScrollbarAxis::Vertical)
                    .p_3()
                    .child(v_flex().gap_2()
                        .children(copy_metadata)
                        .children(ai_selected.as_ref().and_then(|result|self.model_controls(result,cx)))
                        .children(meta_rows).into_any_element()),
            )
            .children(selected_point.map(|point| {
                let map_image = self.map_image(point, map_w, map_h, dark);
                v_flex()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .p_3()
                    .gap_2()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(map_h as f32))
                            .flex_shrink_0()
                            .rounded(px(6.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(match map_image {
                                Some(image) => div()
                                    .id("meta-map-open")
                                    .relative()
                                    .cursor_pointer()
                                    .on_click(cx.listener(
                                        move |app, _, window, cx| {
                                            app.open_map_overlay(point, window, cx)
                                        },
                                    ))
                                    .child(
                                        img(image)
                                            .id("meta-map")
                                            .w_full()
                                            .h(px(map_h as f32))
                                            .object_fit(gpui_kit::ObjectFit::Cover),
                                    )
                                    .child(map_scale_overlay(
                                        media::map::SPAN_DEG,
                                        map_h as f32,
                                        map_w as f32,
                                        dark,
                                    ))
                                    .child(map_north_overlay(dark))
                                    .into_any_element(),
                                None => div().into_any_element(),
                            }),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_color(cx.theme().foreground)
                                    .child(point.coords_text()),
                            )
                            .child(
                                Button::new("open-in-maps")
                                    .xsmall()
                                    .label("Open in Maps")
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.open_location_in_maps(point, cx);
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("Offline map · Natural Earth · click map to enlarge"),
                    )
                    .into_any_element()
            }));

        if self.gallery_open() {
            return self.render_gallery(Some((right_panel.into_any_element(), inspector_width * reveal)), window, cx);
        }
        let meta_panel_anim = div()
            .relative()
            .flex_shrink_0()
            .h_full()
            .overflow_hidden()
            .w(px(anim_inspector_width))
            .child(right_panel)
            .children(
                (layout.inspector && meta_progress >= 0.999).then(|| {
                    self.resize_handle(panels::Panel::Grid(panels::Side::Inspector), cx)
                }),
            );

        // ── Status bar ──
        // Keep the count and slider anchored while background work starts and stops.
        let progress_width = if window_w.as_f32() < 620. { 0. } else { 96. };
        let progress_el: gpui_kit::AnyElement = if self.processing && self.progress_visible && !self.scanning && !vault_mode {
            let frac =
                (self.process_done as f32 / self.process_total as f32).clamp(0.0, 1.0);
            h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(progress_width))
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(cx.theme().border)
                        .child(
                            div()
                                .h_full()
                                .w(px(progress_width * frac))
                                .rounded(px(3.))
                                .bg(cx.theme().blue),
                        ),
                )
                .child(
                    // Fixed-width, right-aligned, monospace digits so the
                    // numbers don't shift the layout to their left.
                    div()
                        .min_w(px(112.))
                        .flex()
                        .justify_end()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground)
                        .child(format!(
                            "{}/{}  {:>3}%",
                            self.process_done,
                            self.process_total,
                            (frac * 100.0).floor() as u32
                        )),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        };

        let bottom_bar = StatusBar::new()
            .left(
                h_flex().gap_2().child(self.activity_button(cx)).child(
                    Label::new(count_label)
                        .id("source-count-label")
                        .text_xs()
                        .text_color(cx.theme().secondary_foreground),
                ),
            )
            .child(progress_el)
            .right(if self.settings_open {
                div().into_any_element()
            } else {
                self.grid_zoom_controls(compact, cx)
            });
        #[cfg(target_os = "macos")]
        let bottom_bar = if self.navigation_glass_is_active() {
            bottom_bar.bg(cx.theme().transparent)
        } else {
            bottom_bar
        };

        // ── Grid ──
        // The virtual list indexes *rows*; each row renders up to COLUMNS cells.
        let files = self.files.clone();
        let grid = v_virtual_list(
            cx.entity(),
            "items",
            self.row_sizes.clone(),
            move |app, visible_range, _, cx| {
                let selected = app.selected;
                let cols = app.grid_cols;
                visible_range
                    .map(|row| {
                        let start = row * cols;
                        h_flex()
                            .w_full()
                            .h(row_h)
                            .gap(px(GAP))
                            .items_center()
                            .children(
                                (0..cols).filter_map(|col| {
                                    let index = start + col;
                                    files.get(index).map(|file| {
                                        let name = file.display_name();
                                        let hover_name = name.clone();
                                        let ext = file.extension().unwrap_or_default();
                                        let badge = if show_format_badge(cell, file.is_gif(), file.is_3d()) {
                                            if file.is_gif() {
                                                ext_badge("gif", app.display.formats)
                                            } else {
                                                ext_badge(&ext, app.display.formats)
                                            }
                                        } else {
                                            None
                                        };
                                        let (sdr_badge, hdr_badge) = dynamic_range_badges(
                                            app.hdr_cache.get(file.path.as_path()).copied().flatten(),
                                            app.display.formats,
                                            cell,
                                        );
                                        // Read the AI flag from the cache only — the
                                        // background processing pipeline fills it
                                        // (never run detection inside render).
                                        let is_ai = app
                                            .ai_cache
                                            .get(file.path.as_path())
                                            .copied()
                                            .unwrap_or(false);

                                        let is_selected = selected == Some(index);
                                        let mut card = div()
                                            .id(("cell", index))
                                            .relative()
                                            .w(px(cell))
                                            .h(px(card_h))
                                            .overflow_hidden()
                                            .rounded(px(CARD_RADIUS))
                                            .border_2()
                                            .border_color(if is_selected {
                                                cx.theme().blue
                                            } else {
                                                cx.theme().transparent
                                            })
                                            .cursor_pointer()
                                            .hover(move |style| {
                                                if is_selected { style } else { style.border_color(gpui_kit::rgba(0x2563eb88)) }
                                            })
                                            .on_click(cx.listener(move |app, event: &gpui_kit::ClickEvent, window, app_cx| {
                                                if event.click_count() >= 2 {
                                                    app.open_viewer(index, window, app_cx)
                                                } else {
                                                    app.select(index, app_cx)
                                                }
                                            }))
                                            // Image (absolute so its aspect ratio can't
                                            // stretch the cell)
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .h(px(cell))
                                                    .rounded(px(CARD_RADIUS - 2.))
                                                    .overflow_hidden()
                                                    .bg(cx.theme().secondary)
                                                    .child({
                                                        let thumb = app.startup_images.get(&file.path)
                                                            .cloned().map(img)
                                                            .or_else(|| app.thumb_ready.get(&file.path).cloned().map(img));
                                                        match thumb {
                                                            Some(image) => image
                                                                .id(("cell-thumb", index))
                                                                .absolute()
                                                                .inset_0()
                                                                .size_full()
                                                                .object_fit(app.thumbnail_fit())
                                                                .into_any_element(),
                                                            None => div()
                                                                .absolute()
                                                                .inset_0()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .child(
                                                                    Icon::new(IconName::Frame)
                                                                        .with_size(px(26.))
                                                                        .text_color(cx.theme().muted_foreground),
                                                                )
                                                                .into_any_element(),
                                                        }
                                                    }),
                                            );

                                        // SDR occupies the top-left; AI stacks below it.
                                        let ai_top = if sdr_badge.is_some() { 24. } else { 4. };
                                        if let Some((text, color)) = sdr_badge {
                                            card = card.child(
                                                div()
                                                    .absolute()
                                                    .top(px(4.))
                                                    .left(px(4.))
                                                    .px_1()
                                                    .rounded(px(3.))
                                                    .bg(color)
                                                    .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                    .text_xs()
                                                    .child(text),
                                            );
                                        }
                                        if app.display.ai && is_ai {
                                            card = card.child(
                                                div()
                                                    .absolute()
                                                    .top(px(ai_top))
                                                    .left(px(4.))
                                                    .px_1()
                                                    .rounded(px(3.))
                                                    .bg(ai_badge_bg())
                                                    .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                    .text_xs()
                                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                                    .child("AI"),
                                            );
                                        }

                                        // Location pin, bottom-left of the image.
                                        // Hovering the card expands the badge with
                                        // the coordinates.
                                        let mut pin_key: Option<String> = None;
                                        if let Some(point) = app
                                            .location_cache
                                            .get(file.path.as_path())
                                            .copied()
                                            .flatten()
                                            .filter(|_| app.display.gps)
                                        {
                                            let key = pin_hover_key_folder(&file.path);
                                            let expanded =
                                                app.hovered_pin.as_deref() == Some(key.as_str());
                                            card = card.child(pin_badge(
                                                label_h, expanded.then(|| point.short_text()),
                                            ));
                                            pin_key = Some(key);
                                        }

                                        // Type badge, top-right of the image.
                                        if let Some((text, color)) = badge {
                                            card = card.child(
                                                div()
                                                    .absolute()
                                                    .top(px(4.))
                                                    .right(px(4.))
                                                    .px_1()
                                                    .rounded(px(3.))
                                                    .bg(color)
                                                    .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                    .text_xs()
                                                    .child(text),
                                            );
                                        }

                                        // HDR badge, below the type badge on the right.
                                        if let Some((text, color)) = hdr_badge {
                                            card = card.child(
                                                div()
                                                    .absolute()
                                                    .top(px(24.))
                                                    .right(px(4.))
                                                    .px_1()
                                                    .rounded(px(3.))
                                                    .bg(color)
                                                    .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                    .text_xs()
                                                    .child(text),
                                            );
                                        }

                                        // Filename below the image.
                                        card = card.child(
                                            div()
                                                .w_full()
                                                .h(px(label_h))
                                                .px_1()
                                                .flex()
                                                .items_center()
                                                .overflow_hidden()
                                                .text_xs()
                                                .font_weight(if is_selected {
                                                    gpui_kit::FontWeight::BOLD
                                                } else {
                                                    gpui_kit::FontWeight::NORMAL
                                                })
                                                .text_color(cx.theme().foreground)
                                                .child(
                                                    Label::new(app.display.caption(&name))
                                                        .w_full()
                                                        .overflow_hidden()
                                                        .whitespace_normal()
                                                        .text_center()
                                                        .text_xs()
                                                        .font_weight(if is_selected {
                                                            gpui_kit::FontWeight::BOLD
                                                        } else {
                                                            gpui_kit::FontWeight::NORMAL
                                                        })
                                                        .text_color(cx.theme().foreground),
                                                ),
                                        );

                                        // Hover tracking: full filename hint + pin expansion.
                                        let hover_handle = cx.entity().downgrade();
                                        card = card.on_hover(move |hovered: &bool, _, cx| {
                                            let name = hover_name.clone();
                                            let key = pin_key.clone();
                                            hover_handle
                                                .update(cx, |app, cx| {
                                                    let mut changed = false;
                                                    if *hovered {
                                                        if app.hovered_name.as_deref()
                                                            != Some(name.as_str())
                                                        {
                                                            app.hovered_name = Some(name);
                                                            changed = true;
                                                        }
                                                        if let Some(key) = key
                                                            && app.hovered_pin.as_deref()
                                                                != Some(key.as_str())
                                                        {
                                                            app.hovered_pin = Some(key);
                                                            changed = true;
                                                        }
                                                    } else {
                                                        if app.hovered_name.as_deref()
                                                            == Some(name.as_str())
                                                        {
                                                            app.hovered_name = None;
                                                            changed = true;
                                                        }
                                                        if let Some(key) = key
                                                            && app.hovered_pin.as_deref()
                                                                == Some(key.as_str())
                                                        {
                                                            app.hovered_pin = None;
                                                            changed = true;
                                                        }
                                                    }
                                                    if changed {
                                                        cx.notify();
                                                    }
                                                })
                                                .ok();
                                        });

                                        let target = command_palette::ImageCardTarget::Folder {
                                            index,
                                            path: file.path.clone(),
                                            hidden: app.folder_image_hidden(&file.path),
                                        };
                                        let menu_app = cx.entity().downgrade();
                                        card.context_menu(move |menu, _, _| {
                                            command_palette::image_card_menu(
                                                menu,
                                                menu_app.clone(),
                                                target.clone(),
                                            )
                                        })
                                        .into_any_element()
                                    })
                                }),
                            )
                            .into_any_element()
                    })
                    .collect()
            },
        )
        .track_scroll(&self.scroll_handle)
        .gap_1()
        .px(px(grid_inset))
        .py_4();

        // ── Main layout ──
        let main = v_flex().size_full()
            .on_drag_move::<panels::Panel>(cx.listener(|app, event, window, cx| app.drag_panel(event, window, cx)));
        #[cfg(target_os = "macos")]
        let main = main.child(self.app_title_bar_with_inspector(
            (!vault_mode).then_some(layout.inspector),
            window,
            cx,
        ));
        let main = main
            .child(top_bar)
            .children(search_bar)
            .children(ai_content_bar)
            .child(
                div().relative().w_full().flex_1().min_h_0().child(
                    // h_flex() centers children on the cross axis; use items_stretch
                    // so the folder panel and grid span the full remaining height.
                    h_flex()
                        .size_full()
                        .items_stretch()
                        .children((!vault_mode).then_some(panel_anim))
                        .child(
                            div().flex_1().min_w_0().min_h_0().overflow_hidden().child({
                                if vault_mode && self.ai_browser.feed_view.is_none() && self.ai_browser.results.is_empty() {
                                    let query = self.ai_browser.search_query.clone();
                                    let (icon, title, sub) =
                                        if let Some(err) = &self.ai_browser.error {
                                            (
                                                gpui_kit::assets::IconName::CircleAlert,
                                                "Search failed".to_string(),
                                                Some(err.clone()),
                                            )
                                        } else if self.ai_browser.loading {
                                            (
                                                gpui_kit::assets::IconName::LoaderCircle,
                                                if query.trim().is_empty() {
                                                    format!(
                                                        "Loading {}…",
                                                        self.ai_browser.browse.label().to_lowercase()
                                                    )
                                                } else {
                                                    "Searching CivitAI…".to_string()
                                                },
                                                if query.trim().is_empty() {
                                                    None
                                                } else {
                                                    Some(format!("Looking for “{query}”."))
                                                },
                                            )
                                        } else {
                                            (
                                                gpui_kit::assets::IconName::Sparkles,
                                                "No results".to_string(),
                                                Some(if query.trim().is_empty() {
                                                    format!(
                                                        "No {} found.",
                                                        self.ai_browser.browse.label().to_lowercase()
                                                    )
                                                } else {
                                                    format!("No images found for “{query}”.")
                                                }),
                                            )
                                        };
                                    v_flex()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .gap_3()
                                        .child(
                                            Icon::new(icon)
                                                .with_size(px(40.))
                                                .text_color(cx.theme().muted_foreground),
                                        )
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(cx.theme().foreground)
                                                .child(title),
                                        )
                                        .children(sub.map(|s| {
                                            div()
                                                .text_sm()
                                                .text_color(cx.theme().secondary_foreground)
                                                .child(s)
                                        }))
                                        .children(self.ai_browser.retry_remaining.map(|secs| {
                                            div()
                                                .text_sm()
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(cx.theme().foreground)
                                                .child(format!("Retrying in {secs}s…"))
                                        }))
                                        .into_any_element()
                                } else if vault_mode {
                                    let results = self.ai_browser.results.clone();
                                    if results.is_empty() {
                                        let (icon, title, sub) =
                                            if let Some(err) = &self.ai_browser.error {
                                                (
                                                    gpui_kit::assets::IconName::CircleAlert,
                                                    "Search failed".to_string(),
                                                    Some(err.clone()),
                                                )
                                            } else if self.ai_browser.loading {
                                                (
                                                    gpui_kit::assets::IconName::LoaderCircle,
                                                    "Searching CivitAI…".to_string(),
                                                    Some(match &self.ai_browser.feed_view {
                                                        Some(ai_browser::FeedView::Tag(tag)) => {
                                                            format!(
                                                                "Looking for images tagged “{}”.",
                                                                tag.name
                                                            )
                                                        }
                                                        Some(ai_browser::FeedView::User(name)) => {
                                                            format!(
                                                                "Looking for images by “{name}”."
                                                            )
                                                        }
                                                        None => format!(
                                                            "Looking for “{}”.",
                                                            self.ai_browser.search_query
                                                        ),
                                                    }),
                                                )
                                            } else {
                                                (
                                                    gpui_kit::assets::IconName::Search,
                                                    "No results".to_string(),
                                                    Some(match &self.ai_browser.feed_view {
                                                        Some(ai_browser::FeedView::Tag(tag)) => {
                                                            format!(
                                                                "No images found for tag “{}”.",
                                                                tag.name
                                                            )
                                                        }
                                                        Some(ai_browser::FeedView::User(name)) => {
                                                            format!(
                                                                "No images found for user “{name}”."
                                                            )
                                                        }
                                                        None => format!(
                                                            "No images found for “{}”.",
                                                            self.ai_browser.search_query
                                                        ),
                                                    }),
                                                )
                                            };
                                        v_flex()
                                            .size_full()
                                            .items_center()
                                            .justify_center()
                                            .gap_3()
                                            .child(
                                                Icon::new(icon)
                                                    .with_size(px(40.))
                                                    .text_color(cx.theme().muted_foreground),
                                            )
                                            .child(
                                                div()
                                                    .text_lg()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(title),
                                            )
                                            .children(sub.map(|s| {
                                                div()
                                                    .text_sm()
                                                    .text_color(cx.theme().secondary_foreground)
                                                    .child(s)
                                            }))
                                            .children(self.ai_browser.retry_remaining.map(|secs| {
                                                div()
                                                    .text_sm()
                                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                    .text_color(cx.theme().foreground)
                                                    .child(format!("Retrying in {secs}s…"))
                                            }))
                                            .into_any_element()
                                    } else {
                                        let result_rows = results.len().div_ceil(grid_cols);
                                        let sizes: Rc<Vec<gpui_kit::Size<gpui_kit::Pixels>>> =
                                            Rc::new(vec![
                                                size(px(cell), px(card_h + GAP));
                                                result_rows
                                            ]);
                                        let results_rc = results;
                                        let generation = self.ai_browser.search_generation;
                                        let ai_grid = v_virtual_list(
                                            cx.entity(),
                                            "ai-results",
                                            sizes,
                                            move |app, visible_range, _, cx| {
                                                let cols = app.grid_cols;
                                                if generation == app.ai_browser.search_generation {
                                                    app.prepare_ai_rows(visible_range.clone(), cols, cx);
                                                }
                                                visible_range
                                                    .map(|row| {
                                                        let start = row * cols;
                                                        h_flex()
                                                            .w_full()
                                                            .h(row_h)
                                                            .gap(px(GAP))
                                                            .items_center()
                                                            .children(
                                                                (0..cols).filter_map(|col| {
                                                                    let index = start + col;
                                                                    let result = results_rc.get(index)?;
                                                                    if model_cards {
                                                                        return Some(app.model_card(result,index,cell,card_h,cx));
                                                                    }
                                                                    let label = result.label.clone();
                                                                    let hover_name = label.clone();
                                                                    let is_selected = app
                                                                        .ai_browser
                                                                        .selected_result
                                                                        == Some(index);
                                                                    let image = app
                                                                        .ai_browser
                                                                        .thumbs
                                                                        .get(&result.thumb_url)
                                                                        .cloned();
                                                                    let fit = app.thumbnail_fit();
                                                                    let mut card = div()
                                                                        .id(("ai-result", index))
                                                                        .relative()
                                                                        .w(px(cell))
                                                                        .h(px(card_h))
                                                                        .overflow_hidden()
                                                                        .rounded(px(CARD_RADIUS))
                                                                        .border_2()
                                                                        .border_color(if is_selected {
                                                                            cx.theme().blue
                                                                        } else {
                                                                            cx.theme().transparent
                                                                        })
                                                                        .cursor_pointer()
                                                                        .hover(move |style| {
                                                                            if is_selected {
                                                                                style
                                                                            } else {
                                                                                style.border_color(gpui_kit::rgba(0x2563eb88))
                                                                            }
                                                                        })
                                                                        .child(
                                                                            div()
                                                                                .relative()
                                                                                .w_full()
                                                                                .h(px(cell))
                                                                                .rounded(px(CARD_RADIUS - 2.))
                                                                                .overflow_hidden()
                                                                                .bg(cx.theme().secondary)
                                                                                .child(match image {
                                                                                    Some(image) => img(image)
                                                                                        .id(("ai-thumb", index))
                                                                                        .absolute()
                                                                                        .inset_0()
                                                                                        .size_full()
                                                                                        .object_fit(fit)
                                                                                        .into_any_element(),
                                                                                    None => div()
                                                                                        .absolute()
                                                                                        .inset_0()
                                                                                        .flex()
                                                                                        .items_center()
                                                                                        .justify_center()
                                                                                        .child(
                                                                                            Icon::new(gpui_kit::assets::IconName::Sparkles)
                                                                                                .with_size(px(26.))
                                                                                                .text_color(cx.theme().muted_foreground),
                                                                                        )
                                                                                        .into_any_element(),
                                                                                }),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w_full()
                                                                                .h(px(label_h))
                                                                                .px_1()
                                                                                .flex()
                                                                                .items_center()
                                                                                .overflow_hidden()
                                                                                .text_xs()
                                                                                .font_weight(if is_selected {
                                                                                    gpui_kit::FontWeight::BOLD
                                                                                } else {
                                                                                    gpui_kit::FontWeight::NORMAL
                                                                                })
                                                                                .text_color(cx.theme().foreground)
                                                                                .child(
                                                                                    div()
                                                                                        .w_full()
                                                                                        .overflow_hidden()
                                                                                        .text_ellipsis()
                                                                                        .text_center()
                                                                                        .child(label),
                                                                                ),
                                                                        );
                                                                    let hover_handle = cx.entity().downgrade();
                                                                    card = card.on_hover(move |hovered: &bool, _, cx| {
                                                                        let name = hover_name.clone();
                                                                        hover_handle
                                                                            .update(cx, |app, cx| {
                                                                                let changed = if *hovered {
                                                                                    if app.hovered_name.as_deref()
                                                                                        != Some(name.as_str())
                                                                                    {
                                                                                        app.hovered_name = Some(name);
                                                                                        true
                                                                                    } else {
                                                                                        false
                                                                                    }
                                                                                } else if app.hovered_name.as_deref()
                                                                                    == Some(name.as_str())
                                                                                {
                                                                                    app.hovered_name = None;
                                                                                    true
                                                                                } else {
                                                                                    false
                                                                                };
                                                                                if changed {
                                                                                    cx.notify();
                                                                                }
                                                                            })
                                                                            .ok();
                                                                    });
                                                                    card = card.on_click(cx.listener(
                                                                        move |app, event: &gpui_kit::ClickEvent, window, cx| {
                                                                            app.focus_handle.focus(window, cx);
                                                                            app.ai_browser.selected_result = Some(index);
                                                                            if event.click_count() == 2 { app.open_model_detail(cx); }
                                                                            cx.notify();
                                                                        },
                                                                    ));
                                                                    Some(card.into_any_element())
                                                                }),
                                                            )
                                                    })
                                                    .collect()
                                            },
                                        )
                                        .track_scroll(&self.ai_browser.grid_scroll)
                                        .gap_1()
                                        .px(px(grid_inset))
                                        .py_4();
                                        v_flex()
                                            .relative()
                                            .size_full()
                                            .child(ai_grid)
                                            .scrollbar(&self.ai_browser.grid_scroll, ScrollbarAxis::Vertical)
                                            .children(self.hovered_name.clone().map(hover_name_pill))
                                            .into_any_element()
                                    }
                                } else if self.folders.is_empty() && self.vaults.is_empty() {
                                    // Empty page: no folder or vault has been opened.
                                    v_flex()
                                        .size_full()
                                        .items_center()
                                        .justify_center()
                                        .gap_3()
                                        .child(
                                            div()
                                                .text_lg()
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(cx.theme().foreground)
                                                .child("Add a Source to Get Started"),
                                        )
                                        .children((layout.grid_width >= 260.).then(|| {
                                            div().text_sm()
                                                .text_color(cx.theme().secondary_foreground)
                                                .child("Open a folder or vault to browse your library.")
                                        }))
                                        .child(
                                            Button::new("open-folder-empty")
                                                .primary()
                                                .label("Open Source")
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.open(window, cx)
                                                })),
                                        )
                                        .into_any_element()
                                } else if let Some(vault_index) = self.current_vault {
                                    // Vault grid: decrypted thumbnails from the
                                    // encrypted library.
                                    let slot = &self.vaults[vault_index];
                                    let vault_name = slot.name.clone();
                                    let unlocked = slot.session.is_some();
                                    let grid_items = slot.session.as_ref().map(|s| s.items.clone());
                                    let rows = grid_items.as_ref().map_or(0, VaultView::len).div_ceil(grid_cols);
                                    let no_matches = rows == 0 && grid_items.as_ref().is_some_and(|v| !v.all().is_empty());
                                    let sizes: Rc<Vec<gpui_kit::Size<gpui_kit::Pixels>>> =
                                        Rc::new(vec![
                                            size(px(cell), px(card_h + GAP));
                                            rows
                                        ]);
                                    let vault_grid = v_virtual_list(
                                        cx.entity(),
                                        "vault-items",
                                        sizes,
                                        move |app, visible_range, _, cx| {
                                            let cols = app.grid_cols;
                                            visible_range
                                                .map(|row| {
                                                    let start = row * cols;
                                                    h_flex()
                                                        .w_full()
                                                        .h(row_h)
                                                        .gap(px(GAP))
                                                        .items_center()
                                                        .children(
                                                            (0..cols).filter_map(|col| {
                                                                let index = start + col;
                                                                grid_items.as_ref().and_then(|v| v.get(index)).map(|item| {
                                                                    let name = item.name.clone();
                                                                    let is_3d_item =
                                                                        media::scan::is_supported_3d(Path::new(&item.name));
                                                                    let is_gif_item = item.name.to_ascii_lowercase().ends_with(".gif");
                                                                    let badge = if show_format_badge(cell, is_gif_item, is_3d_item) {
                                                                        ext_badge(&item.name.rsplit('.').next().unwrap_or("").to_ascii_lowercase(), app.display.formats)
                                                                    } else {
                                                                        None
                                                                    };
                                                                    let (sdr_badge, hdr_badge) = dynamic_range_badges(
                                                                        app.vault_hdr_cached(vault_index, &item.id),
                                                                        app.display.formats,
                                                                        cell,
                                                                    );
                                                                    let hover_name = name.clone();
                                                                    let is_selected =
                                                                        app.selected_vault_item == Some(index);
                                                                    let mut card = div()
                                                                        .id(("vitem", index))
                                                                        .relative()
                                                                        .w(px(cell))
                                                                        .h(px(card_h))
                                                                        .overflow_hidden()
                                                                        .rounded(px(CARD_RADIUS))
                                                                        .border_2()
                                                                        .border_color(if is_selected {
                                                                            cx.theme().blue
                                                                        } else {
                                                                            cx.theme().transparent
                                                                        })
                                                                        .cursor_pointer()
                                                                        .hover(move |style| {
                                                                            if is_selected { style } else { style.border_color(gpui_kit::rgba(0x2563eb88)) }
                                                                        })
                                                                        .child(
                                                                            div()
                                                                                .relative()
                                                                                .w_full()
                                                                                .h(px(cell))
                                                                                .rounded(px(CARD_RADIUS - 2.))
                                                                                .overflow_hidden()
                                                                                .bg(cx.theme().secondary)
                                                                                .child(
                                                                                    match app.vault_thumb(
                                                                                        vault_index,
                                                                                        &item.id,
                                                                                    ) {
                                                                                        Some(image) => img(image)
                                                                                            .id(("vthumb", index))
                                                                                            .absolute()
                                                                                            .inset_0()
                                                                                            .size_full()
                                                                                            .object_fit(app.thumbnail_fit())
                                                                                            .into_any_element(),
                                                                                        None => div()
                                                                                            .absolute()
                                                                                            .inset_0()
                                                                                            .flex()
                                                                                            .items_center()
                                                                                            .justify_center()
                                                                                            .child(
                                                                                                Icon::new(IconName::Frame)
                                                                                                    .with_size(px(26.))
                                                                                                    .text_color(cx.theme().muted_foreground),
                                                                                            )
                                                                                            .into_any_element(),
                                                                                    },
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .w_full()
                                                                                .h(px(label_h))
                                                                                .px_1()
                                                                                .flex()
                                                                                .items_center()
                                                                                .overflow_hidden()
                                                                                .text_xs()
                                                                                .font_weight(if is_selected {
                                                                                    gpui_kit::FontWeight::BOLD
                                                                                } else {
                                                                                    gpui_kit::FontWeight::NORMAL
                                                                                })
                                                                                .text_color(cx.theme().foreground)
                                                                                .child(
                                                                                    Label::new(app.display.caption(&name))
                                                                                        .w_full()
                                                                                        .overflow_hidden()
                                                                                        .whitespace_normal()
                                                                                        .text_center()
                                                                                        .text_xs()
                                                                                        .font_weight(if is_selected {
                                                                                            gpui_kit::FontWeight::BOLD
                                                                                        } else {
                                                                                            gpui_kit::FontWeight::NORMAL
                                                                                        })
                                                                                        .text_color(cx.theme().foreground),
                                                                                ),
                                                                        );
                                                                    if let Some((text, color)) = badge {
                                                                        card = card.child(
                                                                            div()
                                                                                .absolute()
                                                                                .top(px(4.))
                                                                                .right(px(4.))
                                                                                .px_1()
                                                                                .rounded(px(3.))
                                                                                .bg(color)
                                                                                .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                                                .text_xs()
                                                                                .child(text),
                                                                        );
                                                                    }
                                                                    // HDR badge, below the type badge on the right.
                                                                    if let Some((text, color)) = hdr_badge {
                                                                        card = card.child(
                                                                            div()
                                                                                .absolute()
                                                                                .top(px(24.))
                                                                                .right(px(4.))
                                                                                .px_1()
                                                                                .rounded(px(3.))
                                                                                .bg(color)
                                                                                .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                                                .text_xs()
                                                                                .child(text),
                                                                        );
                                                                    }
                                                                    let mut pin_key: Option<String> = None;
                                                                    if let Some(point) = app
                                                                        .vault_location_cached(
                                                                            vault_index,
                                                                            &item.id,
                                                                        ).filter(|_| app.display.gps)
                                                                    {
                                                                        let key = pin_hover_key_vault(
                                                                            vault_index,
                                                                            index,
                                                                        );
                                                                        let expanded =
                                                                            app.hovered_pin
                                                                                .as_deref()
                                                                                == Some(key.as_str());
                                                                        card = card.child(
                                                                            pin_badge(label_h, expanded.then(
                                                                                || point.short_text(),
                                                                            )),
                                                                        );
                                                                        pin_key = Some(key);
                                                                    }
                                                                    // SDR occupies the top-left; AI stacks below it.
                                                                    let ai_top = if sdr_badge.is_some() { 24. } else { 4. };
                                                                    if let Some((text, color)) = sdr_badge {
                                                                        card = card.child(
                                                                            div()
                                                                                .absolute()
                                                                                .top(px(4.))
                                                                                .left(px(4.))
                                                                                .px_1()
                                                                                .rounded(px(3.))
                                                                                .bg(color)
                                                                                .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                                                                .text_xs()
                                                                                .child(text),
                                                                        );
                                                                    }
                                                                    if app.display.ai && app
                                                                        .vault_ai_cached(vault_index, &item.id) == Some(true)
                                                                    {
                                                                        card = card.child(
                                                                            div()
                                                                                .absolute()
                                                                                .top(px(ai_top))
                                                                                .left(px(4.))
                                                                                .px_1()
                                                                                .rounded(px(3.))
                                                                                .bg(ai_badge_bg())
                                                                                .text_color(gpui_kit::hsla(
                                                                                    0., 0., 1., 1.,
                                                                                ))
                                                                                .text_xs()
                                                                                .font_weight(
                                                                                    gpui_kit::FontWeight::BOLD,
                                                                                )
                                                                                .child("AI"),
                                                                        );
                                                                    }
                                                                    card = card.on_click(cx.listener(
                                                                        move |app,
                                                                              event: &gpui_kit::ClickEvent,
                                                                              window,
                                                                              cx| {
                                                                            app.selected_vault_item =
                                                                                Some(index);
                                                                            if event.click_count() >= 2 {
                                                                                if is_3d_item {
                                                                                    app.open_vault_model_item(
                                                                                        vault_index,
                                                                                        index,
                                                                                        cx,
                                                                                    );
                                                                                } else {
                                                                                    app.show_vault_image(
                                                                                        vault_index,
                                                                                        index,
                                                                                        window,
                                                                                        cx,
                                                                                    );
                                                                                }
                                                                            }
                                                                            cx.notify();
                                                                        },
                                                                    ));
                                                                    let hover_handle = cx.entity().downgrade();
                                                                    card = card.on_hover(move |hovered: &bool, _, cx| {
                                                                        let name = hover_name.clone();
                                                                        let key = pin_key.clone();
                                                                        hover_handle
                                                                            .update(cx, |app, cx| {
                                                                                let mut changed = false;
                                                                                if *hovered {
                                                                                    if app.hovered_name.as_deref() != Some(name.as_str()) {
                                                                                        app.hovered_name = Some(name);
                                                                                        changed = true;
                                                                                    }
                                                                                    if let Some(key) = key
                                                                                        && app.hovered_pin.as_deref() != Some(key.as_str())
                                                                                    {
                                                                                        app.hovered_pin = Some(key);
                                                                                        changed = true;
                                                                                    }
                                                                                } else {
                                                                                    if app.hovered_name.as_deref() == Some(name.as_str()) {
                                                                                        app.hovered_name = None;
                                                                                        changed = true;
                                                                                    }
                                                                                    if let Some(key) = key
                                                                                        && app.hovered_pin.as_deref() == Some(key.as_str())
                                                                                    {
                                                                                        app.hovered_pin = None;
                                                                                        changed = true;
                                                                                    }
                                                                                }
                                                                                if changed {
                                                                                    cx.notify();
                                                                                }
                                                                            })
                                                                            .ok();
                                                                    });
                                                                    let target = command_palette::ImageCardTarget::Vault {
                                                                        vault_index,
                                                                        item_index: index,
                                                                        id: item.id,
                                                                        name: item.name.clone(),
                                                                        hidden: item.hidden,
                                                                    };
                                                                    let menu_app = cx.entity().downgrade();
                                                                    card.context_menu(move |menu, _, _| {
                                                                        command_palette::image_card_menu(
                                                                            menu,
                                                                            menu_app.clone(),
                                                                            target.clone(),
                                                                        )
                                                                    })
                                                                    .into_any_element()
                                                                })
                                                            }),
                                                        )
                                                        .into_any_element()
                                                })
                                                .collect()
                                        },
                                    )
                                    .track_scroll(&self.scroll_handle)
                                    .gap_1()
                                    .px(px(grid_inset))
                                    .py_4();

                                    v_flex()
                                        .id("vault-drop-zone")
                                        .size_full()
                                        // Drag & drop target: dropping files on
                                        // the vault grid encrypts them in.
                                        .on_drag_move::<gpui_kit::ExternalPaths>(cx.listener(
                                            |app, _event, _, cx| {
                                                if app.current_vault.is_some()
                                                    && !app.drop_hover
                                                {
                                                    app.drop_hover = true;
                                                    cx.notify();
                                                }
                                            },
                                        ))
                                        .on_mouse_exit(cx.listener(|app, _, _, cx| {
                                            if app.drop_hover {
                                                app.drop_hover = false;
                                                cx.notify();
                                            }
                                        }))
                                        .on_drop::<gpui_kit::ExternalPaths>(cx.listener(
                                            |app,
                                             paths: &gpui_kit::ExternalPaths,
                                             _,
                                             cx| {
                                                app.drop_hover = false;
                                                if let Some(index) = app.current_vault {
                                                    app.add_paths_to_vault(
                                                        index,
                                                        paths.paths().to_vec(),
                                                        cx,
                                                    );
                                                }
                                                cx.notify();
                                            },
                                        ))
                                        .border_2()
                                        .border_color(if self.drop_hover {
                                            cx.theme().blue
                                        } else {
                                            cx.theme().transparent
                                        })
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .justify_between()
                                                .items_center()
                                                .gap_2()
                                                .px_2()
                                                .py_1()
                                                .child(
                                                    h_flex()
                                                        .items_center()
                                                        .gap_2()
                                                        .child(lock_icon(
                                                            unlocked,
                                                            cx.theme().secondary_foreground,
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .text_color(cx.theme().foreground)
                                                                .child(vault_name),
                                                        ),
                                                )
                                                .children(unlocked.then(|| {
                                                    h_flex()
                                                        .gap_2()
                                                        .child(
                                                            Button::new("vault-lock")
                                                                .small()
                                                                .icon(Icon::new(gpui_kit::assets::IconName::LockKeyhole))
                                                                .label("Lock")
                                                                .tooltip("Lock this vault")
                                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                                    app.lock_vault(vault_index, window, cx)
                                                                })),
                                                        )
                                                        .child(
                                                            Button::new("vault-add-photos")
                                                                .small()
                                                                .label("Add Photos…")
                                                                .on_click(cx.listener(|app, _, _, cx| {
                                                                    app.add_photos_to_vault(cx)
                                                                })),
                                                        )
                                                })),
                                        )
                                        .child(
                                            div()
                                                .relative()
                                                .flex_1()
                                                .min_h_0()
                                                .child(
                                                if !unlocked {
                                                    v_flex()
                                                        .size_full()
                                                        .items_center()
                                                        .justify_center()
                                                        .gap_3()
                                                        .child(
                                                            Icon::new(gpui_kit::assets::IconName::LockKeyhole)
                                                                .with_size(px(40.))
                                                                .text_color(cx.theme().muted_foreground),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_lg()
                                                                .text_color(cx.theme().foreground)
                                                                .child("This vault is locked"),
                                                        )
                                                        .child(
                                                            Button::new("vault-unlock")
                                                                .primary()
                                                                .label("Unlock…")
                                                                .on_click(cx.listener(move |app, _, _, cx| {
                                                                    app.select_vault(vault_index, cx)
                                                                })),
                                                        )
                                                        .into_any_element()
                                                } else if no_matches && self.active_date_category().is_some() {
                                                    self.render_date_empty_state(cx)
                                                } else if no_matches {
                                                    v_flex().size_full().items_center().justify_center().gap_3()
                                                        .child("No matching items")
                                                        .child(Button::new("clear-vault-search").small().label("Clear search")
                                                            .on_click(cx.listener(|app, _, window, cx| app.clear_search(window, cx))))
                                                        .into_any_element()
                                                } else if rows == 0 {
                                                    v_flex()
                                                        .size_full()
                                                        .items_center()
                                                        .justify_center()
                                                        .gap_3()
                                                        .child(
                                                            div()
                                                                .text_lg()
                                                                .text_color(cx.theme().foreground)
                                                                .child("This vault is empty"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_sm()
                                                                .text_color(cx.theme().secondary_foreground)
                                                                .child("Add photos, or drag them onto the grid, to encrypt them into this vault."),
                                                        )
                                                        .into_any_element()
                                                } else {
                                                    v_flex()
                                                        .relative()
                                                        .size_full()
                                                        .child(vault_grid)
                                                        .scrollbar(
                                                            &self.scroll_handle,
                                                            ScrollbarAxis::Vertical,
                                                        )
                                                        .children(
                                                            self.hovered_name
                                                                .clone()
                                                                .map(hover_name_pill),
                                                        )
                                                        .into_any_element()
                                                },
                                                ),
                                        )
                                        .into_any_element()
                                } else {
                                    let grid_content: gpui_kit::AnyElement =
                                        if let Some(preview) = self.render_startup_preview(cell, grid_cols, grid_inset, cx) {
                                            preview
                                        } else if self.files.is_empty() && !self.scanning && self.active_date_category().is_some() {
                                            self.render_date_empty_state(cx)
                                        } else if self.files.is_empty() && !self.scanning {
                                            let (icon, title, sub): (
                                                IconName,
                                                String,
                                                Option<String>,
                                            ) = if !self.search_query.is_empty() {
                                                (
                                                    IconName::Search,
                                                    format!(
                                                        "No images match “{}”",
                                                        self.search_query
                                                    ),
                                                    Some(
                                                        "Try a different search or clear it."
                                                            .to_string(),
                                                    ),
                                                )
                                            } else {
                                                (
                                                    IconName::FolderOpen,
                                                    "This folder has no images".to_string(),
                                                    Some(
                                                        "Open another folder to browse your images."
                                                            .to_string(),
                                                    ),
                                                )
                                            };
                                            let mut empty = v_flex()
                                                .size_full()
                                                .items_center()
                                                .justify_center()
                                                .gap_3()
                                                .child(
                                                    Icon::new(icon)
                                                        .with_size(px(40.))
                                                        .text_color(cx.theme().muted_foreground),
                                                )
                                                .child(
                                                    div()
                                                        .text_lg()
                                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                        .text_color(cx.theme().foreground)
                                                        .child(title),
                                                );
                                            if let Some(sub) = sub {
                                                empty = empty.child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(cx.theme().muted_foreground)
                                                        .child(sub),
                                                );
                                            }
                                            if !self.search_query.is_empty() {
                                                empty = empty.child(
                                                    Button::new("clear-search")
                                                        .primary()
                                                        .label("Clear search")
                                                        .on_click(cx.listener(|app, _, window, cx| {
                                                            app.clear_search(window, cx)
                                                        })),
                                                );
                                            } else {
                                                empty = empty.child(
                                                    Button::new("open-folder-no-images")
                                                        .label("Open Folder")
                                                        .on_click(cx.listener(|app, _, _, cx| {
                                                            app.pick_open_path(false, true, cx)
                                                        })),
                                                );
                                            }
                                            empty.into_any_element()
                                        } else {
                                            v_flex()
                                                .relative()
                                                .size_full()
                                                .child(grid)
                                                .scrollbar(&self.scroll_handle, ScrollbarAxis::Vertical)
                                                .into_any_element()
                                        };
                                    v_flex()
                                        .size_full()
                                        .child(
                                            div()
                                                .relative()
                                                .flex_1()
                                                .min_h_0()
                                                .child(grid_content)
                                                .children(
                                                    if self.viewer.is_none()
                                                        && self.vault_viewer.is_none()
                                                        && self.model_view.is_none()
                                                    {
                                                        self.hovered_name
                                                            .clone()
                                                            .map(hover_name_pill)
                                                    } else {
                                                        None
                                                    },
                                                ),
                                        )
                                        .into_any_element()
                                }
                            }),
                        )
                        .child(meta_panel_anim),
                )
                .child(
                    // Metadata panel toggle, straddling the divider line between
                    // the image grid and the right panel. When the panel is closed
                    // (divider at the window edge) it sits just inside the edge.
                    div()
                        .absolute()
                        .left(
                            (window_w - right_w - px(14.))
                                .min(window_w - px(32.)),
                        )
                        .top_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .child(
                            Button::new("toggle-meta-panel")
                                .outline()
                                .xsmall()
                                .rounded(px(6.))
                                .icon(Icon::new(if layout.inspector {
                                    IconName::ChevronRight
                                } else {
                                    IconName::ChevronLeft
                                }))
                                .tooltip(if layout.inspector {
                                    "Hide details"
                                } else {
                                    "Show details"
                                })
                                .on_click(cx.listener(|app, _, window, cx| app.toggle_inspector(window, cx))),
                        ),
                ),
            )
            .children(self.activity_panel(window, cx))
            .child(bottom_bar);
        self.render_shell(main, window, cx)
    }
}

impl Render for PhotosApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(key) = self.pending_people_rename.take() {
            self.begin_people_rename(key, window, cx);
        }
        let workspace = self.render_workspace(window, cx);
        #[cfg(target_os = "macos")]
        let glass_width = self.navigation_glass_width(window, cx);
        #[cfg(target_os = "macos")]
        let glass_active = self.update_navigation_glass(window, cx, glass_width);
        #[cfg(target_os = "macos")]
        self.update_navigation_glass_root(window, cx, glass_active);
        #[cfg(target_os = "macos")]
        let glass_canvas_needed = self.display.glass_navigation || self.glass_window_active.get();
        #[cfg(not(target_os = "macos"))]
        let (glass_active, glass_canvas_needed, glass_width) = (false, false, 0.);
        let window_h = window.viewport_size().height;
        let overlay = if self.map_overlay.is_some() {
            Some(self.render_map_overlay(window, cx))
        } else {
            None
        };
        let vault_modal = self.render_vault_prompt(cx);
        let about_modal = self.render_about(cx);
        let settings_modal = self.render_settings(window_h.as_f32(), window, cx);
        let filters_modal = self.render_ai_filters(window_h.as_f32(), cx);
        let archive_modal = self.render_archive_review(window_h.as_f32(), cx);
        let guide_modal = self.render_user_guide(cx);
        let people_rename_modal = self.render_people_rename_modal(cx);
        let face_reassign_modal = self.render_face_reassign_modal(cx);
        let image_text_modal = self.render_image_text_editor(cx);
        let command_palette_modal = self.render_command_palette(cx);
        let folder_manager_modal = self.render_folder_manager(cx);

        div()
            .relative()
            .size_full()
            // Track the view's focus handle so global keybindings and menu
            // actions dispatch to this view's action handlers.
            .track_focus(&self.focus_handle)
            .key_context(if self.gallery_open() { "Gallery" } else { "Browser" })
            .on_action(cx.listener(|app, _: &OpenSettings, window, cx| {
                if app.prepare_workspace_navigation(window, cx) {
                    app.show_settings(window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ShowImages, window, cx| {
                if app.prepare_workspace_navigation(window, cx) {
                    app.switch_to_images(cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ShowAiBrowser, window, cx| {
                if app.prepare_workspace_navigation(window, cx) {
                    app.select_ai_browser(cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ShowPeople, window, cx| {
                if app.prepare_workspace_navigation(window, cx) {
                    app.select_people(window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &CommandPalette, window, cx| {
                app.show_command_palette(window, cx)
            }))
            .on_action(cx.listener(|app, _: &CheckForUpdates, _, cx| app.check_for_updates(cx)))
            .on_action(cx.listener(|app, _: &CloseViewer, window, cx| {
                if app.command_palette.open || app.command_palette.manage_folders_open {
                    app.close_command_overlays(window, cx);
                    return;
                }
                if app.image_text_edit.is_some() {
                    app.close_image_text_editor(window, cx);
                    return;
                }
                if app.settings_open {
                    app.dismiss_settings(window, cx);
                    return;
                }
                if app.people.rename_target.is_some() || app.people.inline_rename.is_some() {
                    app.close_people_rename(cx);
                    app.focus_handle.focus(window, cx);
                    return;
                }
                if app.gallery.reassign.is_some() {
                    app.close_face_reassign(cx);
                    app.focus_handle.focus(window, cx);
                    return;
                }
                if app.face_edit.is_some() && app.gallery_open() {
                    app.cancel_face_edit(cx);
                    app.focus_handle.focus(window, cx);
                    return;
                }
                if app.model_record.is_some() && !app.about_open && !app.guide_open && app.vault_prompt.is_none() {
                    app.dismiss_record(window, cx);
                    return;
                }
                if app.archive_review.is_some() && !app.about_open && !app.guide_open && app.vault_prompt.is_none() {
                    app.archive_review = None;
                    cx.notify();
                    return;
                }
                if app.filters_open() && !app.about_open && !app.guide_open {
                    app.dismiss_filters(window, cx);
                    return;
                }
                if app.about_open {
                    app.close_about(cx);
                } else if app.guide_open {
                    app.close_guide(cx);
                } else if app.map_overlay.is_some() {
                    app.close_map_overlay(cx);
                } else if app.insights.open {
                    app.close_insights(window, cx);
                } else if app.active_section == ai_browser::Section::People {
                    app.switch_to_images(cx);
                } else if app.active_section == ai_browser::Section::AiBrowser && app.vault_prompt.is_none() {
                    if app.ai_browser.show_downloads {
                        app.ai_browser.show_downloads=false;
                        app.refresh_ai_if_visible(cx);
                    }
                    else if app.ai_browser.library.active { app.focus_handle.focus(window,cx); }
                    else if app.ai_browser.detail.open { app.model_back(cx); }
                    else {app.ai_browser.selected_result=None;}
                    cx.notify();
                } else if app.grid_shortcuts_active(window, cx) {
                    app.selected = None;
                    app.selected_vault_item = None;
                    app.meta_cache = None;
                    cx.notify();
                } else {
                    app.close_viewer(cx);
                }
                app.focus_handle.focus(window, cx);
            }))
            .on_action(cx.listener(|app, _: &OpenFolder, window, cx| app.open(window, cx)))
            .on_action(cx.listener(|app, _: &OpenModelLibrary, window, cx| app.enter_model_library(window,cx)))
            .on_action(cx.listener(|app, _: &NewVault, _, cx| app.begin_new_vault(cx)))
            .on_action(cx.listener(|app, _: &NewFolder, _, cx| app.new_folder(cx)))
            .on_action(cx.listener(|app, _: &LockVaults, window, cx| app.lock_all_vaults(window, cx)))
            .on_action(cx.listener(|app, _: &About, _, cx| {
                app.about_open = true;
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &UserGuide, window, cx| {
                if app.prepare_workspace_navigation(window, cx) {
                    app.show_guide(window, cx);
                }
            }))
            .on_action(cx.listener(|app, _: &ToggleActivityBar, _, cx| app.toggle_activity_bar(cx)))
            .on_action(cx.listener(|app, _: &ToggleSidebar, _, cx| app.toggle_sources(cx)))
            .on_action(cx.listener(|app, _: &RestoreLayout, _, cx| app.restore_layout(cx)))
            .on_action(cx.listener(|app, _: &ToggleMetadata, window, cx| app.toggle_inspector(window, cx)))
            .on_action(cx.listener(|app, _: &FocusSearch, window, cx| {
                if app.archive_review.is_some() || app.model_record.is_some() || app.settings_open || app.filters_open() || app.gallery_open() || app.vault_prompt.is_some() || app.map_overlay.is_some()
                    || app.guide_open || app.about_open || app.image_text_edit.is_some() { return; }
                if app.insights.open {
                    return;
                }
                if app.active_section == ai_browser::Section::People {
                    return;
                }
                if app.active_section == ai_browser::Section::AiBrowser {
                    if app.ai_browser.library.active {
                        app.ai_browser.library.search.update(cx, |state,cx|state.focus(window,cx));
                        return;
                    }
                    if app.ai_browser.show_downloads {return;}
                    if app.ai_browser.detail.open {app.model_back(cx);}
                    app.ai_browser
                        .search_input
                        .update(cx, |state, cx| state.focus(window, cx));
                    return;
                }
                if let Some(search) = app.active_search() {
                    search.update(cx, |state, cx| state.focus(window, cx));
                }
            }))
            .on_key_down(cx.listener(
                |app, event: &gpui_kit::KeyDownEvent, window, cx| {
                    if app.command_palette.open {
                        match event.keystroke.key.as_str() {
                            "down" => app.move_command_selection(1, cx),
                            "up" => app.move_command_selection(-1, cx),
                            "enter" => app.run_selected_command(window, cx),
                            "escape" => app.close_command_overlays(window, cx),
                            _ => {}
                        }
                        if matches!(event.keystroke.key.as_str(), "down" | "up" | "enter" | "escape") {
                            cx.stop_propagation();
                        }
                        return;
                    }
                    if app.command_palette.manage_folders_open {
                        if event.keystroke.key.as_str() == "escape" {
                            app.close_command_overlays(window, cx);
                            cx.stop_propagation();
                        }
                        return;
                    }
                    if app.model_record.is_some() || app.archive_review.is_some() || app.image_text_edit.is_some() { return; }
                    if app.people_text_entry_active() {
                        return;
                    }
                    if app.gallery_open() {
                        app.gallery_key(event, window, cx);
                        return;
                    }
                    if app.active_section == ai_browser::Section::AiBrowser {
                        if !app.ai_browser.library.active && !app.filters_open() { app.model_key(event, window, cx); }
                        return;
                    }
                    if app.insights.open {
                        return;
                    }
                    if !app.grid_shortcuts_active(window, cx) {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "-" => app.set_card_size(app.display.size - 16., window, cx),
                        "+" | "=" => app.set_card_size(app.display.size + 16., window, cx),
                        "left" => app.grid_move(-1, 0, cx),
                        "right" => app.grid_move(1, 0, cx),
                        "up" => app.grid_move(0, -1, cx),
                        "down" => app.grid_move(0, 1, cx),
                        "enter" | "space" => app.open_selected(window, cx),
                        _ => {}
                    }
                },
            ))
            .on_action(cx.listener(|_, _: &MinimizeWindow, window, _| {
                window.minimize_window()
            }))
            .on_action(cx.listener(|_, _: &ToggleFullScreen, window, _| window.toggle_fullscreen()))
            .on_action(cx.listener(|_, _: &ZoomWindow, window, _| {
                window.zoom_window()
            }))
            .children(glass_canvas_needed.then(|| self.navigation_glass_element(glass_width, cx)).flatten())
            .children(glass_active.then(|| {
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(glass_width))
                    .right_0()
                    .bg(cx.theme().background)
            }))
            .child(workspace)
            .children(filters_modal)
            .children(archive_modal)
            .children(self.render_model_record(window_h.as_f32(), cx))
            .children(overlay)
            .children(vault_modal)
            .children(people_rename_modal)
            .children(face_reassign_modal)
            .children(about_modal)
            .children(guide_modal)
            .children(settings_modal)
            .children(image_text_modal)
            .children(command_palette_modal)
            .children(folder_manager_modal)
            .into_any_element()
    }
}

impl PhotosApp {
    /// Modal shown while creating a new vault (path chosen, password needed).
    fn render_vault_prompt(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let prompt = self.vault_prompt.as_ref()?;
        let file_name = prompt
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("New Vault")
            .to_string();
        let error = prompt.error.clone();
        let creating = prompt.mode == VaultPromptMode::Create;
        Some(
            div()
                .id("vault-prompt")
                .absolute()
                .inset_0()
                // Clicks beside the dialog must not reach the photos behind it.
                .occlude()
                .bg(gpui_kit::rgba(0x000000cc))
                .child(
                    div().absolute().inset_0().flex().items_center().justify_center().child(
                        div()
                            .w(px(420.))
                            .p_6()
                            .rounded(px(8.))
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(cx.theme().border)
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .child(if creating {
                                        "New Vault"
                                    } else {
                                        "Unlock Vault"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().secondary_foreground)
                                    .child(file_name),
                            )
                            .child(Input::new(&self.vault_password))
                            .children(creating.then(|| {
                                Input::new(&self.vault_confirm).into_any_element()
                            }))
                            .children(error.map(|err| {
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(err)
                                    .into_any_element()
                            }))
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new("vault-cancel")
                                            .label("Cancel")
                                            .disabled(prompt.request.is_some() && prompt.mode == VaultPromptMode::Create)
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.cancel_vault_prompt(window, cx)
                                            })),
                                    )
                                    .child(
                                        Button::new("vault-create")
                                            .primary()
                                            .label(if prompt.request.is_some() {
                                                "Working…"
                                            } else if creating {
                                                "Create"
                                            } else {
                                                "Unlock"
                                            })
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.submit_vault_prompt(window, cx)
                                            })),
                                    ),
                            ),
                    ),
                )
                .into_any_element(),
        )
    }

    /// Enlarged map overlay: drag to pan, scroll to zoom, arrows pan, Esc closes.
    fn render_map_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let _ = window;
        let Some(overlay) = self.map_overlay.as_ref() else {
            return div().into_any_element();
        };
        let point = overlay.point;
        let span = overlay.view.span_deg;
        let dark = cx.theme().mode.is_dark();
        let image = self.map_overlay_image(dark);
        div()
            .id("map-overlay-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui_kit::hsla(0., 0., 0.05, 0.92))
            .track_focus(&self.viewer_focus)
            .on_key_down(cx.listener(|app, event: &gpui_kit::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        app.close_map_overlay(cx);
                        app.focus_handle.focus(window, cx);
                    }
                    "left" => {
                        app.pan_map_overlay(40.0, 0.0);
                        cx.notify();
                    }
                    "right" => {
                        app.pan_map_overlay(-40.0, 0.0);
                        cx.notify();
                    }
                    "up" => {
                        app.pan_map_overlay(0.0, 40.0);
                        cx.notify();
                    }
                    "down" => {
                        app.pan_map_overlay(0.0, -40.0);
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .on_click(cx.listener(|app, _, window, cx| {
                app.close_map_overlay(cx);
                app.focus_handle.focus(window, cx);
            }))
            .child(
                div()
                    .id("map-overlay-panel")
                    .absolute()
                    .inset_0()
                    .p_6()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .on_mouse_move(cx.listener(
                        |app, event: &gpui_kit::MouseMoveEvent, _, cx| {
                            let Some(overlay) = &mut app.map_overlay else {
                                return;
                            };
                            let pos = (event.position.x.as_f32(), event.position.y.as_f32());
                            let prev = overlay.last_pos.replace(pos);
                            if event.pressed_button != Some(gpui_kit::MouseButton::Left) {
                                return;
                            }
                            let Some((lx, ly)) = prev else { return };
                            let (dx, dy) = (pos.0 - lx, pos.1 - ly);
                            app.pan_map_overlay(dx, dy);
                            cx.notify();
                        },
                    ))
                    .on_scroll(cx.listener(
                        |app, event: &gpui_kit::ScrollEvent, _, cx| {
                            if app.map_overlay.is_none() {
                                return;
                            }
                            let dy = match event.delta {
                                gpui_kit::ScrollDelta::Pixels(p) => p.y.as_f32(),
                                gpui_kit::ScrollDelta::Lines(p) => p.y * 20.0,
                            };
                            app.zoom_map_overlay(dy);
                            cx.notify();
                        },
                    ))
                    .child(
                        div()
                            .relative()
                            .w(px(MAP_OVERLAY_W as f32))
                            .h(px(MAP_OVERLAY_H as f32))
                            .rounded(px(6.))
                            .overflow_hidden()
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(match image {
                                Some(image) => img(image)
                                    .id("map-overlay-img")
                                    .size_full()
                                    .object_fit(gpui_kit::ObjectFit::Contain)
                                    .into_any_element(),
                                None => div().into_any_element(),
                            })
                            .child(map_scale_overlay(
                                span,
                                MAP_OVERLAY_H as f32,
                                MAP_OVERLAY_W as f32,
                                dark,
                            ))
                            .child(map_north_overlay(dark)),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(gpui_kit::hsla(0., 0., 1., 1.))
                                    .child(format!(
                                        "{}  ·  {:.1}° span",
                                        point.display_text(),
                                        span
                                    )),
                            )
                            .child(
                                Button::new("map-overlay-open-maps")
                                    .label("Open in Maps")
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.open_location_in_maps(point, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("map-overlay-close")
                                    .label("Close  (Esc)")
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.close_map_overlay(cx);
                                        app.focus_handle.focus(window, cx);
                                    })),
                            )
                            .child(
                                v_flex()
                                    .items_end()
                                    .gap_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui_kit::hsla(0., 0., 1., 0.78))
                                            .child("Offline map · Natural Earth"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(gpui_kit::hsla(0., 0., 1., 0.78))
                                            .child("Drag to pan · scroll to zoom · arrows pan"),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod guide_tests {
    use super::*;

    #[test]
    fn store_guide_describes_only_what_the_store_edition_has() {
        assert_eq!(guide_sections_for(false).len(), GUIDE_SECTIONS.len());
        for (from, _) in STORE_GUIDE_TEXT {
            assert!(GUIDE_SECTIONS.iter().any(|s| s.body.contains(from)), "{from}");
        }
        let store = guide_sections_for(true);
        assert!(store.len() > 10);
        for section in store {
            for word in ["AI Browser", "ivitai", "ivitAI", "anbooru", "NSFW", "GitHub", "Restart & Install", "Model Library", "odel record", "Model Record"] {
                assert!(!section.title.contains(word), "{}: {word}", section.title);
                assert!(!section.body.contains(word), "{}: {word}", section.title);
            }
        }
    }
}
