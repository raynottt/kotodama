#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    env,
    fs::{self, File},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use eframe::egui::{
    self, Color32, CursorIcon, FontId, RichText, TextureHandle, TextureOptions, Vec2,
};
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

mod motion;

// Centralized desktop layout tokens. Keep page geometry consistent across sections.
const SIDEBAR_WIDTH: f32 = 236.0;
const CONTENT_GUTTER_X: f32 = 34.0;
const CONTENT_GUTTER_Y: f32 = 26.0;
const MANGA_CARD_MIN_WIDTH: f32 = 188.0;
const MANGA_CARD_MAX_WIDTH: f32 = 216.0;
const GRID_GAP: f32 = 20.0;
const TITLEBAR_HEIGHT: f32 = 40.0;
const WINDOW_CONTROL_WIDTH: f32 = 46.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum UiLanguage {
    #[default]
    Russian,
    English,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum UiTheme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum HomeSection {
    #[default]
    Library,
    Browse,
    Activity,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum BookStatus {
    #[default]
    Reading,
    OnHold,
    Completed,
    Dropped,
}

impl BookStatus {
    fn label(self, language: UiLanguage) -> &'static str {
        match (self, language) {
            (Self::Reading, UiLanguage::Russian) => "Читаю",
            (Self::OnHold, UiLanguage::Russian) => "Отложено",
            (Self::Completed, UiLanguage::Russian) => "Завершено",
            (Self::Dropped, UiLanguage::Russian) => "Брошено",
            (Self::Reading, UiLanguage::English) => "Reading",
            (Self::OnHold, UiLanguage::English) => "On hold",
            (Self::Completed, UiLanguage::English) => "Completed",
            (Self::Dropped, UiLanguage::English) => "Dropped",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LibraryFilter {
    #[default]
    PickedUp,
    Reading,
    OnHold,
    Completed,
    Dropped,
}

impl LibraryFilter {
    fn label(self, language: UiLanguage) -> &'static str {
        match (self, language) {
            (Self::PickedUp, UiLanguage::Russian) => "Недавние",
            (Self::Reading, UiLanguage::Russian) => "Читаю",
            (Self::OnHold, UiLanguage::Russian) => "Отложено",
            (Self::Completed, UiLanguage::Russian) => "Завершено",
            (Self::Dropped, UiLanguage::Russian) => "Брошено",
            (Self::PickedUp, UiLanguage::English) => "Recent",
            (Self::Reading, UiLanguage::English) => "Reading",
            (Self::OnHold, UiLanguage::English) => "On Hold",
            (Self::Completed, UiLanguage::English) => "Completed",
            (Self::Dropped, UiLanguage::English) => "Dropped",
        }
    }

    const ALL: [Self; 5] = [
        Self::PickedUp,
        Self::Reading,
        Self::OnHold,
        Self::Completed,
        Self::Dropped,
    ];
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct UiPreferences {
    language: UiLanguage,
    theme: UiTheme,
    reduce_motion: bool,
    #[serde(default = "default_page_turn_sound")]
    page_turn_sound: bool,
}

fn default_page_turn_sound() -> bool {
    true
}

/// Sumi (墨) & Washi (和紙) semantic palette with Torii vermilion (朱色) accent.
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    reader_bg: Color32,
    titlebar: Color32,
    sidebar: Color32,
    card: Color32,
    card_soft: Color32,
    card_hover: Color32,
    text: Color32,
    muted: Color32,
    dim: Color32,
    accent: Color32,
    accent_bright: Color32,
    accent_soft: Color32,
    gold: Color32,
    outline: Color32,
    outline_strong: Color32,
    shadow: Color32,
}

impl Palette {
    fn for_theme(theme: UiTheme) -> Self {
        match theme {
            // Sumi-iro: warm pine-soot ink, aged hinoki shadow, vermilion seal.
            UiTheme::Dark => Self {
                bg: Color32::from_rgb(12, 11, 10),
                reader_bg: Color32::from_rgb(8, 8, 7),
                titlebar: Color32::from_rgb(16, 15, 13),
                sidebar: Color32::from_rgb(18, 16, 14),
                card: Color32::from_rgb(24, 22, 19),
                card_soft: Color32::from_rgb(30, 27, 24),
                card_hover: Color32::from_rgb(38, 34, 30),
                text: Color32::from_rgb(242, 237, 228),
                muted: Color32::from_rgb(160, 152, 140),
                dim: Color32::from_rgb(112, 105, 96),
                accent: Color32::from_rgb(212, 69, 53),
                accent_bright: Color32::from_rgb(232, 92, 74),
                accent_soft: Color32::from_rgba_unmultiplied(212, 69, 53, 30),
                gold: Color32::from_rgb(201, 164, 97),
                outline: Color32::from_rgba_unmultiplied(238, 226, 208, 22),
                outline_strong: Color32::from_rgba_unmultiplied(238, 226, 208, 44),
                shadow: Color32::from_rgba_unmultiplied(0, 0, 0, 118),
            },
            // Washi: warm handmade paper, sunlit hinoki timber, hanko vermilion.
            UiTheme::Light => Self {
                bg: Color32::from_rgb(245, 241, 232),
                reader_bg: Color32::from_rgb(235, 230, 219),
                titlebar: Color32::from_rgb(239, 234, 223),
                sidebar: Color32::from_rgb(236, 231, 220),
                card: Color32::from_rgb(252, 250, 245),
                card_soft: Color32::from_rgb(231, 225, 212),
                card_hover: Color32::from_rgb(243, 238, 228),
                text: Color32::from_rgb(28, 25, 22),
                muted: Color32::from_rgb(98, 90, 81),
                dim: Color32::from_rgb(138, 129, 118),
                accent: Color32::from_rgb(191, 54, 38),
                accent_bright: Color32::from_rgb(214, 72, 55),
                accent_soft: Color32::from_rgba_unmultiplied(191, 54, 38, 24),
                gold: Color32::from_rgb(156, 120, 56),
                outline: Color32::from_rgba_unmultiplied(46, 36, 26, 26),
                outline_strong: Color32::from_rgba_unmultiplied(46, 36, 26, 52),
                shadow: Color32::from_rgba_unmultiplied(36, 26, 16, 26),
            },
        }
    }

    fn lerp(a: Self, b: Self, t: f32) -> Self {
        let c = |from, to| motion::lerp_color(from, to, t);
        Self {
            bg: c(a.bg, b.bg),
            reader_bg: c(a.reader_bg, b.reader_bg),
            titlebar: c(a.titlebar, b.titlebar),
            sidebar: c(a.sidebar, b.sidebar),
            card: c(a.card, b.card),
            card_soft: c(a.card_soft, b.card_soft),
            card_hover: c(a.card_hover, b.card_hover),
            text: c(a.text, b.text),
            muted: c(a.muted, b.muted),
            dim: c(a.dim, b.dim),
            accent: c(a.accent, b.accent),
            accent_bright: c(a.accent_bright, b.accent_bright),
            accent_soft: c(a.accent_soft, b.accent_soft),
            gold: c(a.gold, b.gold),
            outline: c(a.outline, b.outline),
            outline_strong: c(a.outline_strong, b.outline_strong),
            shadow: c(a.shadow, b.shadow),
        }
    }
}

#[derive(Clone, Debug)]
enum PageSource {
    File(PathBuf),
    ZipEntry { archive: PathBuf, name: String },
}

type PageDecodeJob = (u64, u64, usize, PageSource);
type PageDecodeResult = (u64, u64, usize, Result<egui::ColorImage, String>);

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct ProgressEntry {
    page_index: usize,
    #[serde(default)]
    total_pages: usize,
    updated_at: u64,
    status: BookStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct ProgressDb {
    last_opened: Option<String>,
    entries: HashMap<String, ProgressEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FitMode {
    Page,
    Width,
    Height,
}

#[derive(Clone)]
struct PageTurnTransition {
    from_pages: Vec<(usize, TextureHandle)>,
    started_at: Option<Instant>,
    sweep_from_right: bool,
    animate: bool,
    play_sound: bool,
}

/// Optional audio device. If no output device is available, page turning remains silent
/// without affecting reading or producing an application error.
struct PageTurnAudio {
    output: Option<rodio::OutputStream>,
    initialization_attempted: bool,
}

impl PageTurnAudio {
    fn new() -> Self {
        Self {
            output: None,
            initialization_attempted: false,
        }
    }

    fn play(&mut self) {
        // Do not open an audio device until the first page-turn sound is actually needed.
        if !self.initialization_attempted {
            self.initialization_attempted = true;
            self.output = rodio::OutputStreamBuilder::open_default_stream().ok();
        }

        let Some(output) = self.output.as_ref() else {
            return;
        };
        let sound = include_bytes!("../assets/page-flip-sound.mp3");
        let decoder = rodio::Decoder::try_from(Cursor::new(&sound[..]));
        if let Ok(source) = decoder {
            use rodio::Source;
            output.mixer().add(
                source
                    .take_duration(Duration::from_millis(780))
                    .amplify(0.30),
            );
        }
    }
}

#[derive(Default)]
struct MotionState {
    theme_from: Option<Palette>,
    theme_started_at: Option<Instant>,
    cover_appeared_at: HashMap<String, Instant>,
}

impl MotionState {
    fn cover_alpha(&mut self, key: &str, ctx: &egui::Context, reduce_motion: bool) -> u8 {
        if reduce_motion {
            self.cover_appeared_at.remove(key);
            return 255;
        }
        let Some(started) = self.cover_appeared_at.get(key).copied() else {
            return 255;
        };
        let progress = (started.elapsed().as_secs_f32() / motion::COVER_FADE).clamp(0.0, 1.0);
        if progress >= 1.0 {
            self.cover_appeared_at.remove(key);
            255
        } else {
            ctx.request_repaint_after(motion::FRAME_INTERVAL);
            (motion::ease_out_cubic(progress) * 255.0).round() as u8
        }
    }
}

struct KotodamaApp {
    pages: Vec<PageSource>,
    spreads: Vec<Vec<usize>>,
    spread_index: usize,
    page_textures: HashMap<usize, TextureHandle>,
    page_errors: HashMap<usize, String>,
    page_pending: HashMap<usize, u64>,
    page_generation: u64,
    next_page_request_id: u64,
    page_job_tx: SyncSender<PageDecodeJob>,
    page_job_rx: Option<Receiver<PageDecodeJob>>,
    page_result_tx: Sender<PageDecodeResult>,
    page_job_live_ids: Arc<Mutex<HashSet<u64>>>,
    page_result_rx: Receiver<PageDecodeResult>,
    page_turn: Option<PageTurnTransition>,
    page_audio: PageTurnAudio,
    book_path: Option<PathBuf>,
    book_title: String,
    message: Option<String>,
    rtl: bool,
    progress: ProgressDb,
    preferences: UiPreferences,
    active_section: HomeSection,
    library_filter: LibraryFilter,
    library_search: String,
    focus_search_requested: bool,
    cover_textures: HashMap<String, TextureHandle>,
    cover_pending: HashSet<String>,
    cover_errors: HashMap<String, String>,
    cover_tx: Sender<(String, Result<egui::ColorImage, String>)>,
    cover_rx: Receiver<(String, Result<egui::ColorImage, String>)>,

    fit_mode: FitMode,
    zoom: f32,
    pan: Vec2,
    fullscreen: bool,
    immersive: bool,
    show_thumbnails: bool,
    last_interaction: Instant,
    section_changed_at: Instant,
    motion: MotionState,
}

impl KotodamaApp {
    fn new(cc: &eframe::CreationContext<'_>, launch_path: Option<PathBuf>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let preferences = load_preferences();
        apply_theme(&cc.egui_ctx, preferences.theme, preferences.reduce_motion);
        let progress = load_progress_db();
        let (cover_tx, cover_rx) = mpsc::channel();
        // Decoder threads are created on the first reader request, not on app startup.
        let (page_job_tx, page_job_rx) = mpsc::sync_channel(8);
        let (page_result_tx, page_result_rx) = mpsc::channel();
        let page_job_live_ids = Arc::new(Mutex::new(HashSet::new()));

        let mut app = Self {
            pages: Vec::new(),
            spreads: Vec::new(),
            spread_index: 0,
            page_textures: HashMap::new(),
            page_errors: HashMap::new(),
            page_pending: HashMap::new(),
            page_generation: 0,
            next_page_request_id: 1,
            page_job_tx,
            page_job_rx: Some(page_job_rx),
            page_result_tx,
            page_job_live_ids,
            page_result_rx,
            page_turn: None,
            page_audio: PageTurnAudio::new(),
            book_path: None,
            book_title: String::new(),
            message: None,
            rtl: true,
            progress,
            preferences,
            active_section: HomeSection::Library,
            library_filter: LibraryFilter::PickedUp,
            library_search: String::new(),
            focus_search_requested: false,
            cover_textures: HashMap::new(),
            cover_pending: HashSet::new(),
            cover_errors: HashMap::new(),
            cover_tx,
            cover_rx,
            fit_mode: FitMode::Page,
            zoom: 1.0,
            pan: Vec2::ZERO,
            fullscreen: false,
            immersive: false,
            show_thumbnails: false,
            last_interaction: Instant::now(),
            section_changed_at: Instant::now() - Duration::from_secs(1),
            motion: MotionState::default(),
        };

        if let Some(path) = launch_path {
            if path.exists() {
                app.open_path(path);
            }
        }
        app
    }

    fn palette(&self) -> Palette {
        let target = Palette::for_theme(self.preferences.theme);
        match (self.motion.theme_from, self.motion.theme_started_at) {
            (Some(from), Some(started)) => {
                let t = motion::ease_in_out_cubic(
                    (started.elapsed().as_secs_f32() / motion::THEME_TRANSITION).clamp(0.0, 1.0),
                );
                Palette::lerp(from, target, t)
            }
            _ => target,
        }
    }

    fn tick_motion(&mut self, ctx: &egui::Context) {
        if self.preferences.reduce_motion {
            self.motion.theme_from = None;
            self.motion.theme_started_at = None;
            return;
        }
        if let Some(started) = self.motion.theme_started_at {
            if started.elapsed().as_secs_f32() < motion::THEME_TRANSITION {
                let palette = self.palette();
                apply_theme_palette(
                    ctx,
                    self.preferences.theme,
                    palette,
                    self.preferences.reduce_motion,
                );
                ctx.request_repaint_after(motion::FRAME_INTERVAL);
            } else {
                self.motion.theme_from = None;
                self.motion.theme_started_at = None;
                apply_theme_palette(
                    ctx,
                    self.preferences.theme,
                    Palette::for_theme(self.preferences.theme),
                    self.preferences.reduce_motion,
                );
            }
        }
    }

    fn t(&self, ru: &'static str, en: &'static str) -> &'static str {
        match self.preferences.language {
            UiLanguage::Russian => ru,
            UiLanguage::English => en,
        }
    }

    fn set_language(&mut self, language: UiLanguage) {
        self.preferences.language = language;
        let _ = save_preferences(&self.preferences);
    }

    fn set_theme(&mut self, theme: UiTheme, ctx: &egui::Context) {
        if self.preferences.theme == theme {
            return;
        }

        let from = self.palette();
        self.preferences.theme = theme;
        if self.preferences.reduce_motion {
            self.motion.theme_from = None;
            self.motion.theme_started_at = None;
            apply_theme(ctx, theme, self.preferences.reduce_motion);
        } else {
            self.motion.theme_from = Some(from);
            self.motion.theme_started_at = Some(Instant::now());
            apply_theme_palette(ctx, theme, from, self.preferences.reduce_motion);
            ctx.request_repaint();
        }
        let _ = save_preferences(&self.preferences);
    }

    fn open_file_dialog(&mut self) {
        let selected = rfd::FileDialog::new()
            .add_filter(
                "Manga / images",
                &[
                    "cbz", "zip", "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff",
                ],
            )
            .pick_file();
        if let Some(path) = selected {
            self.open_path(path);
        }
    }

    fn open_folder_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.open_path(path);
        }
    }

    fn open_path(&mut self, path: PathBuf) {
        self.message = None;
        self.page_generation = self.page_generation.wrapping_add(1);
        self.cancel_pending_page_jobs();
        self.page_turn = None;
        self.page_textures.clear();
        self.page_errors.clear();
        self.pan = Vec2::ZERO;
        self.zoom = 1.0;
        self.fit_mode = FitMode::Page;

        let mut identity_path = path.clone();
        let mut selected_image_name: Option<String> = None;
        let pages_result = if path.is_dir() {
            collect_folder_pages(&path)
        } else {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if is_image_extension(&ext) {
                if let Some(parent) = path.parent() {
                    identity_path = parent.to_path_buf();
                    selected_image_name =
                        path.file_name().and_then(|s| s.to_str()).map(str::to_owned);
                    collect_folder_pages(parent)
                } else {
                    Err("Не удалось определить папку изображения".to_string())
                }
            } else if ext == "cbz" || ext == "zip" {
                collect_archive_pages(&path)
            } else if ext == "pdf" {
                Err(self.t(
                    "PDF пока не подключён. Сейчас доступны CBZ/ZIP и папки с изображениями.",
                    "PDF support is not connected yet. CBZ/ZIP and image folders are available.",
                ).to_string())
            } else if matches!(ext.as_str(), "cbr" | "rar" | "cb7" | "7z" | "cbt" | "tar") {
                Err(self.t(
                    "Формат .{ext} будет добавлен отдельным адаптером. Сейчас доступны CBZ и ZIP.",
                    "Format .{ext} will be added through a separate adapter. CBZ and ZIP are available now.",
                ).replace("{ext}", &ext))
            } else {
                Err(self
                    .t(
                        "Пока не поддерживается файл .{ext}",
                        "File format .{ext} is not supported yet",
                    )
                    .replace("{ext}", &ext))
            }
        };

        match pages_result {
            Ok(pages) if !pages.is_empty() => {
                self.pages = pages;
                self.spreads = build_spreads(self.pages.len());
                self.book_title = clean_book_title(&path);
                self.book_path = Some(identity_path.clone());

                let key = path_key(&identity_path);
                let saved_page = self.progress.entries.get(&key).map(|p| p.page_index);
                let page_to_restore = saved_page
                    .or_else(|| {
                        selected_image_name.as_ref().and_then(|selected| {
                            self.pages.iter().position(|source| match source {
                                PageSource::File(p) => {
                                    p.file_name().and_then(|s| s.to_str()) == Some(selected)
                                }
                                PageSource::ZipEntry { .. } => false,
                            })
                        })
                    })
                    .unwrap_or(0);
                self.spread_index = self
                    .spreads
                    .iter()
                    .position(|spread| spread.contains(&page_to_restore))
                    .unwrap_or(0);
                self.last_interaction = Instant::now();
                self.persist_progress();
            }
            Ok(_) => {
                self.message = Some(
                    self.t(
                        "В этой папке не найдены поддерживаемые изображения.",
                        "No supported images were found in this folder.",
                    )
                    .to_string(),
                )
            }
            Err(error) => self.message = Some(error),
        }
    }

    fn capture_page_turn(&self, forward: bool) -> Option<PageTurnTransition> {
        let current = self.spreads.get(self.spread_index)?;
        let from_pages: Vec<(usize, TextureHandle)> = current
            .iter()
            .filter_map(|index| {
                self.page_textures
                    .get(index)
                    .cloned()
                    .map(|texture| (*index, texture))
            })
            .collect();
        if from_pages.len() != current.len() || from_pages.is_empty() {
            return None;
        }
        Some(PageTurnTransition {
            from_pages,
            started_at: None,
            // Japanese forward reading turns from right to left; reverse reading does the opposite.
            sweep_from_right: if forward { self.rtl } else { !self.rtl },
            animate: !self.preferences.reduce_motion,
            play_sound: !self.preferences.reduce_motion && self.preferences.page_turn_sound,
        })
    }

    fn navigate_to_spread(&mut self, index: usize, forward: bool) {
        if index >= self.spreads.len() || index == self.spread_index {
            return;
        }
        let captured = self.capture_page_turn(forward);
        self.page_turn = captured.or_else(|| {
            self.page_turn.clone().map(|mut previous| {
                previous.started_at = None;
                previous.sweep_from_right = if forward { self.rtl } else { !self.rtl };
                previous.animate = !self.preferences.reduce_motion;
                previous.play_sound =
                    !self.preferences.reduce_motion && self.preferences.page_turn_sound;
                previous
            })
        });
        self.spread_index = index;
        self.pan = Vec2::ZERO;
        self.prune_page_cache();
        self.persist_progress();
    }

    fn next_spread(&mut self) {
        if self.spread_index + 1 < self.spreads.len() {
            self.navigate_to_spread(self.spread_index + 1, true);
        }
    }

    fn previous_spread(&mut self) {
        if self.spread_index > 0 {
            self.navigate_to_spread(self.spread_index - 1, false);
        }
    }

    fn jump_to_spread(&mut self, index: usize) {
        if index < self.spreads.len() && index != self.spread_index {
            self.navigate_to_spread(index, index > self.spread_index);
        }
    }

    fn prune_page_cache(&mut self) {
        // Keep exactly one spread behind, the current spread, and two spreads ahead.
        let (start, end) = page_cache_spread_bounds(self.spread_index, self.spreads.len());
        let keep: HashSet<usize> = self.spreads[start..end].iter().flatten().copied().collect();

        self.page_textures.retain(|index, _| keep.contains(index));
        self.page_errors.retain(|index, _| keep.contains(index));

        // Remove pending requests outside the active window. Their request IDs are
        // invalidated so queued jobs can be skipped and in-flight results discarded.
        let stale_ids: Vec<u64> = self
            .page_pending
            .iter()
            .filter_map(|(index, request_id)| (!keep.contains(index)).then_some(*request_id))
            .collect();
        self.page_pending.retain(|index, _| keep.contains(index));
        if let Ok(mut live_ids) = self.page_job_live_ids.lock() {
            for request_id in stale_ids {
                live_ids.remove(&request_id);
            }
        }
    }

    fn cancel_pending_page_jobs(&mut self) {
        self.page_pending.clear();
        if let Ok(mut live_ids) = self.page_job_live_ids.lock() {
            live_ids.clear();
        }
    }

    fn ensure_page_workers(&mut self, ctx: &egui::Context) {
        if let Some(jobs) = self.page_job_rx.take() {
            start_page_workers(
                3,
                jobs,
                self.page_result_tx.clone(),
                ctx.clone(),
                Arc::clone(&self.page_job_live_ids),
            );
        }
    }

    fn current_page_index(&self) -> usize {
        self.spreads
            .get(self.spread_index)
            .and_then(|spread| spread.first())
            .copied()
            .unwrap_or(0)
    }

    fn current_page_label(&self) -> String {
        self.spreads
            .get(self.spread_index)
            .map(|spread| {
                if spread.len() == 2 {
                    let a = spread[0] + 1;
                    let b = spread[1] + 1;
                    format!("{a}–{b} / {}", self.pages.len())
                } else {
                    format!(
                        "{} / {}",
                        spread.first().copied().unwrap_or(0) + 1,
                        self.pages.len()
                    )
                }
            })
            .unwrap_or_else(|| "—".to_string())
    }

    fn persist_progress(&mut self) {
        let Some(path) = self.book_path.as_ref() else {
            return;
        };
        let key = path_key(path);
        let page_index = self.current_page_index();
        let previous = self.progress.entries.get(&key).cloned().unwrap_or_default();
        self.progress.entries.insert(
            key.clone(),
            ProgressEntry {
                page_index,
                total_pages: self.pages.len(),
                updated_at: now_unix(),
                status: previous.status,
            },
        );
        self.progress.last_opened = Some(key);
        if let Err(error) = save_progress_db(&self.progress) {
            self.message = Some(format!("Не удалось сохранить прогресс: {error}"));
        }
    }

    /// Enqueue page decoding; never decode or convert page pixels on the UI thread.
    fn ensure_texture(&mut self, index: usize, ctx: &egui::Context) {
        if self.page_textures.contains_key(&index)
            || self.page_errors.contains_key(&index)
            || self.page_pending.contains_key(&index)
        {
            return;
        }
        let Some(source) = self.pages.get(index).cloned() else {
            return;
        };
        self.ensure_page_workers(ctx);

        let request_id = self.next_page_request_id;
        self.next_page_request_id = self.next_page_request_id.wrapping_add(1).max(1);
        self.page_pending.insert(index, request_id);
        if let Ok(mut live_ids) = self.page_job_live_ids.lock() {
            live_ids.insert(request_id);
        } else {
            self.page_pending.remove(&index);
            self.page_errors
                .insert(index, "Очередь загрузки страниц недоступна".to_owned());
            return;
        }

        match self
            .page_job_tx
            .try_send((self.page_generation, request_id, index, source))
        {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                if self.page_pending.get(&index) == Some(&request_id) {
                    self.page_pending.remove(&index);
                }
                if let Ok(mut live_ids) = self.page_job_live_ids.lock() {
                    live_ids.remove(&request_id);
                }
            }
            Err(TrySendError::Disconnected(_)) => {
                if self.page_pending.get(&index) == Some(&request_id) {
                    self.page_pending.remove(&index);
                }
                if let Ok(mut live_ids) = self.page_job_live_ids.lock() {
                    live_ids.remove(&request_id);
                }
                self.page_errors
                    .insert(index, "Очередь загрузки страниц остановлена".to_owned());
            }
        }
    }

    fn poll_page_jobs(&mut self, ctx: &egui::Context) {
        while let Ok((generation, request_id, index, result)) = self.page_result_rx.try_recv() {
            let was_live = self
                .page_job_live_ids
                .lock()
                .map(|mut live_ids| live_ids.remove(&request_id))
                .unwrap_or(false);
            let is_current_request = self.page_pending.get(&index) == Some(&request_id);

            // Both the book generation and per-request ID must match. This prevents
            // an old prefetch for the same page index from entering the current cache.
            if generation != self.page_generation || !was_live || !is_current_request {
                continue;
            }
            self.page_pending.remove(&index);
            match result {
                Ok(color_image) => {
                    let texture = ctx.load_texture(
                        format!("kotodama-page-{generation}-{index}"),
                        color_image,
                        TextureOptions::LINEAR,
                    );
                    self.page_textures.insert(index, texture);
                }
                Err(error) => {
                    self.page_errors.insert(index, error);
                }
            }
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        self.last_interaction = Instant::now();
    }

    fn ensure_library_cover(&mut self, ctx: &egui::Context, key: &str) {
        if self.cover_textures.contains_key(key)
            || self.cover_pending.contains(key)
            || self.cover_errors.contains_key(key)
            || self.cover_pending.len() >= 2
        {
            return;
        }

        let key_owned = key.to_owned();
        let path = PathBuf::from(key);
        let sender = self.cover_tx.clone();
        let worker_ctx = ctx.clone();
        self.cover_pending.insert(key_owned.clone());

        let worker_key = key_owned.clone();
        let spawn = thread::Builder::new()
            .name("kotodama-cover-loader".to_owned())
            .spawn(move || {
                let result = load_cover_color_image(&path);
                let _ = sender.send((worker_key, result));
                worker_ctx.request_repaint();
            });

        if let Err(error) = spawn {
            self.cover_pending.remove(&key_owned);
            self.cover_errors.insert(
                key_owned,
                format!("Не удалось запустить загрузчик обложки: {error}"),
            );
        }
    }

    fn poll_cover_jobs(&mut self, ctx: &egui::Context) {
        let mut any_received = false;
        while let Ok((key, result)) = self.cover_rx.try_recv() {
            any_received = true;
            self.cover_pending.remove(&key);
            match result {
                Ok(color_image) => {
                    let texture = ctx.load_texture(
                        format!("kotodama-cover-{}", self.cover_textures.len()),
                        color_image,
                        TextureOptions::LINEAR,
                    );
                    self.cover_textures.insert(key.clone(), texture);
                    self.motion.cover_appeared_at.insert(key, Instant::now());
                }
                Err(error) => {
                    self.cover_errors.insert(key, error);
                }
            }
        }
        if any_received && self.cover_pending.is_empty() {
            mimalloc_collect();
        }
    }

    fn set_book_status(&mut self, key: &str, status: BookStatus) {
        if let Some(entry) = self.progress.entries.get_mut(key) {
            entry.status = status;
            entry.updated_at = now_unix();
            if let Err(error) = save_progress_db(&self.progress) {
                self.message = Some(format!("Не удалось сохранить статус: {error}"));
            }
        }
    }

    fn show_library_content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let language = self.preferences.language;
        let reduce_motion = self.preferences.reduce_motion;

        let mut all_books: Vec<(String, ProgressEntry)> = self
            .progress
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.clone()))
            .collect();
        all_books.sort_by(|a, b| b.1.updated_at.cmp(&a.1.updated_at));

        let total_titles = all_books.len();
        let reading_titles = all_books
            .iter()
            .filter(|(_, entry)| entry.status == BookStatus::Reading)
            .count();
        let query = self.library_search.trim().to_lowercase();
        let header_width = ui.available_width();

        let mut books: Vec<(String, ProgressEntry)> = all_books
            .iter()
            .filter(|(_, entry)| match self.library_filter {
                LibraryFilter::PickedUp => true,
                LibraryFilter::Reading => entry.status == BookStatus::Reading,
                LibraryFilter::OnHold => entry.status == BookStatus::OnHold,
                LibraryFilter::Completed => entry.status == BookStatus::Completed,
                LibraryFilter::Dropped => entry.status == BookStatus::Dropped,
            })
            .filter(|(key, _)| {
                if query.is_empty() {
                    return true;
                }
                let path = PathBuf::from(key);
                let title = clean_book_title(&path);
                title.to_lowercase().contains(&query) || key.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        books.sort_by(|a, b| b.1.updated_at.cmp(&a.1.updated_at));

        // Editorial header: clean left title/stats block + right-aligned search & vermilion primary CTA.
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new(self.t("Библиотека", "Library"))
                        .size(28.0)
                        .strong()
                        .color(p.text),
                );
                let subtitle = if reading_titles > 0 {
                    format!(
                        "{}  ·  {} {}  ·  {}",
                        title_count_label(total_titles, language),
                        reading_titles,
                        self.t("в процессе", "reading now"),
                        self.t("локальный архив", "local archive"),
                    )
                } else {
                    format!(
                        "{}  ·  {}",
                        title_count_label(total_titles, language),
                        self.t("личная коллекция", "personal collection"),
                    )
                };
                ui.label(RichText::new(subtitle).size(12.5).color(p.muted));
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                if total_titles > 0 {
                    let add_width = if header_width < 840.0 { 130.0 } else { 148.0 };
                    let add_id = ui.make_persistent_id("library-add-manga");
                    let add = motion_button(
                        ui,
                        add_id,
                        self.t("+  Добавить", "+  Add manga"),
                        Vec2::new(add_width, 38.0),
                        p,
                        reduce_motion,
                    );
                    if add.clicked() {
                        self.open_file_dialog();
                    }
                    add.on_hover_text(self.t(
                        "Импортировать CBZ, ZIP или папку",
                        "Import CBZ, ZIP or an image folder",
                    ));
                }

                let search_width = if header_width < 820.0 {
                    180.0
                } else if header_width < 1040.0 {
                    220.0
                } else {
                    260.0
                };
                let search_hint = self.t(
                    "Поиск по коллекции  (Ctrl+F)",
                    "Search collection  (Ctrl+F)",
                );
                draw_search_input(
                    ui,
                    &mut self.library_search,
                    search_hint,
                    search_width,
                    p,
                    &mut self.focus_search_requested,
                );
            });
        });

        ui.add_space(20.0);

        // Status filter rail with smooth sliding vermilion underline and pill highlight.
        let rail = egui::Frame::new()
            .fill(p.card_soft)
            .stroke(egui::Stroke::new(1.0, p.outline))
            .corner_radius(egui::CornerRadius::same(11))
            .inner_margin(egui::Margin::symmetric(5, 5));

        let mut filter_rects: Vec<(LibraryFilter, egui::Rect)> =
            Vec::with_capacity(LibraryFilter::ALL.len());
        rail.show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for filter in LibraryFilter::ALL {
                    let count = match filter {
                        LibraryFilter::PickedUp => total_titles,
                        LibraryFilter::Reading => all_books
                            .iter()
                            .filter(|(_, e)| e.status == BookStatus::Reading)
                            .count(),
                        LibraryFilter::OnHold => all_books
                            .iter()
                            .filter(|(_, e)| e.status == BookStatus::OnHold)
                            .count(),
                        LibraryFilter::Completed => all_books
                            .iter()
                            .filter(|(_, e)| e.status == BookStatus::Completed)
                            .count(),
                        LibraryFilter::Dropped => all_books
                            .iter()
                            .filter(|(_, e)| e.status == BookStatus::Dropped)
                            .count(),
                    };
                    let selected = self.library_filter == filter;
                    let id = ui.make_persistent_id(("library-filter", filter as u8));
                    let response = filter_tab_button(
                        ui,
                        id,
                        filter.label(language),
                        count,
                        p,
                        reduce_motion,
                        selected,
                    );
                    if response.clicked() {
                        self.library_filter = filter;
                    }
                    filter_rects.push((filter, response.rect));
                }
            });
        });

        if let Some((_, target_rect)) = filter_rects
            .iter()
            .find(|(filter, _)| *filter == self.library_filter)
        {
            let marker_id = ui.make_persistent_id("library-filter-marker");
            let marker_x = motion::value(
                ui.ctx(),
                marker_id.with("x"),
                target_rect.center().x,
                motion::NAV_INDICATOR,
                reduce_motion,
            );
            let marker_w = motion::value(
                ui.ctx(),
                marker_id.with("w"),
                (target_rect.width() - 26.0).max(20.0),
                motion::NAV_INDICATOR,
                reduce_motion,
            );
            let marker_y = target_rect.bottom() - 1.5;
            let marker = egui::Rect::from_center_size(
                egui::pos2(marker_x, marker_y),
                Vec2::new(marker_w, 2.0),
            );
            ui.painter()
                .rect_filled(marker, egui::CornerRadius::same(1), p.accent);
        }

        ui.add_space(20.0);

        if books.is_empty() {
            let is_empty_library = total_titles == 0;
            let title = if is_empty_library {
                self.t(
                    "Тишина перед первой страницей",
                    "Silence before the first page",
                )
            } else if !query.is_empty() {
                self.t("Ничего не найдено", "No matching titles")
            } else {
                self.t("В этой категории пока пусто", "Nothing in this shelf yet")
            };
            let description = if is_empty_library {
                self.t(
                    "Перетащи CBZ, ZIP или папку со сканами прямо в окно — файлы останутся локально.",
                    "Drop a CBZ, ZIP or scan folder right into the window — your files stay local.",
                )
            } else if !query.is_empty() {
                self.t(
                    "Попробуй другой запрос или сбрось фильтр поиска.",
                    "Try a different query or clear your search.",
                )
            } else {
                self.t(
                    "Выбери другую полку или вернись к недавним произведениям.",
                    "Switch to another filter or return to recent titles.",
                )
            };

            surface_card(ui, p, |ui| {
                ui.set_min_height(250.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    let (emblem_rect, _) =
                        ui.allocate_exact_size(Vec2::new(56.0, 50.0), egui::Sense::hover());
                    paint_torii_icon(ui.painter(), emblem_rect, p.accent, 2.4);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("言霊")
                            .size(14.0)
                            .color(p.muted)
                            .extra_letter_spacing(3.0),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new(title).size(19.0).strong().color(p.text));
                    ui.add_space(5.0);
                    ui.label(RichText::new(description).size(13.0).color(p.muted));
                    ui.add_space(18.0);
                    if is_empty_library {
                        let add_id = ui.make_persistent_id("library-empty-add");
                        let add = motion_button(
                            ui,
                            add_id,
                            self.t("+  Добавить мангу", "+  Add manga"),
                            Vec2::new(168.0, 40.0),
                            p,
                            reduce_motion,
                        );
                        if add.clicked() {
                            self.open_file_dialog();
                        }
                    } else if !query.is_empty() {
                        let clear_id = ui.make_persistent_id("library-empty-clear");
                        if secondary_button(
                            ui,
                            clear_id,
                            self.t("Очистить поиск", "Clear search"),
                            Vec2::new(148.0, 36.0),
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.library_search.clear();
                        }
                    } else {
                        let recent_id = ui.make_persistent_id("library-empty-recent");
                        if secondary_button(
                            ui,
                            recent_id,
                            self.t("Показать недавние", "Show recent"),
                            Vec2::new(164.0, 36.0),
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.library_filter = LibraryFilter::PickedUp;
                        }
                    }
                    ui.add_space(14.0);
                });
            });
            return;
        }

        // Responsive, row-virtualized gallery grid.
        let available_width = ui.available_width().max(MANGA_CARD_MIN_WIDTH);
        let columns = (((available_width + GRID_GAP) / (MANGA_CARD_MIN_WIDTH + GRID_GAP)).floor()
            as usize)
            .clamp(1, 7);
        let card_width = ((available_width - GRID_GAP * (columns.saturating_sub(1) as f32))
            / columns as f32)
            .clamp(MANGA_CARD_MIN_WIDTH, MANGA_CARD_MAX_WIDTH);
        let cover_width = card_width - 20.0;
        let cover_height = cover_width * 1.48;
        let card_height = cover_height + 112.0;
        let row_height = card_height + GRID_GAP;
        let row_count = (books.len() + columns - 1) / columns;
        let ctx = ui.ctx().clone();
        let mut open_path: Option<PathBuf> = None;
        let mut status_updates: Vec<(String, BookStatus)> = Vec::new();
        let mut remove_keys: Vec<String> = Vec::new();
        let mut visible_cover_keys: HashSet<String> = HashSet::new();

        egui::ScrollArea::vertical()
            .id_salt("kotodama-library-grid")
            .auto_shrink([false, false])
            .show_rows(ui, row_height, row_count, |ui, row_range| {
                for row in row_range {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GRID_GAP;
                        let start = row * columns;
                        let end = (start + columns).min(books.len());
                        for (key, entry) in &books[start..end] {
                            visible_cover_keys.insert(key.clone());
                            self.ensure_library_cover(&ctx, key);
                            let path = PathBuf::from(key);
                            let title = clean_book_title(&path);
                            let texture = self.cover_textures.get(key).cloned();
                            let cover_loading = self.cover_pending.contains(key);
                            let cover_alpha = self.motion.cover_alpha(key, &ctx, reduce_motion);
                            let total_pages = entry.total_pages;
                            let current_page = (entry.page_index + 1).min(total_pages.max(1));

                            ui.allocate_ui_with_layout(
                                Vec2::new(card_width, card_height),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    egui::Frame::new()
                                        .fill(p.card)
                                        .stroke(egui::Stroke::new(1.0, p.outline))
                                        .corner_radius(egui::CornerRadius::same(13))
                                        .inner_margin(egui::Margin::same(10))
                                        .shadow(egui::epaint::Shadow {
                                            offset: [0, 6],
                                            blur: 18,
                                            spread: 0,
                                            color: p.shadow,
                                        })
                                        .show(ui, |ui| {
                                            ui.spacing_mut().item_spacing.y = 6.0;

                                            let (cover_rect, cover_response) = ui
                                                .allocate_exact_size(
                                                    Vec2::new(cover_width, cover_height),
                                                    egui::Sense::click(),
                                                );
                                            let hover = motion::boolean(
                                                ui.ctx(),
                                                cover_response.id,
                                                cover_response.hovered(),
                                                motion::CARD_HOVER,
                                                reduce_motion,
                                            );
                                            let visual_rect =
                                                cover_rect.translate(Vec2::new(0.0, -3.5 * hover));

                                            // Soft ground shadow beneath lifted cover.
                                            if hover > 0.005 {
                                                ui.painter().rect_filled(
                                                    visual_rect.translate(Vec2::new(0.0, 6.0)),
                                                    egui::CornerRadius::same(9),
                                                    p.shadow.gamma_multiply(hover * 0.9),
                                                );
                                            }

                                            ui.painter().rect_filled(
                                                visual_rect,
                                                egui::CornerRadius::same(8),
                                                p.card_soft,
                                            );

                                            if let Some(texture) = texture.as_ref() {
                                                let uv = cover_crop_uv(
                                                    texture.size_vec2(),
                                                    visual_rect.size(),
                                                );
                                                paint_rounded_image(
                                                    ui,
                                                    texture,
                                                    visual_rect,
                                                    uv,
                                                    8,
                                                    Color32::from_white_alpha(cover_alpha),
                                                );
                                            } else if cover_loading {
                                                if !reduce_motion {
                                                    let phase = (ui.ctx().input(|input| input.time)
                                                        as f32
                                                        * 0.55)
                                                        .fract();
                                                    let band_x = visual_rect.left()
                                                        - visual_rect.width() * 0.35
                                                        + phase * visual_rect.width() * 1.70;
                                                    let band = egui::Rect::from_min_max(
                                                        egui::pos2(band_x, visual_rect.top()),
                                                        egui::pos2(
                                                            band_x + visual_rect.width() * 0.25,
                                                            visual_rect.bottom(),
                                                        ),
                                                    )
                                                    .intersect(visual_rect);
                                                    ui.painter().rect_filled(
                                                        band,
                                                        egui::CornerRadius::same(8),
                                                        p.text.gamma_multiply(0.055),
                                                    );
                                                    ui.ctx().request_repaint_after(
                                                        Duration::from_millis(36),
                                                    );
                                                }
                                                ui.painter().text(
                                                    egui::pos2(
                                                        visual_rect.center().x,
                                                        visual_rect.bottom() - 18.0,
                                                    ),
                                                    egui::Align2::CENTER_CENTER,
                                                    self.t("Загрузка…", "Loading…"),
                                                    FontId::proportional(10.5),
                                                    p.muted,
                                                );
                                            } else {
                                                let torii_box = egui::Rect::from_center_size(
                                                    visual_rect.center() - Vec2::new(0.0, 12.0),
                                                    Vec2::new(36.0, 32.0),
                                                );
                                                paint_torii_icon(
                                                    ui.painter(),
                                                    torii_box,
                                                    p.accent.gamma_multiply(0.6),
                                                    1.8,
                                                );
                                                let initials: String =
                                                    title.chars().take(2).collect();
                                                ui.painter().text(
                                                    visual_rect.center() + Vec2::new(0.0, 22.0),
                                                    egui::Align2::CENTER_CENTER,
                                                    if initials.is_empty() {
                                                        "言霊"
                                                    } else {
                                                        initials.as_str()
                                                    },
                                                    FontId::proportional(15.0),
                                                    p.muted,
                                                );
                                            }

                                            // Top-right progress badge on cover (quiet, crisp mono typography).
                                            if total_pages > 0 {
                                                let pct = ((current_page as f32
                                                    / total_pages as f32)
                                                    * 100.0)
                                                    .round()
                                                    as u32;
                                                let badge_text = format!("{pct}%");
                                                let badge_rect = egui::Rect::from_min_size(
                                                    egui::pos2(
                                                        visual_rect.right() - 44.0,
                                                        visual_rect.top() + 8.0,
                                                    ),
                                                    Vec2::new(36.0, 20.0),
                                                );
                                                ui.painter().rect_filled(
                                                    badge_rect,
                                                    egui::CornerRadius::same(6),
                                                    Color32::from_rgba_unmultiplied(
                                                        14, 13, 12, 185,
                                                    ),
                                                );
                                                ui.painter().text(
                                                    badge_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    badge_text,
                                                    FontId::monospace(10.0),
                                                    Color32::from_rgb(242, 237, 228),
                                                );
                                            }

                                            // Hover veil + floating vermilion-accented Continue pill.
                                            if hover > 0.01 {
                                                ui.painter().rect_filled(
                                                    visual_rect,
                                                    egui::CornerRadius::same(8),
                                                    Color32::from_black_alpha((hover * 56.0) as u8),
                                                );
                                                let pill = egui::Rect::from_center_size(
                                                    egui::pos2(
                                                        visual_rect.center().x,
                                                        visual_rect.bottom() - 24.0
                                                            + (1.0 - hover) * 6.0,
                                                    ),
                                                    Vec2::new(112.0, 28.0),
                                                );
                                                ui.painter().rect_filled(
                                                    pill,
                                                    egui::CornerRadius::same(14),
                                                    Color32::from_rgba_unmultiplied(
                                                        18,
                                                        16,
                                                        14,
                                                        (hover * 232.0) as u8,
                                                    ),
                                                );
                                                ui.painter().rect_stroke(
                                                    pill,
                                                    egui::CornerRadius::same(14),
                                                    egui::Stroke::new(
                                                        1.0,
                                                        p.accent.gamma_multiply(hover * 0.85),
                                                    ),
                                                    egui::StrokeKind::Inside,
                                                );
                                                ui.painter().text(
                                                    pill.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    self.t("Продолжить", "Continue"),
                                                    FontId::proportional(11.5),
                                                    Color32::from_rgba_unmultiplied(
                                                        245,
                                                        240,
                                                        232,
                                                        (hover * 255.0) as u8,
                                                    ),
                                                );
                                            }

                                            let cover_border =
                                                motion::lerp_color(p.outline, p.accent, hover);
                                            ui.painter().rect_stroke(
                                                visual_rect,
                                                egui::CornerRadius::same(8),
                                                egui::Stroke::new(
                                                    if hover > 0.3 { 1.25 } else { 1.0 },
                                                    cover_border,
                                                ),
                                                egui::StrokeKind::Inside,
                                            );

                                            if cover_response.clicked() && path.exists() {
                                                open_path = Some(path.clone());
                                            }
                                            cover_response
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(
                                                    self.t("Открыть произведение", "Open title"),
                                                );

                                            // Red-thread progress line right below the cover.
                                            let progress = if total_pages > 0 {
                                                (current_page as f32 / total_pages as f32)
                                                    .clamp(0.0, 1.0)
                                            } else {
                                                0.0
                                            };
                                            let (bar_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(cover_width, 2.5),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                bar_rect,
                                                egui::CornerRadius::same(2),
                                                p.outline,
                                            );
                                            if progress > 0.001 {
                                                ui.painter().rect_filled(
                                                    egui::Rect::from_min_size(
                                                        bar_rect.min,
                                                        Vec2::new(
                                                            (bar_rect.width() * progress).max(4.0),
                                                            bar_rect.height(),
                                                        ),
                                                    ),
                                                    egui::CornerRadius::same(2),
                                                    p.accent,
                                                );
                                            }

                                            // Title (fixed 2-line box so rows stay aligned).
                                            let title_display = truncate_chars(&title, 34);
                                            let title_response = ui.add_sized(
                                                [cover_width, 34.0],
                                                egui::Label::new(
                                                    RichText::new(title_display)
                                                        .size(13.5)
                                                        .strong()
                                                        .color(p.text),
                                                )
                                                .wrap(),
                                            );
                                            title_response.on_hover_text(title.as_str());

                                            // Footer row: quiet status pill + page counter + overflow menu.
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let st_color = status_color(
                                                    entry.status,
                                                    self.preferences.theme,
                                                );
                                                ui.scope(|ui| {
                                                    let w = &mut ui.style_mut().visuals.widgets;
                                                    w.inactive.weak_bg_fill = p.card_soft;
                                                    w.inactive.bg_fill = p.card_soft;
                                                    w.inactive.bg_stroke =
                                                        egui::Stroke::new(1.0, p.outline);
                                                    w.hovered.weak_bg_fill = p.card_hover;
                                                    w.hovered.bg_stroke =
                                                        egui::Stroke::new(1.0, p.outline_strong);
                                                    w.inactive.corner_radius =
                                                        egui::CornerRadius::same(6);
                                                    w.hovered.corner_radius =
                                                        egui::CornerRadius::same(6);
                                                    ui.spacing_mut().button_padding =
                                                        Vec2::new(7.0, 3.0);

                                                    let badge = ui.menu_button(
                                                        RichText::new(format!(
                                                            "● {}",
                                                            entry.status.label(language)
                                                        ))
                                                        .size(10.5)
                                                        .strong()
                                                        .color(st_color),
                                                        |menu| {
                                                            let mut selected = entry.status;
                                                            for status in [
                                                                BookStatus::Reading,
                                                                BookStatus::OnHold,
                                                                BookStatus::Completed,
                                                                BookStatus::Dropped,
                                                            ] {
                                                                menu.selectable_value(
                                                                    &mut selected,
                                                                    status,
                                                                    status.label(language),
                                                                );
                                                            }
                                                            if selected != entry.status {
                                                                status_updates
                                                                    .push((key.clone(), selected));
                                                            }
                                                        },
                                                    );
                                                    badge
                                                        .response
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .on_hover_text(
                                                            self.t(
                                                                "Изменить статус",
                                                                "Change status",
                                                            ),
                                                        );
                                                });

                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        ui.scope(|ui| {
                                                            let w =
                                                                &mut ui.style_mut().visuals.widgets;
                                                            w.inactive.weak_bg_fill =
                                                                Color32::TRANSPARENT;
                                                            w.inactive.bg_fill =
                                                                Color32::TRANSPARENT;
                                                            w.inactive.bg_stroke =
                                                                egui::Stroke::NONE;
                                                            w.hovered.weak_bg_fill = p.card_hover;
                                                            w.hovered.bg_stroke =
                                                                egui::Stroke::NONE;
                                                            ui.spacing_mut().button_padding =
                                                                Vec2::new(5.0, 2.0);

                                                            let more =
                                                                ui.menu_button(
                                                                    RichText::new("···")
                                                                        .size(13.0)
                                                                        .color(p.muted),
                                                                    |menu| {
                                                                        if menu
                                                                            .button(self.t(
                                                                                "Открыть",
                                                                                "Open",
                                                                            ))
                                                                            .clicked()
                                                                        {
                                                                            open_path =
                                                                                Some(path.clone());
                                                                        }
                                                                        menu.separator();
                                                                        if menu
                                                                        .button(self.t(
                                                                            "Убрать из библиотеки",
                                                                            "Remove from library",
                                                                        ))
                                                                        .clicked()
                                                                    {
                                                                        remove_keys
                                                                            .push(key.clone());
                                                                    }
                                                                    },
                                                                );
                                                            more.response.on_hover_cursor(
                                                                CursorIcon::PointingHand,
                                                            );
                                                        });

                                                        let page_label = if total_pages > 0 {
                                                            format!("{current_page}/{total_pages}")
                                                        } else {
                                                            format!("p.{}", entry.page_index + 1)
                                                        };
                                                        ui.label(
                                                            RichText::new(page_label)
                                                                .size(10.0)
                                                                .color(p.dim)
                                                                .monospace(),
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                },
                            );
                        }
                    });
                    ui.add_space(GRID_GAP);
                }
            });

        if let Some(last_key) = self.progress.last_opened.as_ref() {
            visible_cover_keys.insert(last_key.clone());
        }
        self.cover_textures
            .retain(|key, _| visible_cover_keys.contains(key));
        self.motion
            .cover_appeared_at
            .retain(|key, _| visible_cover_keys.contains(key));
        self.cover_errors
            .retain(|key, _| self.progress.entries.contains_key(key));

        if let Some(path) = open_path {
            self.open_path(path);
        }
        for (key, status) in status_updates {
            self.set_book_status(&key, status);
        }
        if !remove_keys.is_empty() {
            for key in remove_keys {
                self.progress.entries.remove(&key);
                self.cover_textures.remove(&key);
                self.cover_errors.remove(&key);
                self.motion.cover_appeared_at.remove(&key);
            }
            if self
                .progress
                .last_opened
                .as_ref()
                .is_some_and(|key| !self.progress.entries.contains_key(key))
            {
                self.progress.last_opened = None;
            }
            if let Err(error) = save_progress_db(&self.progress) {
                self.message = Some(format!(
                    "{}: {error}",
                    self.t("Не удалось сохранить библиотеку", "Could not save library")
                ));
            }
        }
    }

    fn show_home(&mut self, root_ui: &mut egui::Ui) {
        let p = self.palette();
        let ctx = root_ui.ctx().clone();
        let last_key = self.progress.last_opened.clone();
        if let Some(key) = last_key.as_ref() {
            if self.progress.entries.contains_key(key) {
                self.ensure_library_cover(&ctx, key);
            }
        }
        let mut open_recent: Option<PathBuf> = None;

        // Clean borderless sidebar: only a single 1px hairline on the right edge (no boxy 4-side frame).
        egui::Panel::left("kotodama-sidebar")
            .exact_size(SIDEBAR_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(egui::Margin::symmetric(16, 18)),
            )
            .show(root_ui, |ui| {
                ui.set_min_height(ui.available_height());

                // Right vertical hairline divider.
                let panel_rect = ui.max_rect().expand2(Vec2::new(16.0, 18.0));
                ui.painter().line_segment(
                    [
                        egui::pos2(panel_rect.right() - 0.5, panel_rect.top()),
                        egui::pos2(panel_rect.right() - 0.5, panel_rect.bottom()),
                    ],
                    egui::Stroke::new(1.0, p.outline),
                );

                ui.label(
                    RichText::new(self.t("КОЛЛЕКЦИЯ", "COLLECTION"))
                        .size(10.0)
                        .strong()
                        .color(p.dim)
                        .extra_letter_spacing(1.4),
                );
                ui.add_space(10.0);

                let mut nav_rects: Vec<(HomeSection, egui::Rect)> = Vec::with_capacity(3);
                for (section, label) in [
                    (HomeSection::Library, self.t("Библиотека", "Library")),
                    (HomeSection::Browse, self.t("Импорт", "Import")),
                    (HomeSection::Activity, self.t("История", "History")),
                ] {
                    let selected = self.active_section == section;
                    let nav_id = ui.make_persistent_id(("sidebar-nav", section as u8));
                    let width = ui.available_width();
                    let response = sidebar_nav_button(
                        ui,
                        nav_id,
                        section,
                        label,
                        Vec2::new(width, 38.0),
                        p,
                        self.preferences.reduce_motion,
                        selected,
                    );
                    if response.clicked() && self.active_section != section {
                        self.active_section = section;
                        self.section_changed_at = Instant::now();
                    }
                    nav_rects.push((section, response.rect));
                    ui.add_space(4.0);
                }

                // Sliding vermilion thread indicator on active primary navigation item.
                if let Some((_, target_rect)) = nav_rects
                    .iter()
                    .find(|(section, _)| *section == self.active_section)
                {
                    let marker_id = ui.make_persistent_id("sidebar-active-marker");
                    let marker_y = motion::value(
                        ui.ctx(),
                        marker_id,
                        target_rect.center().y,
                        motion::NAV_INDICATOR,
                        self.preferences.reduce_motion,
                    );
                    let marker_rect = egui::Rect::from_center_size(
                        egui::pos2(target_rect.left() + 2.0, marker_y),
                        Vec2::new(2.5, 20.0),
                    );
                    ui.painter()
                        .rect_filled(marker_rect, egui::CornerRadius::same(2), p.accent);
                }

                // Continue Reading card.
                if let Some(key) = last_key.as_ref() {
                    if let Some(entry) = self.progress.entries.get(key).cloned() {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new(self.t("ПРОДОЛЖИТЬ", "CONTINUE"))
                                .size(10.0)
                                .strong()
                                .color(p.dim)
                                .extra_letter_spacing(1.4),
                        );
                        ui.add_space(9.0);

                        let (recent_rect, recent_response) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 82.0),
                            egui::Sense::click(),
                        );
                        let recent_hover = motion::boolean(
                            ui.ctx(),
                            recent_response.id.with("hover"),
                            recent_response.hovered(),
                            motion::HOVER,
                            self.preferences.reduce_motion,
                        );
                        let recent_fill = motion::lerp_color(p.card, p.card_hover, recent_hover);
                        let recent_stroke = motion::lerp_color(
                            p.outline,
                            p.accent.gamma_multiply(0.65),
                            recent_hover,
                        );
                        ui.painter().rect_filled(
                            recent_rect,
                            egui::CornerRadius::same(11),
                            recent_fill,
                        );
                        ui.painter().rect_stroke(
                            recent_rect,
                            egui::CornerRadius::same(11),
                            egui::Stroke::new(1.0, recent_stroke),
                            egui::StrokeKind::Inside,
                        );

                        let cover_rect = egui::Rect::from_min_size(
                            recent_rect.min + Vec2::splat(9.0),
                            Vec2::new(42.0, 64.0),
                        );
                        if let Some(texture) = self.cover_textures.get(key) {
                            let uv = cover_crop_uv(texture.size_vec2(), cover_rect.size());
                            paint_rounded_image(ui, texture, cover_rect, uv, 6, Color32::WHITE);
                        } else {
                            ui.painter().rect_filled(
                                cover_rect,
                                egui::CornerRadius::same(6),
                                p.card_soft,
                            );
                            ui.painter().text(
                                cover_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "言",
                                FontId::proportional(16.0),
                                p.accent,
                            );
                        }

                        let path = PathBuf::from(key);
                        let title = clean_book_title(&path);
                        let text_left = cover_rect.right() + 10.0;
                        let text_right = recent_rect.right() - 10.0;
                        let title_display = truncate_chars(&title, 15);
                        ui.painter().text(
                            egui::pos2(text_left, recent_rect.top() + 14.0),
                            egui::Align2::LEFT_TOP,
                            title_display,
                            FontId::proportional(12.5),
                            p.text,
                        );

                        let page_text = if entry.total_pages > 0 {
                            format!(
                                "{} {} / {}",
                                self.t("Стр.", "Page"),
                                entry.page_index + 1,
                                entry.total_pages
                            )
                        } else {
                            format!("{} {}", self.t("Страница", "Page"), entry.page_index + 1)
                        };
                        ui.painter().text(
                            egui::pos2(text_left, recent_rect.top() + 35.0),
                            egui::Align2::LEFT_TOP,
                            page_text,
                            FontId::monospace(10.0),
                            p.muted,
                        );

                        // Mini red-thread progress bar inside the Continue card.
                        if entry.total_pages > 0 {
                            let ratio = ((entry.page_index + 1) as f32 / entry.total_pages as f32)
                                .clamp(0.0, 1.0);
                            let bar = egui::Rect::from_min_max(
                                egui::pos2(text_left, recent_rect.bottom() - 14.0),
                                egui::pos2(text_right, recent_rect.bottom() - 11.5),
                            );
                            ui.painter()
                                .rect_filled(bar, egui::CornerRadius::same(2), p.outline);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    bar.min,
                                    Vec2::new((bar.width() * ratio).max(4.0), bar.height()),
                                ),
                                egui::CornerRadius::same(2),
                                p.accent,
                            );
                        }

                        if recent_response.clicked() && path.exists() {
                            open_recent = Some(path);
                        }
                        recent_response
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(format!(
                                "{} — {}",
                                title,
                                self.t(
                                    "вернуться к последней позиции",
                                    "return to your last position"
                                )
                            ));
                    }
                }

                // Bottom area: Settings + minimal hanko stamp & version.
                let mut settings_nav_rect: Option<egui::Rect> = None;
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.horizontal(|ui| {
                        let (stamp_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                        paint_hanko_seal(
                            ui.painter(),
                            stamp_rect,
                            p.accent,
                            Color32::from_rgb(250, 245, 238),
                            "言",
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("v0.3.6  ·  RUST CORE")
                                .size(9.5)
                                .color(p.dim)
                                .monospace(),
                        );
                    });

                    ui.add_space(10.0);
                    paint_shinto_divider(ui, p);
                    ui.add_space(8.0);

                    let selected = self.active_section == HomeSection::Settings;
                    let settings_id = ui.make_persistent_id("sidebar-settings");
                    let settings_width = ui.available_width();
                    let response = sidebar_nav_button(
                        ui,
                        settings_id,
                        HomeSection::Settings,
                        self.t("Настройки", "Settings"),
                        Vec2::new(settings_width, 38.0),
                        p,
                        self.preferences.reduce_motion,
                        selected,
                    );
                    settings_nav_rect = Some(response.rect);
                    if response.clicked() && self.active_section != HomeSection::Settings {
                        self.active_section = HomeSection::Settings;
                        self.section_changed_at = Instant::now();
                    }
                });

                if self.active_section == HomeSection::Settings {
                    if let Some(target_rect) = settings_nav_rect {
                        let marker_id = ui.make_persistent_id("sidebar-active-marker");
                        let marker_y = motion::value(
                            ui.ctx(),
                            marker_id,
                            target_rect.center().y,
                            motion::NAV_INDICATOR,
                            self.preferences.reduce_motion,
                        );
                        let marker_rect = egui::Rect::from_center_size(
                            egui::pos2(target_rect.left() + 2.0, marker_y),
                            Vec2::new(2.5, 20.0),
                        );
                        ui.painter().rect_filled(
                            marker_rect,
                            egui::CornerRadius::same(2),
                            p.accent,
                        );
                    }
                }
            });

        // Main content canvas: pure Sumi / Washi surface without floating blob artifacts.
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin {
                left: CONTENT_GUTTER_X as i8,
                right: CONTENT_GUTTER_X as i8,
                top: CONTENT_GUTTER_Y as i8,
                bottom: CONTENT_GUTTER_Y as i8,
            }))
            .show(root_ui, |ui| {
                let section_progress = if self.preferences.reduce_motion {
                    1.0
                } else {
                    let elapsed = self.section_changed_at.elapsed().as_secs_f32();
                    if elapsed < motion::PAGE_TRANSITION {
                        ui.ctx().request_repaint_after(motion::FRAME_INTERVAL);
                    }
                    motion::ease_out_cubic((elapsed / motion::PAGE_TRANSITION).clamp(0.0, 1.0))
                };
                ui.multiply_opacity(section_progress);
                ui.add_space((1.0 - section_progress) * 5.0);

                match self.active_section {
                    HomeSection::Library => self.show_library_content(ui),
                    HomeSection::Browse => self.show_browse_content(ui),
                    HomeSection::Activity => self.show_activity_content(ui),
                    HomeSection::Settings => self.show_settings_content(ui),
                }
            });

        if let Some(path) = open_recent {
            self.open_path(path);
        }
    }

    fn show_browse_content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let reduce_motion = self.preferences.reduce_motion;

        section_header(
            ui,
            self.t("Импорт", "Import"),
            self.t(
                "Добавь мангу с устройства — все файлы остаются локально",
                "Bring manga from your device — everything stays local",
            ),
            self.t("ЛОКАЛЬНОЕ ХРАНИЛИЩЕ", "LOCAL ARCHIVE"),
            p,
        );
        ui.add_space(24.0);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(18.0, 18.0);

            let archive_clicked = import_action_card(
                ui,
                ui.make_persistent_id("import-card-archive"),
                ImportCardKind::Archive,
                self.t("АРХИВ МАНГИ", "MANGA ARCHIVE"),
                "CBZ / ZIP",
                self.t(
                    "Один том или глава в сжатом архиве",
                    "A single volume or chapter archive",
                ),
                self.t("Выбрать файл", "Choose file"),
                p,
                reduce_motion,
            );
            if archive_clicked {
                self.open_file_dialog();
            }

            let folder_clicked = import_action_card(
                ui,
                ui.make_persistent_id("import-card-folder"),
                ImportCardKind::Folder,
                self.t("ПАПКА СО СКАНАМИ", "SCAN FOLDER"),
                "PNG / JPG / WEBP",
                self.t(
                    "Папка с пронумерованными страницами",
                    "A directory with numbered page images",
                ),
                self.t("Выбрать папку", "Choose folder"),
                p,
                reduce_motion,
            );
            if folder_clicked {
                self.open_folder_dialog();
            }
        });

        ui.add_space(22.0);
        surface_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                paint_torii_icon(ui.painter(), dot_rect, p.accent, 1.7);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(self.t("Быстрый импорт перетаскиванием", "Instant drag & drop"))
                            .size(14.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.label(
                        RichText::new(self.t(
                            "Просто перетащи любой .cbz, .zip или папку со сканами в окно KOTODAMA — том откроется сразу и сохранится в библиотеке.",
                            "Drag any .cbz, .zip or image folder straight into KOTODAMA to open it immediately and keep it in your library.",
                        ))
                        .size(12.5)
                        .color(p.muted),
                    );
                });
            });
        });
    }

    fn show_activity_content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let ctx = ui.ctx().clone();
        let reduce_motion = self.preferences.reduce_motion;

        section_header(
            ui,
            self.t("История", "History"),
            self.t(
                "Хронология открытых томов и последняя позиция чтения",
                "Recently opened volumes and your latest reading position",
            ),
            self.t("ЖУРНАЛ ЧТЕНИЯ", "READING LOG"),
            p,
        );
        ui.add_space(20.0);

        let mut entries: Vec<_> = self
            .progress
            .entries
            .iter()
            .map(|(key, entry)| (key.clone(), entry.clone()))
            .collect();
        entries.sort_by(|a, b| b.1.updated_at.cmp(&a.1.updated_at));

        if entries.is_empty() {
            surface_card(ui, p, |ui| {
                ui.set_min_height(140.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    ui.label(
                        RichText::new(self.t("История пока пуста", "Your reading log is empty"))
                            .size(17.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(self.t(
                            "Открытые тома появятся здесь автоматически.",
                            "Opened titles will appear here automatically.",
                        ))
                        .size(12.5)
                        .color(p.muted),
                    );
                });
            });
            return;
        }

        let mut open_path: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("kotodama-history-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut current_group = String::new();
                for (key, entry) in &entries {
                    self.ensure_library_cover(&ctx, key);
                    let age = now_unix().saturating_sub(entry.updated_at);
                    let group = if age < 86_400 {
                        self.t("СЕГОДНЯ", "TODAY")
                    } else if age < 172_800 {
                        self.t("ВЧЕРА", "YESTERDAY")
                    } else {
                        self.t("РАНЕЕ", "EARLIER")
                    };

                    if current_group.as_str() != group {
                        current_group = group.to_owned();
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(group)
                                .size(10.0)
                                .strong()
                                .color(p.dim)
                                .extra_letter_spacing(1.4),
                        );
                        ui.add_space(8.0);
                    }

                    let path = PathBuf::from(key);
                    let title = clean_book_title(&path);
                    let cover = self.cover_textures.get(key).cloned();
                    let st_color = status_color(entry.status, self.preferences.theme);

                    egui::Frame::new()
                        .fill(p.card)
                        .stroke(egui::Stroke::new(1.0, p.outline))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (thumb_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(36.0, 52.0),
                                    egui::Sense::hover(),
                                );
                                if let Some(texture) = cover.as_ref() {
                                    let uv = cover_crop_uv(texture.size_vec2(), thumb_rect.size());
                                    paint_rounded_image(
                                        ui,
                                        texture,
                                        thumb_rect,
                                        uv,
                                        5,
                                        Color32::WHITE,
                                    );
                                } else {
                                    ui.painter().rect_filled(
                                        thumb_rect,
                                        egui::CornerRadius::same(5),
                                        p.card_soft,
                                    );
                                    ui.painter().text(
                                        thumb_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "言",
                                        FontId::proportional(14.0),
                                        p.accent,
                                    );
                                }

                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(title).size(14.5).strong().color(p.text),
                                    );
                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        let page = if entry.total_pages > 0 {
                                            format!(
                                                "{} {} / {}",
                                                self.t("Стр.", "Page"),
                                                entry.page_index + 1,
                                                entry.total_pages
                                            )
                                        } else {
                                            format!(
                                                "{} {}",
                                                self.t("Страница", "Page"),
                                                entry.page_index + 1
                                            )
                                        };
                                        ui.label(
                                            RichText::new(page)
                                                .size(11.5)
                                                .color(p.muted)
                                                .monospace(),
                                        );
                                        ui.label(RichText::new("·").size(11.5).color(p.dim));
                                        ui.label(
                                            RichText::new(format!(
                                                "● {}",
                                                entry.status.label(self.preferences.language)
                                            ))
                                            .size(11.0)
                                            .color(st_color),
                                        );
                                    });
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let btn_id = ui.make_persistent_id(("history-open", key));
                                        if secondary_button(
                                            ui,
                                            btn_id,
                                            self.t("Продолжить", "Continue"),
                                            Vec2::new(108.0, 32.0),
                                            p,
                                            reduce_motion,
                                        )
                                        .clicked()
                                        {
                                            open_path = Some(path.clone());
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }
            });

        if let Some(path) = open_path {
            self.open_path(path);
        }
    }

    fn show_settings_content(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let reduce_motion = self.preferences.reduce_motion;

        section_header(
            ui,
            self.t("Настройки", "Settings"),
            self.t(
                "Язык, оформление и поведение интерфейса KOTODAMA",
                "Language, appearance and motion preferences",
            ),
            self.t("КОНФИГУРАЦИЯ", "PREFERENCES"),
            p,
        );
        ui.add_space(22.0);

        ui.columns(2, |columns| {
            surface_card(&mut columns[0], p, |ui| {
                ui.set_min_height(138.0);
                ui.label(
                    RichText::new(self.t("ЯЗЫК ИНТЕРФЕЙСА", "INTERFACE LANGUAGE"))
                        .size(10.0)
                        .strong()
                        .color(p.dim)
                        .extra_letter_spacing(1.4),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if segment_choice_button(
                        ui,
                        ui.make_persistent_id("pref-lang-ru"),
                        "Русский",
                        Vec2::new(112.0, 36.0),
                        p,
                        reduce_motion,
                        self.preferences.language == UiLanguage::Russian,
                    )
                    .clicked()
                    {
                        self.set_language(UiLanguage::Russian);
                    }
                    if segment_choice_button(
                        ui,
                        ui.make_persistent_id("pref-lang-en"),
                        "English",
                        Vec2::new(112.0, 36.0),
                        p,
                        reduce_motion,
                        self.preferences.language == UiLanguage::English,
                    )
                    .clicked()
                    {
                        self.set_language(UiLanguage::English);
                    }
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new(self.t(
                        "Все подписи обновляются мгновенно.",
                        "All interface labels update immediately.",
                    ))
                    .size(12.0)
                    .color(p.muted),
                );
            });

            surface_card(&mut columns[1], p, |ui| {
                ui.set_min_height(138.0);
                ui.label(
                    RichText::new(self.t("ОФОРМЛЕНИЕ", "APPEARANCE"))
                        .size(10.0)
                        .strong()
                        .color(p.dim)
                        .extra_letter_spacing(1.4),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if segment_choice_button(
                        ui,
                        ui.make_persistent_id("pref-theme-dark"),
                        self.t("Sumi · Тёмная", "Sumi · Dark"),
                        Vec2::new(128.0, 36.0),
                        p,
                        reduce_motion,
                        self.preferences.theme == UiTheme::Dark,
                    )
                    .clicked()
                    {
                        self.set_theme(UiTheme::Dark, ui.ctx());
                    }
                    if segment_choice_button(
                        ui,
                        ui.make_persistent_id("pref-theme-light"),
                        self.t("Washi · Светлая", "Washi · Light"),
                        Vec2::new(134.0, 36.0),
                        p,
                        reduce_motion,
                        self.preferences.theme == UiTheme::Light,
                    )
                    .clicked()
                    {
                        self.set_theme(UiTheme::Light, ui.ctx());
                    }
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new(self.t(
                        "Тушь Sumi-iro для ночи · Бумага Washi для дня.",
                        "Sumi-iro ink for night · Washi paper for day.",
                    ))
                    .size(12.0)
                    .color(p.muted),
                );
            });
        });

        ui.add_space(16.0);
        surface_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(self.t("ДВИЖЕНИЕ И ДОСТУПНОСТЬ", "MOTION & ACCESSIBILITY"))
                            .size(10.0)
                            .strong()
                            .color(p.dim)
                            .extra_letter_spacing(1.4),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(self.t("Уменьшить анимации", "Reduce motion"))
                            .size(14.5)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(self.t(
                            "Отключает плавные переходы и ховер-сдвиги. Настройки хранятся локально на этом устройстве.",
                            "Disables smooth transitions and hover shifts. Preferences stay local on this device.",
                        ))
                        .size(12.0)
                        .color(p.muted),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut next = self.preferences.reduce_motion;
                    if paint_toggle_switch(ui, ui.make_persistent_id("pref-reduce-motion"), &mut next, p, self.preferences.reduce_motion) {
                        self.preferences.reduce_motion = next;
                        if next {
                            ui.ctx().clear_animations();
                            self.page_turn = None;
                            self.motion.theme_from = None;
                            self.motion.theme_started_at = None;
                        }
                        apply_theme(ui.ctx(), self.preferences.theme, next);
                        let _ = save_preferences(&self.preferences);
                    }
                });
            });
        });

        ui.add_space(12.0);
        surface_card(ui, p, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(self.t("ЗВУК ПЕРЕЛИСТЫВАНИЯ", "PAGE TURN SOUND"))
                            .size(10.0)
                            .strong()
                            .color(p.dim)
                            .extra_letter_spacing(1.4),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(self.t("Звук бумажной страницы", "Paper page-turn sound"))
                            .size(14.5)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(self.t(
                            "Звук автоматически отключается вместе с Reduce Motion.",
                            "Sound is automatically muted when Reduce Motion is enabled.",
                        ))
                        .size(12.0)
                        .color(p.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut enabled = self.preferences.page_turn_sound;
                    if paint_toggle_switch(
                        ui,
                        ui.make_persistent_id("pref-page-turn-sound"),
                        &mut enabled,
                        p,
                        reduce_motion,
                    ) {
                        self.preferences.page_turn_sound = enabled;
                        let _ = save_preferences(&self.preferences);
                    }
                });
            });
        });
    }

    fn show_reader(&mut self, root_ui: &mut egui::Ui) {
        let p = self.palette();
        let ctx = root_ui.ctx().clone();
        let visible = self
            .spreads
            .get(self.spread_index)
            .cloned()
            .unwrap_or_default();

        // Priority order: current spread, next two spreads, then one spread behind.
        for index in &visible {
            self.ensure_texture(*index, &ctx);
        }
        let (_, forward_end) = page_cache_spread_bounds(self.spread_index, self.spreads.len());
        for spread_index in (self.spread_index + 1)..forward_end {
            // Clone the small list of page indices before mutably borrowing `self`
            // in `ensure_texture`. This avoids holding an immutable borrow of
            // `self.spreads` across the mutable method call.
            let spread_pages = self.spreads.get(spread_index).cloned().unwrap_or_default();
            for index in spread_pages {
                self.ensure_texture(index, &ctx);
            }
        }
        if self.spread_index > 0 {
            let previous_pages = self
                .spreads
                .get(self.spread_index - 1)
                .cloned()
                .unwrap_or_default();
            for index in previous_pages {
                self.ensure_texture(index, &ctx);
            }
        }

        let current_ready = !visible.is_empty()
            && visible
                .iter()
                .all(|index| self.page_textures.contains_key(index));
        let current_failed = visible
            .iter()
            .any(|index| self.page_errors.contains_key(index));
        if current_failed {
            self.page_turn = None;
        }
        let mut finish_static_transition = false;
        if let Some(transition) = self.page_turn.as_mut() {
            if current_ready && transition.started_at.is_none() {
                if transition.animate {
                    transition.started_at = Some(Instant::now());
                    if transition.play_sound
                        && self.preferences.page_turn_sound
                        && !self.preferences.reduce_motion
                    {
                        self.page_audio.play();
                    }
                } else {
                    finish_static_transition = true;
                }
            }
        }
        if finish_static_transition {
            // Reduced Motion keeps the old page only as a loading fallback, then swaps instantly.
            self.page_turn = None;
        }
        let transition = self.page_turn.clone();
        if let Some(turn) = transition.as_ref() {
            if let Some(started) = turn.started_at {
                if started.elapsed().as_secs_f32() < motion::PAGE_FLIP {
                    ctx.request_repaint_after(motion::FRAME_INTERVAL);
                } else {
                    self.page_turn = None;
                }
            } else {
                // Keep the previous paper visible until the requested spread is ready.
                ctx.request_repaint_after(Duration::from_millis(24));
            }
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.reader_bg)
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(root_ui, |ui| {
                let available = ui.available_size();
                let (canvas_rect, response) =
                    ui.allocate_exact_size(available, egui::Sense::click_and_drag());
                let painter = ui.painter_at(canvas_rect);
                painter.rect_filled(canvas_rect, egui::CornerRadius::ZERO, p.reader_bg);

                if response.dragged() && self.zoom > 1.02 {
                    self.pan += ctx.input(|input| input.pointer.delta());
                } else if response.clicked() && self.zoom <= 1.02 {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let rel_x = (pos.x - canvas_rect.left()) / canvas_rect.width().max(1.0);
                        if rel_x < 0.30 {
                            if self.rtl {
                                self.next_spread();
                            } else {
                                self.previous_spread();
                            }
                        } else if rel_x > 0.70 {
                            if self.rtl {
                                self.previous_spread();
                            } else {
                                self.next_spread();
                            }
                        } else {
                            self.immersive = !self.immersive;
                            self.last_interaction = Instant::now();
                        }
                    }
                }

                if response.hovered() {
                    let (wheel_y, ctrl) =
                        ctx.input(|input| (input.smooth_scroll_delta.y, input.modifiers.ctrl));
                    if ctrl && wheel_y.abs() > 0.1 {
                        self.zoom = (self.zoom * (wheel_y * 0.0015).exp()).clamp(0.35, 4.0);
                    } else if wheel_y < -18.0 {
                        self.next_spread();
                    } else if wheel_y > 18.0 {
                        self.previous_spread();
                    }
                }

                if visible.is_empty() {
                    painter.text(
                        canvas_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        self.t("Нет страниц для отображения", "No pages to display"),
                        FontId::proportional(16.0),
                        p.muted,
                    );
                    return;
                }

                // Draw the new spread underneath the previous spread. The previous paper
                // is progressively clipped away at the moving fold edge, creating a subtle
                // book-like wipe without delaying keyboard navigation.
                let current_pages: Vec<(usize, TextureHandle)> = visible
                    .iter()
                    .filter_map(|index| {
                        self.page_textures
                            .get(index)
                            .cloned()
                            .map(|texture| (*index, texture))
                    })
                    .collect();
                if current_ready {
                    let layout = layout_spread_pages(
                        &current_pages,
                        canvas_rect,
                        self.rtl,
                        self.fit_mode,
                        self.zoom,
                        self.pan,
                    );
                    for (texture, rect) in layout {
                        paint_page(&painter, &texture, rect, p);
                    }
                } else {
                    // Never show a black/error flash during ordinary page navigation.
                    let pulse = if self.preferences.reduce_motion {
                        0.0
                    } else {
                        (ctx.input(|i| i.time) as f32 * 2.2).sin().abs()
                    };
                    let center = canvas_rect.center();
                    let spinner_center = center - Vec2::new(0.0, 14.0);
                    painter.circle_stroke(
                        spinner_center,
                        13.0,
                        egui::Stroke::new(2.0, p.outline_strong),
                    );
                    let angle = ctx.input(|i| i.time as f32) * 4.2;
                    let direction = Vec2::new(angle.cos(), angle.sin());
                    painter.line_segment(
                        [
                            spinner_center + direction * 5.0,
                            spinner_center + direction * 12.0,
                        ],
                        egui::Stroke::new(2.4, p.accent.gamma_multiply(0.55 + pulse * 0.45)),
                    );
                    if current_failed {
                        let error = visible
                            .iter()
                            .find_map(|index| self.page_errors.get(index))
                            .map(String::as_str)
                            .unwrap_or("Unknown page error");
                        painter.text(
                            center + Vec2::new(0.0, 14.0),
                            egui::Align2::CENTER_TOP,
                            format!(
                                "{}: {error}",
                                self.t("Не удалось открыть страницу", "Could not open page")
                            ),
                            FontId::proportional(12.0),
                            p.accent_bright,
                        );
                    } else {
                        painter.text(
                            center + Vec2::new(0.0, 14.0),
                            egui::Align2::CENTER_TOP,
                            self.t("Подготавливаем страницу…", "Preparing page…"),
                            FontId::proportional(13.0),
                            p.muted,
                        );
                        if !self.preferences.reduce_motion {
                            ctx.request_repaint_after(Duration::from_millis(50));
                        }
                    }
                }

                if let Some(turn) = transition.as_ref() {
                    let old_layout = layout_spread_pages(
                        &turn.from_pages,
                        canvas_rect,
                        self.rtl,
                        self.fit_mode,
                        self.zoom,
                        self.pan,
                    );
                    if !old_layout.is_empty() {
                        let mut bounds = old_layout[0].1;
                        for (_, rect) in old_layout.iter().skip(1) {
                            bounds = bounds.union(*rect);
                        }

                        let progress = turn
                            .started_at
                            .map(|started| {
                                (started.elapsed().as_secs_f32() / motion::PAGE_FLIP)
                                    .clamp(0.0, 1.0)
                            })
                            .unwrap_or(0.0);
                        let eased = motion::ease_in_out_cubic(progress);
                        let edge_x = if turn.sweep_from_right {
                            bounds.right() - bounds.width() * eased
                        } else {
                            bounds.left() + bounds.width() * eased
                        };
                        let clip = if turn.sweep_from_right {
                            egui::Rect::from_min_max(
                                bounds.min,
                                egui::pos2(edge_x.max(bounds.left()), bounds.bottom()),
                            )
                        } else {
                            egui::Rect::from_min_max(
                                egui::pos2(edge_x.min(bounds.right()), bounds.top()),
                                bounds.max,
                            )
                        };
                        let old_painter = painter.with_clip_rect(clip);
                        for (texture, rect) in old_layout {
                            paint_page(&old_painter, &texture, rect, p);
                        }

                        if turn.started_at.is_some() && progress < 1.0 {
                            let shadow_alpha = ((1.0 - progress) * 78.0).round() as u8;
                            let fold_shadow = egui::Rect::from_min_max(
                                egui::pos2(edge_x - 9.0, bounds.top()),
                                egui::pos2(edge_x + 9.0, bounds.bottom()),
                            );
                            painter.rect_filled(
                                fold_shadow,
                                egui::CornerRadius::ZERO,
                                Color32::from_black_alpha(shadow_alpha),
                            );
                            painter.line_segment(
                                [
                                    egui::pos2(edge_x, bounds.top()),
                                    egui::pos2(edge_x, bounds.bottom()),
                                ],
                                egui::Stroke::new(
                                    1.0,
                                    p.outline_strong.gamma_multiply(1.0 - progress),
                                ),
                            );
                        } else if turn.started_at.is_none() {
                            let loading = egui::Rect::from_center_size(
                                egui::pos2(canvas_rect.center().x, canvas_rect.bottom() - 28.0),
                                Vec2::new(176.0, 26.0),
                            );
                            painter.rect_filled(
                                loading,
                                egui::CornerRadius::same(13),
                                p.card.gamma_multiply(0.92),
                            );
                            painter.text(
                                loading.center(),
                                egui::Align2::CENTER_CENTER,
                                self.t("Загружаем следующий разворот", "Loading next spread"),
                                FontId::proportional(10.5),
                                p.muted,
                            );
                        }
                    }
                }
            });
    }

    fn top_bar(&mut self, root_ui: &mut egui::Ui, hud_opacity: f32) {
        let p = self.palette();
        let reduce_motion = self.preferences.reduce_motion;

        egui::Panel::top("kotodama-reader-toolbar")
            .exact_size(52.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.titlebar)
                    .inner_margin(egui::Margin::symmetric(16, 8))
                    .multiply_with_opacity(hud_opacity),
            )
            .show(root_ui, |ui| {
                ui.multiply_opacity(hud_opacity);
                let rect = ui.max_rect().expand2(Vec2::new(16.0, 8.0));
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left(), rect.bottom() - 0.5),
                        egui::pos2(rect.right(), rect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(1.0, p.outline.gamma_multiply(hud_opacity)),
                );

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if secondary_button(
                        ui,
                        ui.make_persistent_id("reader-back-home"),
                        self.t("←  Библиотека", "←  Library"),
                        Vec2::new(114.0, 32.0),
                        p,
                        reduce_motion,
                    )
                    .clicked()
                    {
                        self.page_generation = self.page_generation.wrapping_add(1);
                        self.cancel_pending_page_jobs();
                        self.page_turn = None;
                        self.pages.clear();
                        self.spreads.clear();
                        self.page_textures.clear();
                        self.page_errors.clear();
                        self.book_path = None;
                        self.immersive = false;
                        mimalloc_collect();
                    }

                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new(truncate_chars(&self.book_title, 36))
                                .size(13.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new(self.current_page_label())
                                .size(10.0)
                                .color(p.muted)
                                .monospace(),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-fullscreen"),
                            if self.fullscreen {
                                self.t("Окно", "Window")
                            } else {
                                "F11"
                            },
                            self.fullscreen,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.toggle_fullscreen(ui.ctx());
                        }

                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-immersive"),
                            if self.immersive {
                                self.t("Показать HUD", "Show HUD")
                            } else {
                                self.t("Погружение", "Focus")
                            },
                            self.immersive,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.immersive = !self.immersive;
                            self.last_interaction = Instant::now();
                        }

                        ui.add_space(4.0);
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-zoom-out"),
                            "−",
                            false,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.zoom = (self.zoom - 0.1).clamp(0.35, 4.0);
                        }
                        let zoom_reset = reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-zoom-reset"),
                            &format!("{}%", (self.zoom * 100.0).round() as u32),
                            false,
                            p,
                            reduce_motion,
                        );
                        if zoom_reset.clicked() {
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                            self.fit_mode = FitMode::Page;
                        }
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-zoom-in"),
                            "+",
                            false,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.zoom = (self.zoom + 0.1).clamp(0.35, 4.0);
                        }

                        ui.add_space(4.0);
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-fit-width"),
                            self.t("Ширина", "Width"),
                            self.fit_mode == FitMode::Width,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.fit_mode = FitMode::Width;
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-fit-height"),
                            self.t("Высота", "Height"),
                            self.fit_mode == FitMode::Height,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.fit_mode = FitMode::Height;
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-fit-page"),
                            self.t("Страница", "Fit"),
                            self.fit_mode == FitMode::Page,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.fit_mode = FitMode::Page;
                            self.zoom = 1.0;
                            self.pan = Vec2::ZERO;
                        }

                        ui.add_space(4.0);
                        if reader_pill_button(
                            ui,
                            ui.make_persistent_id("reader-rtl"),
                            if self.rtl { "RTL ←" } else { "LTR →" },
                            self.rtl,
                            p,
                            reduce_motion,
                        )
                        .clicked()
                        {
                            self.rtl = !self.rtl;
                        }
                    });
                });
            });
    }

    fn bottom_bar(&mut self, root_ui: &mut egui::Ui, hud_opacity: f32) {
        let ctx = root_ui.ctx().clone();
        let p = self.palette();
        let reduce_motion = self.preferences.reduce_motion;

        egui::Panel::bottom("kotodama-bottombar")
            .exact_size(if self.show_thumbnails { 126.0 } else { 56.0 })
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.titlebar)
                    .inner_margin(egui::Margin::symmetric(18, 8))
                    .multiply_with_opacity(hud_opacity),
            )
            .show(root_ui, |ui| {
                ui.multiply_opacity(hud_opacity);
                let rect = ui.max_rect().expand2(Vec2::new(18.0, 8.0));
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left(), rect.top() + 0.5),
                        egui::pos2(rect.right(), rect.top() + 0.5),
                    ],
                    egui::Stroke::new(1.0, p.outline.gamma_multiply(hud_opacity)),
                );

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let prev = ui.add_enabled(
                            self.spread_index > 0,
                            egui::Button::new(
                                RichText::new(self.t("←  Назад", "←  Prev"))
                                    .size(12.0)
                                    .color(p.text),
                            )
                            .fill(p.card_soft)
                            .stroke(egui::Stroke::new(1.0, p.outline))
                            .corner_radius(egui::CornerRadius::same(8)),
                        );
                        if prev.clicked() {
                            self.previous_spread();
                        }

                        let max_spread = self.spreads.len().saturating_sub(1);
                        let slider_width = (ui.available_width() - 360.0).clamp(160.0, 420.0);
                        let slider = ui.add_sized(
                            [slider_width, 20.0],
                            egui::Slider::new(&mut self.spread_index, 0..=max_spread)
                                .show_value(false),
                        );
                        if slider.changed() {
                            self.pan = Vec2::ZERO;
                            self.persist_progress();
                        }

                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {} / {}",
                                self.current_page_label(),
                                self.spread_index + 1,
                                self.spreads.len().max(1)
                            ))
                            .size(11.0)
                            .color(p.muted)
                            .monospace(),
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let next = ui.add_enabled(
                                self.spread_index + 1 < self.spreads.len(),
                                egui::Button::new(
                                    RichText::new(self.t("Далее  →", "Next  →"))
                                        .size(12.0)
                                        .color(p.text),
                                )
                                .fill(p.card_soft)
                                .stroke(egui::Stroke::new(1.0, p.outline))
                                .corner_radius(egui::CornerRadius::same(8)),
                            );
                            if next.clicked() {
                                self.next_spread();
                            }

                            if reader_pill_button(
                                ui,
                                ui.make_persistent_id("reader-thumbs"),
                                if self.show_thumbnails {
                                    self.t("Скрыть ленту", "Hide strip")
                                } else {
                                    self.t("Миниатюры", "Thumbnails")
                                },
                                self.show_thumbnails,
                                p,
                                reduce_motion,
                            )
                            .clicked()
                            {
                                self.show_thumbnails = !self.show_thumbnails;
                                self.last_interaction = Instant::now();
                            }
                        });
                    });

                    if self.show_thumbnails {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (start, end) =
                                page_cache_spread_bounds(self.spread_index, self.spreads.len());
                            for spread_id in start..end {
                                let Some(page_index) = self
                                    .spreads
                                    .get(spread_id)
                                    .and_then(|spread| spread.first())
                                    .copied()
                                else {
                                    continue;
                                };
                                self.ensure_texture(page_index, &ctx);
                                let texture = self.page_textures.get(&page_index).cloned();
                                let (thumb_rect, response) = ui.allocate_exact_size(
                                    Vec2::new(42.0, 58.0),
                                    egui::Sense::click(),
                                );
                                let active = spread_id == self.spread_index;
                                ui.painter().rect_filled(
                                    thumb_rect,
                                    egui::CornerRadius::same(5),
                                    p.card,
                                );
                                if let Some(tex) = texture.as_ref() {
                                    let uv = cover_crop_uv(
                                        tex.size_vec2(),
                                        thumb_rect.shrink(2.0).size(),
                                    );
                                    paint_rounded_image(
                                        ui,
                                        tex,
                                        thumb_rect.shrink(2.0),
                                        uv,
                                        4,
                                        Color32::WHITE,
                                    );
                                } else {
                                    ui.painter().text(
                                        thumb_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "…",
                                        FontId::proportional(11.0),
                                        p.muted,
                                    );
                                }
                                let border = if active {
                                    p.accent
                                } else if response.hovered() {
                                    p.outline_strong
                                } else {
                                    p.outline
                                };
                                ui.painter().rect_stroke(
                                    thumb_rect,
                                    egui::CornerRadius::same(5),
                                    egui::Stroke::new(if active { 1.6 } else { 1.0 }, border),
                                    egui::StrokeKind::Inside,
                                );
                                if response.clicked() {
                                    self.jump_to_spread(spread_id);
                                }
                                response.on_hover_cursor(CursorIcon::PointingHand);
                            }
                        });
                    }
                });
            });
    }

    fn resize_handles(&self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let edge = 5.0;
        let corner = 12.0;
        let handles = [
            (
                "left",
                egui::Rect::from_min_max(
                    egui::pos2(rect.left(), rect.top() + corner),
                    egui::pos2(rect.left() + edge, rect.bottom() - corner),
                ),
                egui::ResizeDirection::West,
            ),
            (
                "right",
                egui::Rect::from_min_max(
                    egui::pos2(rect.right() - edge, rect.top() + corner),
                    egui::pos2(rect.right(), rect.bottom() - corner),
                ),
                egui::ResizeDirection::East,
            ),
            (
                "bottom",
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + corner, rect.bottom() - edge),
                    egui::pos2(rect.right() - corner, rect.bottom()),
                ),
                egui::ResizeDirection::South,
            ),
            (
                "top-left",
                egui::Rect::from_min_size(rect.left_top(), Vec2::splat(corner)),
                egui::ResizeDirection::NorthWest,
            ),
            (
                "top-right",
                egui::Rect::from_min_size(
                    egui::pos2(rect.right() - corner, rect.top()),
                    Vec2::splat(corner),
                ),
                egui::ResizeDirection::NorthEast,
            ),
            (
                "bottom-left",
                egui::Rect::from_min_size(
                    egui::pos2(rect.left(), rect.bottom() - corner),
                    Vec2::splat(corner),
                ),
                egui::ResizeDirection::SouthWest,
            ),
            (
                "bottom-right",
                egui::Rect::from_min_size(
                    rect.right_bottom() - Vec2::splat(corner),
                    Vec2::splat(corner),
                ),
                egui::ResizeDirection::SouthEast,
            ),
        ];
        for (name, area, direction) in handles {
            let response = ui.interact(
                area,
                ui.scope_id().with(("window-resize", name)),
                egui::Sense::drag(),
            );
            if response.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn window_titlebar(&mut self, root_ui: &mut egui::Ui) {
        let p = self.palette();
        let reduce_motion = self.preferences.reduce_motion;

        egui::Panel::top("kotodama-custom-titlebar")
            .exact_size(TITLEBAR_HEIGHT)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.titlebar)
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(root_ui, |ui| {
                let full_rect = ui.max_rect();
                // Single crisp bottom hairline (no boxed 4-side frame).
                ui.painter().line_segment(
                    [
                        egui::pos2(full_rect.left(), full_rect.bottom() - 0.5),
                        egui::pos2(full_rect.right(), full_rect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(1.0, p.outline),
                );

                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.horizontal(|ui| {
                    // Brand zone aligned cleanly with the sidebar width.
                    let (brand_rect, _) = ui.allocate_exact_size(
                        Vec2::new(SIDEBAR_WIDTH, TITLEBAR_HEIGHT),
                        egui::Sense::hover(),
                    );
                    let painter = ui.painter_at(brand_rect);
                    let cy = brand_rect.center().y;

                    // Vector Torii gate mark in vermilion.
                    let torii_rect = egui::Rect::from_center_size(
                        egui::pos2(brand_rect.left() + 26.0, cy),
                        Vec2::new(16.0, 14.0),
                    );
                    paint_torii_icon(&painter, torii_rect, p.accent, 1.55);

                    let brand_text = painter.text(
                        egui::pos2(brand_rect.left() + 44.0, cy),
                        egui::Align2::LEFT_CENTER,
                        "KOTODAMA",
                        FontId::proportional(11.5),
                        p.text,
                    );
                    let sep_x = brand_text.right() + 10.0;
                    painter.line_segment(
                        [egui::pos2(sep_x, cy - 6.0), egui::pos2(sep_x, cy + 6.0)],
                        egui::Stroke::new(1.0, p.outline_strong),
                    );
                    painter.text(
                        egui::pos2(sep_x + 10.0, cy),
                        egui::Align2::LEFT_CENTER,
                        "言霊",
                        FontId::proportional(11.5),
                        p.muted,
                    );

                    // Center drag zone.
                    let window_width = full_rect.width();
                    let right_cluster_width =
                        WINDOW_CONTROL_WIDTH * 3.0 + 16.0 + 1.0 + 12.0 + 30.0 + 10.0 + 68.0 + 10.0;
                    let drag_width = (ui.available_width() - right_cluster_width).max(0.0);
                    let (drag_rect, drag) = ui.allocate_exact_size(
                        Vec2::new(drag_width, TITLEBAR_HEIGHT),
                        egui::Sense::click_and_drag(),
                    );
                    if window_width >= 1080.0 {
                        let center_label = if !self.pages.is_empty() {
                            format!(
                                "{}  ·  {}",
                                truncate_chars(&self.book_title, 34),
                                self.current_page_label()
                            )
                        } else {
                            self.t(
                                "ТИХОЕ ПРОСТРАНСТВО ДЛЯ ИСТОРИЙ",
                                "A QUIET SANCTUARY FOR STORIES",
                            )
                            .to_owned()
                        };
                        ui.painter().text(
                            drag_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            center_label,
                            FontId::proportional(10.0),
                            p.dim,
                        );
                    }
                    if drag.drag_started_by(egui::PointerButton::Primary) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if drag.double_clicked() {
                        let maximized =
                            ui.input(|input| input.viewport().maximized.unwrap_or(false));
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    }

                    // Right cluster: language capsule, vector theme switch, hairline, native window controls.
                    let ctx = ui.ctx().clone();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        let close = draw_window_control(ui, WindowControl::Close, p, reduce_motion);
                        if close.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let maximized =
                            ui.input(|input| input.viewport().maximized.unwrap_or(false));
                        let maximize = draw_window_control(
                            ui,
                            WindowControl::Maximize { maximized },
                            p,
                            reduce_motion,
                        );
                        if maximize.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        let minimize =
                            draw_window_control(ui, WindowControl::Minimize, p, reduce_motion);
                        if minimize.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }

                        ui.add_space(10.0);
                        let (div_rect, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 16.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [div_rect.center_top(), div_rect.center_bottom()],
                            egui::Stroke::new(1.0, p.outline),
                        );
                        ui.add_space(10.0);

                        // Vector theme toggle button (Sun / Crescent Moon).
                        let (theme_rect, theme_resp) =
                            ui.allocate_exact_size(Vec2::new(30.0, 26.0), egui::Sense::click());
                        let theme_hover = motion::boolean(
                            ui.ctx(),
                            theme_resp.id,
                            theme_resp.hovered(),
                            motion::HOVER,
                            reduce_motion,
                        );
                        let theme_fill =
                            motion::lerp_color(Color32::TRANSPARENT, p.card_hover, theme_hover);
                        if theme_fill.a() > 0 {
                            ui.painter().rect_filled(
                                theme_rect,
                                egui::CornerRadius::same(7),
                                theme_fill,
                            );
                        }
                        ui.painter().rect_stroke(
                            theme_rect,
                            egui::CornerRadius::same(7),
                            egui::Stroke::new(
                                1.0,
                                motion::lerp_color(p.outline, p.outline_strong, theme_hover),
                            ),
                            egui::StrokeKind::Inside,
                        );
                        paint_theme_icon(
                            ui.painter(),
                            theme_rect.center(),
                            self.preferences.theme == UiTheme::Dark,
                            p.text,
                            p.titlebar,
                        );
                        if theme_resp.clicked() {
                            let next = if self.preferences.theme == UiTheme::Dark {
                                UiTheme::Light
                            } else {
                                UiTheme::Dark
                            };
                            self.set_theme(next, &ctx);
                        }
                        theme_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(if self.preferences.theme == UiTheme::Dark {
                                self.t(
                                    "Переключить на светлую тему (Washi)",
                                    "Switch to Light theme (Washi)",
                                )
                            } else {
                                self.t(
                                    "Переключить на тёмную тему (Sumi)",
                                    "Switch to Dark theme (Sumi)",
                                )
                            });

                        ui.add_space(8.0);

                        // Unified RU / EN segmented capsule.
                        let (capsule_rect, _) =
                            ui.allocate_exact_size(Vec2::new(68.0, 26.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            capsule_rect,
                            egui::CornerRadius::same(7),
                            p.card_soft,
                        );
                        ui.painter().rect_stroke(
                            capsule_rect,
                            egui::CornerRadius::same(7),
                            egui::Stroke::new(1.0, p.outline),
                            egui::StrokeKind::Inside,
                        );

                        let half_w = capsule_rect.width() * 0.5;
                        let ru_rect = egui::Rect::from_min_size(
                            capsule_rect.min,
                            Vec2::new(half_w, capsule_rect.height()),
                        );
                        let en_rect = egui::Rect::from_min_size(
                            egui::pos2(capsule_rect.min.x + half_w, capsule_rect.min.y),
                            Vec2::new(half_w, capsule_rect.height()),
                        );

                        for (lang, label, seg_rect) in [
                            (UiLanguage::Russian, "RU", ru_rect),
                            (UiLanguage::English, "EN", en_rect),
                        ] {
                            let seg_id = ui.make_persistent_id(("titlebar-lang", label));
                            let seg_resp = ui.interact(seg_rect, seg_id, egui::Sense::click());
                            let active = self.preferences.language == lang;
                            let hover = motion::boolean(
                                ui.ctx(),
                                seg_id.with("h"),
                                seg_resp.hovered(),
                                motion::HOVER,
                                reduce_motion,
                            );
                            if active {
                                ui.painter().rect_filled(
                                    seg_rect.shrink(2.0),
                                    egui::CornerRadius::same(5),
                                    p.accent_soft,
                                );
                                ui.painter().rect_stroke(
                                    seg_rect.shrink(2.0),
                                    egui::CornerRadius::same(5),
                                    egui::Stroke::new(1.0, p.accent.gamma_multiply(0.55)),
                                    egui::StrokeKind::Inside,
                                );
                            } else if hover > 0.02 {
                                ui.painter().rect_filled(
                                    seg_rect.shrink(2.0),
                                    egui::CornerRadius::same(5),
                                    p.card_hover.gamma_multiply(hover),
                                );
                            }
                            let txt_col = if active {
                                p.text
                            } else {
                                motion::lerp_color(p.muted, p.text, hover)
                            };
                            ui.painter().text(
                                seg_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                FontId::proportional(9.5),
                                txt_col,
                            );
                            if seg_resp.clicked() {
                                self.set_language(lang);
                            }
                            seg_resp.on_hover_cursor(CursorIcon::PointingHand);
                        }
                    });
                });
            });
    }
}

#[derive(Clone, Copy)]
enum WindowControl {
    Minimize,
    Maximize { maximized: bool },
    Close,
}

#[derive(Clone, Copy)]
enum ImportCardKind {
    Archive,
    Folder,
}

// ============================================================================
// Vector Shinto / Minimalist Graphics & Custom Controls
// ============================================================================

fn paint_torii_icon(painter: &egui::Painter, rect: egui::Rect, color: Color32, width: f32) {
    let w = rect.width();
    let h = rect.height();
    let stroke = egui::Stroke::new(width, color);
    let accent_stroke = egui::Stroke::new(width * 1.15, color);

    // Top kasagi beam with subtle upward temple flare at tips.
    let top_y = rect.top() + h * 0.16;
    let tip_y = rect.top() + h * 0.08;
    painter.line_segment(
        [
            egui::pos2(rect.left() + w * 0.08, top_y),
            egui::pos2(rect.right() - w * 0.08, top_y),
        ],
        accent_stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left() + w * 0.08, top_y),
            egui::pos2(rect.left(), tip_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(rect.right() - w * 0.08, top_y),
            egui::pos2(rect.right(), tip_y),
        ],
        stroke,
    );

    // Lower nuki tie-beam.
    let nuki_y = rect.top() + h * 0.42;
    painter.line_segment(
        [
            egui::pos2(rect.left() + w * 0.12, nuki_y),
            egui::pos2(rect.right() - w * 0.12, nuki_y),
        ],
        stroke,
    );

    // Center gakuzuka strut.
    painter.line_segment(
        [
            egui::pos2(rect.center().x, top_y),
            egui::pos2(rect.center().x, nuki_y),
        ],
        stroke,
    );

    // Left and right hashira pillars.
    let left_x = rect.left() + w * 0.27;
    let right_x = rect.right() - w * 0.27;
    painter.line_segment(
        [
            egui::pos2(left_x, top_y),
            egui::pos2(left_x - w * 0.03, rect.bottom()),
        ],
        stroke,
    );
    painter.line_segment(
        [
            egui::pos2(right_x, top_y),
            egui::pos2(right_x + w * 0.03, rect.bottom()),
        ],
        stroke,
    );
}

fn paint_hanko_seal(
    painter: &egui::Painter,
    rect: egui::Rect,
    fill: Color32,
    glyph_color: Color32,
    glyph: &str,
) {
    painter.rect_filled(rect, egui::CornerRadius::same(4), fill);
    painter.rect_stroke(
        rect.shrink(1.5),
        egui::CornerRadius::same(3),
        egui::Stroke::new(0.75, glyph_color.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(rect.height() * 0.56),
        glyph_color,
    );
}

fn paint_shinto_divider(ui: &mut egui::Ui, p: Palette) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 9.0), egui::Sense::hover());
    let cy = rect.center().y;
    let cx = rect.center().x;
    let stroke = egui::Stroke::new(1.0, p.outline);
    ui.painter().line_segment(
        [egui::pos2(rect.left(), cy), egui::pos2(cx - 8.0, cy)],
        stroke,
    );
    ui.painter().line_segment(
        [egui::pos2(cx + 8.0, cy), egui::pos2(rect.right(), cy)],
        stroke,
    );
    // Tiny hishi diamond in center.
    let d = 2.6;
    let diamond = vec![
        egui::pos2(cx, cy - d),
        egui::pos2(cx + d, cy),
        egui::pos2(cx, cy + d),
        egui::pos2(cx - d, cy),
    ];
    ui.painter().add(egui::Shape::convex_polygon(
        diamond,
        p.accent.gamma_multiply(0.75),
        egui::Stroke::NONE,
    ));
}

fn paint_nav_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    section: HomeSection,
    color: Color32,
) {
    let stroke = egui::Stroke::new(1.35, color);
    match section {
        HomeSection::Library => {
            // Three clean vertical book spines (minimal shelf).
            let r1 =
                egui::Rect::from_center_size(center + Vec2::new(-5.0, 0.0), Vec2::new(3.5, 12.0));
            let r2 = egui::Rect::from_center_size(center, Vec2::new(3.5, 12.0));
            let r3 =
                egui::Rect::from_center_size(center + Vec2::new(5.0, 0.5), Vec2::new(3.5, 11.0));
            for r in [r1, r2, r3] {
                painter.rect_stroke(
                    r,
                    egui::CornerRadius::same(1),
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
        HomeSection::Browse => {
            // Square frame with plus sign (import).
            let box_rect = egui::Rect::from_center_size(center, Vec2::splat(13.0));
            painter.rect_stroke(
                box_rect,
                egui::CornerRadius::same(3),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [center + Vec2::new(-3.2, 0.0), center + Vec2::new(3.2, 0.0)],
                stroke,
            );
            painter.line_segment(
                [center + Vec2::new(0.0, -3.2), center + Vec2::new(0.0, 3.2)],
                stroke,
            );
        }
        HomeSection::Activity => {
            // Minimalist clock face.
            painter.circle_stroke(center, 6.5, stroke);
            painter.line_segment([center, center + Vec2::new(0.0, -3.6)], stroke);
            painter.line_segment([center, center + Vec2::new(2.8, 1.6)], stroke);
        }
        HomeSection::Settings => {
            // Two minimalist horizontal sliders.
            painter.line_segment(
                [
                    center + Vec2::new(-6.5, -3.2),
                    center + Vec2::new(6.5, -3.2),
                ],
                stroke,
            );
            painter.circle_filled(center + Vec2::new(-2.0, -3.2), 2.1, color);
            painter.line_segment(
                [center + Vec2::new(-6.5, 3.2), center + Vec2::new(6.5, 3.2)],
                stroke,
            );
            painter.circle_filled(center + Vec2::new(2.5, 3.2), 2.1, color);
        }
    }
}

fn paint_search_icon(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    let stroke = egui::Stroke::new(1.35, color);
    let lens = center + Vec2::new(-1.5, -1.5);
    painter.circle_stroke(lens, 4.5, stroke);
    painter.line_segment(
        [lens + Vec2::new(3.3, 3.3), lens + Vec2::new(6.6, 6.6)],
        stroke,
    );
}

fn paint_theme_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    is_dark: bool,
    color: Color32,
    bg: Color32,
) {
    if is_dark {
        // Sun: switch to Washi light mode.
        let stroke = egui::Stroke::new(1.3, color);
        painter.circle_stroke(center, 3.4, stroke);
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let dir = Vec2::new(angle.cos(), angle.sin());
            painter.line_segment([center + dir * 5.2, center + dir * 6.8], stroke);
        }
    } else {
        // Crescent moon: switch to Sumi dark mode.
        painter.circle_filled(center, 5.2, color);
        painter.circle_filled(center + Vec2::new(2.6, -2.0), 4.4, bg);
    }
}

fn draw_search_input(
    ui: &mut egui::Ui,
    query: &mut String,
    hint: &str,
    width: f32,
    p: Palette,
    focus_requested: &mut bool,
) {
    let frame_id = ui.make_persistent_id("kotodama-library-search-frame");
    let focused_prev = ui.ctx().memory(|m| m.has_focus(frame_id.with("input")));
    let border = if focused_prev { p.accent } else { p.outline };

    egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width((width - 20.0).max(110.0));
            ui.set_height(24.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_search_icon(
                    ui.painter(),
                    icon_rect.center(),
                    if focused_prev { p.accent } else { p.muted },
                );

                let clear_space = if query.is_empty() { 0.0 } else { 22.0 };
                let input_w = (ui.available_width() - clear_space).max(60.0);
                let resp = ui.add_sized(
                    [input_w, 22.0],
                    egui::TextEdit::singleline(query)
                        .id(frame_id.with("input"))
                        .frame(egui::Frame::NONE)
                        .hint_text(RichText::new(hint).color(p.dim).size(12.5)),
                );
                if *focus_requested {
                    resp.request_focus();
                    *focus_requested = false;
                }

                if !query.is_empty() {
                    let (x_rect, x_resp) =
                        ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                    if x_resp.hovered() {
                        ui.painter()
                            .circle_filled(x_rect.center(), 8.0, p.card_hover);
                    }
                    let c = x_rect.center();
                    let stroke = egui::Stroke::new(1.3, p.muted);
                    ui.painter()
                        .line_segment([c + Vec2::new(-3.0, -3.0), c + Vec2::new(3.0, 3.0)], stroke);
                    ui.painter()
                        .line_segment([c + Vec2::new(3.0, -3.0), c + Vec2::new(-3.0, 3.0)], stroke);
                    if x_resp.clicked() {
                        query.clear();
                    }
                    x_resp.on_hover_cursor(CursorIcon::PointingHand);
                }
            });
        });
}

fn sidebar_nav_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    section: HomeSection,
    label: &str,
    size: Vec2,
    p: Palette,
    reduce_motion: bool,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("hover"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let pressed = motion::boolean(
        ui.ctx(),
        id.with("press"),
        response.is_pointer_button_down_on(),
        motion::BUTTON_PRESS,
        reduce_motion,
    );

    let base = if selected {
        p.accent_soft
    } else {
        Color32::TRANSPARENT
    };
    let target_fill = if selected {
        p.accent_soft.gamma_multiply(1.3)
    } else {
        p.card_hover.gamma_multiply(0.75)
    };
    let fill = motion::lerp_color(base, target_fill, hover);
    let scale = 1.0 - 0.02 * pressed;
    let visual = egui::Rect::from_center_size(rect.center(), rect.size() * scale);

    if fill.a() > 0 {
        ui.painter()
            .rect_filled(visual, egui::CornerRadius::same(9), fill);
    }
    if selected {
        ui.painter().rect_stroke(
            visual,
            egui::CornerRadius::same(9),
            egui::Stroke::new(1.0, p.accent.gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
    }

    let icon_color = if selected {
        p.accent_bright
    } else {
        motion::lerp_color(p.muted, p.text, hover)
    };
    let text_color = if selected {
        p.text
    } else {
        motion::lerp_color(p.muted, p.text, hover)
    };

    paint_nav_icon(
        ui.painter(),
        egui::pos2(visual.left() + 22.0, visual.center().y),
        section,
        icon_color,
    );
    ui.painter().text(
        egui::pos2(visual.left() + 42.0, visual.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.5),
        text_color,
    );

    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn filter_tab_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    count: usize,
    p: Palette,
    reduce_motion: bool,
    selected: bool,
) -> egui::Response {
    let count_str = count.to_string();
    let approx_w =
        (label.chars().count() as f32 * 7.6 + count_str.len() as f32 * 7.0 + 42.0).max(94.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(approx_w, 32.0), egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("hover"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let pressed = motion::boolean(
        ui.ctx(),
        id.with("press"),
        response.is_pointer_button_down_on(),
        motion::BUTTON_PRESS,
        reduce_motion,
    );
    let visual = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.025 * pressed));

    let fill = if selected {
        p.card
    } else if hover > 0.02 {
        p.card_hover.gamma_multiply(hover * 0.75)
    } else {
        Color32::TRANSPARENT
    };
    if fill.a() > 0 {
        ui.painter()
            .rect_filled(visual, egui::CornerRadius::same(7), fill);
    }
    if selected {
        ui.painter().rect_stroke(
            visual,
            egui::CornerRadius::same(7),
            egui::Stroke::new(1.0, p.outline),
            egui::StrokeKind::Inside,
        );
    }

    let text_color = if selected {
        p.text
    } else {
        motion::lerp_color(p.muted, p.text, hover)
    };
    let count_color = if selected { p.accent_bright } else { p.dim };

    let text_galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(12.5), text_color);
    let count_galley = ui
        .painter()
        .layout_no_wrap(count_str, FontId::monospace(10.5), count_color);
    let total_w = text_galley.size().x + 8.0 + count_galley.size().x;
    let start_x = visual.center().x - total_w * 0.5;

    ui.painter().galley(
        egui::pos2(start_x, visual.center().y - text_galley.size().y * 0.5),
        text_galley,
        text_color,
    );
    ui.painter().galley(
        egui::pos2(
            start_x + total_w - count_galley.size().x,
            visual.center().y - count_galley.size().y * 0.5 + 0.5,
        ),
        count_galley,
        count_color,
    );

    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn motion_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    size: Vec2,
    p: Palette,
    reduce_motion: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("hover"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let pressed = motion::boolean(
        ui.ctx(),
        id.with("pressed"),
        response.is_pointer_button_down_on(),
        motion::BUTTON_PRESS,
        reduce_motion,
    );
    let scale = 1.0 - 0.025 * pressed;
    let visual = egui::Rect::from_center_size(rect.center(), rect.size() * scale);
    let fill = motion::lerp_color(p.accent, p.accent_bright, hover * 0.55)
        .gamma_multiply(1.0 - pressed * 0.08);

    if hover > 0.01 {
        ui.painter().rect_filled(
            visual.translate(Vec2::new(0.0, 3.0)),
            egui::CornerRadius::same(10),
            p.shadow.gamma_multiply(hover * 0.8),
        );
    }
    ui.painter()
        .rect_filled(visual, egui::CornerRadius::same(9), fill);
    // Subtle top light catch.
    ui.painter().line_segment(
        [
            egui::pos2(visual.left() + 10.0, visual.top() + 1.0),
            egui::pos2(visual.right() - 10.0, visual.top() + 1.0),
        ],
        egui::Stroke::new(1.0, Color32::from_white_alpha(48)),
    );
    ui.painter().text(
        visual.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        Color32::from_rgb(252, 248, 244),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn secondary_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    size: Vec2,
    p: Palette,
    reduce_motion: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("hover"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let pressed = motion::boolean(
        ui.ctx(),
        id.with("press"),
        response.is_pointer_button_down_on(),
        motion::BUTTON_PRESS,
        reduce_motion,
    );
    let visual = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.025 * pressed));

    let fill = motion::lerp_color(p.card_soft, p.card_hover, hover);
    let border = motion::lerp_color(p.outline, p.outline_strong, hover);
    ui.painter()
        .rect_filled(visual, egui::CornerRadius::same(8), fill);
    ui.painter().rect_stroke(
        visual,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        visual.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        p.text,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn segment_choice_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    size: Vec2,
    p: Palette,
    reduce_motion: bool,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("hover"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let fill = if selected {
        p.accent_soft
    } else {
        motion::lerp_color(p.card_soft, p.card_hover, hover)
    };
    let border = if selected {
        p.accent.gamma_multiply(0.75)
    } else {
        motion::lerp_color(p.outline, p.outline_strong, hover)
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(9), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.5),
        if selected {
            p.text
        } else {
            motion::lerp_color(p.muted, p.text, hover)
        },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn reader_pill_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    active: bool,
    p: Palette,
    reduce_motion: bool,
) -> egui::Response {
    let width = (label.chars().count() as f32 * 7.2 + 22.0).max(30.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("h"),
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    let fill = if active {
        p.accent_soft
    } else {
        motion::lerp_color(p.card_soft, p.card_hover, hover)
    };
    let border = if active {
        p.accent.gamma_multiply(0.65)
    } else {
        p.outline
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(7), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        if active {
            p.text
        } else {
            motion::lerp_color(p.muted, p.text, hover)
        },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn paint_toggle_switch(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut bool,
    p: Palette,
    reduce_motion: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), egui::Sense::click());
    let mut changed = false;
    if response.clicked() {
        *value = !*value;
        changed = true;
    }
    let t = motion::boolean(ui.ctx(), id, *value, motion::NAV_INDICATOR, reduce_motion);
    let track_fill = motion::lerp_color(p.card_soft, p.accent, t);
    let track_stroke = motion::lerp_color(p.outline_strong, p.accent, t);
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(12), track_fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, track_stroke),
        egui::StrokeKind::Inside,
    );
    let knob_x = rect.left() + 12.0 + t * (rect.width() - 24.0);
    let knob_color = motion::lerp_color(p.muted, Color32::from_rgb(252, 248, 244), t);
    ui.painter()
        .circle_filled(egui::pos2(knob_x, rect.center().y), 8.5, knob_color);
    response.on_hover_cursor(CursorIcon::PointingHand);
    changed
}

fn import_action_card(
    ui: &mut egui::Ui,
    id: egui::Id,
    kind: ImportCardKind,
    kicker: &str,
    title: &str,
    subtitle: &str,
    cta: &str,
    p: Palette,
    reduce_motion: bool,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(290.0, 176.0), egui::Sense::click());
    let hover = motion::boolean(
        ui.ctx(),
        id.with("h"),
        response.hovered(),
        motion::CARD_HOVER,
        reduce_motion,
    );
    let visual = rect.translate(Vec2::new(0.0, -3.0 * hover));

    if hover > 0.01 {
        ui.painter().rect_filled(
            visual.translate(Vec2::new(0.0, 6.0)),
            egui::CornerRadius::same(14),
            p.shadow.gamma_multiply(hover * 0.7),
        );
    }
    let fill = motion::lerp_color(p.card, p.card_hover, hover * 0.55);
    let stroke = motion::lerp_color(p.outline, p.accent.gamma_multiply(0.75), hover);
    ui.painter()
        .rect_filled(visual, egui::CornerRadius::same(14), fill);
    ui.painter().rect_stroke(
        visual,
        egui::CornerRadius::same(14),
        egui::Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );

    // Icon badge.
    let icon_box = egui::Rect::from_min_size(visual.min + Vec2::new(20.0, 20.0), Vec2::splat(38.0));
    ui.painter()
        .rect_filled(icon_box, egui::CornerRadius::same(9), p.accent_soft);
    let icon_stroke = egui::Stroke::new(1.5, p.accent_bright);
    let ic = icon_box.center();
    match kind {
        ImportCardKind::Archive => {
            let r = egui::Rect::from_center_size(ic, Vec2::new(16.0, 18.0));
            ui.painter().rect_stroke(
                r,
                egui::CornerRadius::same(2),
                icon_stroke,
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(r.left() + 3.0, ic.y - 3.0),
                    egui::pos2(r.right() - 3.0, ic.y - 3.0),
                ],
                icon_stroke,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(r.left() + 3.0, ic.y + 2.0),
                    egui::pos2(r.right() - 3.0, ic.y + 2.0),
                ],
                icon_stroke,
            );
        }
        ImportCardKind::Folder => {
            let body =
                egui::Rect::from_center_size(ic + Vec2::new(0.0, 2.0), Vec2::new(18.0, 13.0));
            ui.painter().rect_stroke(
                body,
                egui::CornerRadius::same(2),
                icon_stroke,
                egui::StrokeKind::Inside,
            );
            ui.painter().line_segment(
                [
                    egui::pos2(body.left(), body.top() - 3.0),
                    egui::pos2(body.left() + 7.0, body.top() - 3.0),
                ],
                icon_stroke,
            );
        }
    }

    ui.painter().text(
        visual.min + Vec2::new(20.0, 72.0),
        egui::Align2::LEFT_TOP,
        kicker,
        FontId::proportional(10.0),
        p.dim,
    );
    ui.painter().text(
        visual.min + Vec2::new(20.0, 88.0),
        egui::Align2::LEFT_TOP,
        title,
        FontId::proportional(18.0),
        p.text,
    );
    ui.painter().text(
        visual.min + Vec2::new(20.0, 114.0),
        egui::Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(12.0),
        p.muted,
    );

    let cta_color = motion::lerp_color(p.accent, p.accent_bright, hover);
    ui.painter().text(
        egui::pos2(visual.left() + 20.0, visual.bottom() - 20.0),
        egui::Align2::LEFT_CENTER,
        format!("{cta}  →"),
        FontId::proportional(12.5),
        cta_color,
    );

    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

fn section_header(ui: &mut egui::Ui, title: &str, subtitle: &str, badge: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(title).size(28.0).strong().color(p.text));
            ui.label(RichText::new(subtitle).size(12.5).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(badge)
                    .size(10.0)
                    .color(p.dim)
                    .extra_letter_spacing(1.4),
            );
        });
    });
}

fn draw_window_control(
    ui: &mut egui::Ui,
    control: WindowControl,
    p: Palette,
    reduce_motion: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(WINDOW_CONTROL_WIDTH, TITLEBAR_HEIGHT),
        egui::Sense::click(),
    );
    let is_close = matches!(control, WindowControl::Close);
    let hover = motion::boolean(
        ui.ctx(),
        response.id,
        response.hovered(),
        motion::HOVER,
        reduce_motion,
    );
    if hover > 0.001 || response.is_pointer_button_down_on() {
        let fill = if is_close {
            Color32::from_rgba_unmultiplied(196, 46, 42, (hover * 255.0) as u8)
        } else {
            p.card_hover.gamma_multiply(hover)
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::ZERO, fill);
    }
    let pressed = motion::boolean(
        ui.ctx(),
        response.id.with("pressed"),
        response.is_pointer_button_down_on(),
        motion::BUTTON_PRESS,
        reduce_motion,
    );
    let icon_color = if is_close && response.hovered() {
        Color32::WHITE
    } else {
        p.text
    };
    let center = rect.center();
    let icon_scale = 1.0 - pressed * 0.04;
    let stroke = egui::Stroke::new(1.25, icon_color);
    match control {
        WindowControl::Minimize => {
            ui.painter().line_segment(
                [
                    egui::pos2(center.x - 5.5 * icon_scale, center.y + 2.5 * icon_scale),
                    egui::pos2(center.x + 5.5 * icon_scale, center.y + 2.5 * icon_scale),
                ],
                stroke,
            );
        }
        WindowControl::Maximize { maximized: false } => {
            let icon = egui::Rect::from_center_size(center, Vec2::splat(9.5 * icon_scale));
            ui.painter().rect_stroke(
                icon,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        WindowControl::Maximize { maximized: true } => {
            let back = egui::Rect::from_center_size(
                center + Vec2::new(2.0, -2.0) * icon_scale,
                Vec2::splat(7.5 * icon_scale),
            );
            let front = egui::Rect::from_center_size(
                center + Vec2::new(-1.5, 1.5) * icon_scale,
                Vec2::splat(7.5 * icon_scale),
            );
            ui.painter().rect_stroke(
                back,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .rect_filled(front, egui::CornerRadius::same(1), p.titlebar);
            ui.painter().rect_stroke(
                front,
                egui::CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        WindowControl::Close => {
            ui.painter().line_segment(
                [
                    center + Vec2::new(-4.5, -4.5) * icon_scale,
                    center + Vec2::new(4.5, 4.5) * icon_scale,
                ],
                stroke,
            );
            ui.painter().line_segment(
                [
                    center + Vec2::new(4.5, -4.5) * icon_scale,
                    center + Vec2::new(-4.5, 4.5) * icon_scale,
                ],
                stroke,
            );
        }
    }
    response.on_hover_text(match control {
        WindowControl::Minimize => "Minimize",
        WindowControl::Maximize { .. } => "Maximize / Restore",
        WindowControl::Close => "Close",
    })
}

impl eframe::App for KotodamaApp {
    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        self.poll_cover_jobs(&ctx);
        self.poll_page_jobs(&ctx);
        self.tick_motion(&ctx);
        if !self.fullscreen {
            self.window_titlebar(root_ui);
        }

        let pointer_moved = ctx.input(|input| input.pointer.delta().length_sq() > 0.25);
        let next = if self.rtl {
            egui::Key::ArrowLeft
        } else {
            egui::Key::ArrowRight
        };
        let previous = if self.rtl {
            egui::Key::ArrowRight
        } else {
            egui::Key::ArrowLeft
        };
        let next_pressed =
            ctx.input(|input| input.key_pressed(next) || input.key_pressed(egui::Key::PageDown));
        let previous_pressed =
            ctx.input(|input| input.key_pressed(previous) || input.key_pressed(egui::Key::PageUp));
        let f11_pressed = ctx.input(|input| input.key_pressed(egui::Key::F11));
        let escape_pressed = ctx.input(|input| input.key_pressed(egui::Key::Escape));

        if pointer_moved || next_pressed || previous_pressed || f11_pressed || escape_pressed {
            self.last_interaction = Instant::now();
        }
        if f11_pressed {
            self.toggle_fullscreen(&ctx);
        }
        if escape_pressed {
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            self.immersive = false;
        }

        if !self.pages.is_empty() {
            let space_pressed = ctx.input(|i| i.key_pressed(egui::Key::Space));
            let home_pressed = ctx.input(|i| i.key_pressed(egui::Key::Home));
            let end_pressed = ctx.input(|i| i.key_pressed(egui::Key::End));
            let focus_toggle =
                ctx.input(|i| i.key_pressed(egui::Key::H) || i.key_pressed(egui::Key::I));
            let zoom_in =
                ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals));
            let zoom_out = ctx.input(|i| i.key_pressed(egui::Key::Minus));
            let zoom_reset = ctx.input(|i| i.key_pressed(egui::Key::Num0));

            if next_pressed || space_pressed {
                self.next_spread();
            }
            if previous_pressed {
                self.previous_spread();
            }
            if home_pressed {
                self.jump_to_spread(0);
            }
            if end_pressed && !self.spreads.is_empty() {
                self.jump_to_spread(self.spreads.len() - 1);
            }
            if focus_toggle {
                self.immersive = !self.immersive;
                self.last_interaction = Instant::now();
            }
            if zoom_in {
                self.zoom = (self.zoom + 0.1).clamp(0.35, 4.0);
            }
            if zoom_out {
                self.zoom = (self.zoom - 0.1).clamp(0.35, 4.0);
            }
            if zoom_reset {
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
                self.fit_mode = FitMode::Page;
            }

            let dropped = dropped_file_paths(&ctx);
            if let Some(path) = dropped.into_iter().next() {
                self.open_path(path);
            }

            let hud_target_visible =
                !self.immersive || self.last_interaction.elapsed() < Duration::from_secs(2);
            let hud_duration = if hud_target_visible {
                motion::MODAL_OPEN
            } else {
                motion::MODAL_CLOSE
            };
            let hud_opacity = motion::boolean(
                &ctx,
                egui::Id::unique("kotodama-reader-hud-opacity"),
                hud_target_visible,
                hud_duration,
                self.preferences.reduce_motion,
            );
            if hud_opacity > 0.005 || hud_target_visible {
                self.top_bar(root_ui, hud_opacity);
                self.bottom_bar(root_ui, hud_opacity);
            }
            self.show_reader(root_ui);
        } else {
            if self.active_section == HomeSection::Library
                && ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F))
            {
                self.focus_search_requested = true;
            }
            let dropped = dropped_file_paths(&ctx);
            if let Some(path) = dropped.into_iter().next() {
                self.open_path(path);
            }
            self.show_home(root_ui);
        }

        if let Some(message) = self.message.clone() {
            let p = self.palette();
            let mut dismiss = false;
            egui::Area::new(egui::Id::unique("kotodama-error-toast"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -22.0))
                .show(root_ui.ctx(), |ui| {
                    surface_card(ui, p, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("!")
                                    .size(16.0)
                                    .strong()
                                    .color(p.accent_bright),
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(
                                        self.t("Не удалось выполнить действие", "Action failed"),
                                    )
                                    .size(12.5)
                                    .strong()
                                    .color(p.text),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(message).size(11.5).color(p.muted),
                                    )
                                    .wrap(),
                                );
                            });
                            if ui.small_button("×").clicked() {
                                dismiss = true;
                            }
                        });
                    });
                });
            if dismiss {
                self.message = None;
            }
        }

        // Crisp 1px outer frame for borderless desktop windows.
        if !self.fullscreen {
            let p = self.palette();
            let full = root_ui.max_rect();
            root_ui.painter().rect_stroke(
                full,
                egui::CornerRadius::ZERO,
                egui::Stroke::new(1.0, p.outline),
                egui::StrokeKind::Inside,
            );
            self.resize_handles(root_ui);
        }
    }
}

// ============================================================================
// Helpers, Fonts, Theme & Storage
// ============================================================================

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::empty();

    // Primary UI font (Segoe UI / Arial) memory-mapped to avoid heap allocation
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(file) = File::open(path) {
            if let Ok(mmap) = unsafe { memmap2::Mmap::map(&file) } {
                let mmap_ref: &'static memmap2::Mmap = Box::leak(Box::new(mmap));
                let bytes: &'static [u8] = mmap_ref.as_ref();
                fonts.font_data.insert(
                    "kotodama-ui".to_owned(),
                    Arc::new(egui::FontData::from_static(bytes)),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("kotodama-ui".to_owned());
                fonts
                    .families
                    .entry(egui::FontFamily::Monospace)
                    .or_default()
                    .push("kotodama-ui".to_owned());
                break;
            }
        }
    }

    // Japanese CJK font (MS Gothic / Meiryo / Yu Gothic) for "言霊" brand mark
    for path in [
        r"C:\Windows\Fonts\msgothic.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        r"C:\Windows\Fonts\YuGothR.ttc",
    ] {
        if let Ok(file) = File::open(path) {
            if let Ok(mmap) = unsafe { memmap2::Mmap::map(&file) } {
                let mmap_ref: &'static memmap2::Mmap = Box::leak(Box::new(mmap));
                let bytes: &'static [u8] = mmap_ref.as_ref();
                fonts.font_data.insert(
                    "kotodama-cjk".to_owned(),
                    Arc::new(egui::FontData::from_static(bytes)),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("kotodama-cjk".to_owned());
                break;
            }
        }
    }

    ctx.set_fonts(fonts);
}

fn clean_book_title(path: &Path) -> String {
    path.file_stem()
        .or_else(|| path.file_name())
        .and_then(|value| value.to_str())
        .unwrap_or("Untitled")
        .replace('_', " ")
        .replace('-', " ")
        .trim()
        .to_owned()
}

fn cover_crop_uv(source: Vec2, target: Vec2) -> egui::Rect {
    let target_aspect = target.x / target.y.max(1.0);
    let source_aspect = source.x / source.y.max(1.0);
    if source_aspect > target_aspect {
        let visible = target_aspect / source_aspect;
        let left = (1.0 - visible) * 0.5;
        egui::Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + visible, 1.0))
    } else {
        let visible = source_aspect / target_aspect;
        let top = (1.0 - visible) * 0.5;
        egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + visible))
    }
}

fn paint_rounded_image(
    ui: &egui::Ui,
    texture: &TextureHandle,
    rect: egui::Rect,
    uv: egui::Rect,
    radius: u8,
    tint: Color32,
) {
    egui::Image::from_texture(egui::load::SizedTexture::new(texture.id(), rect.size()))
        .uv(uv)
        .corner_radius(egui::CornerRadius::same(radius))
        .tint(tint)
        .paint_at(ui, rect);
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut output: String = value.chars().take(keep).collect();
    output.push('…');
    output
}

fn title_count_label(count: usize, language: UiLanguage) -> String {
    match language {
        UiLanguage::English => format!("{} {}", count, if count == 1 { "title" } else { "titles" }),
        UiLanguage::Russian => {
            let n = count % 100;
            let last = count % 10;
            let word = if (11..=14).contains(&n) {
                "тайтлов"
            } else if last == 1 {
                "тайтл"
            } else if (2..=4).contains(&last) {
                "тайтла"
            } else {
                "тайтлов"
            };
            format!("{count} {word}")
        }
    }
}

fn status_color(status: BookStatus, theme: UiTheme) -> Color32 {
    match (status, theme) {
        // Muted traditional Japanese pigment tones (matcha, amber, indigo, vermilion).
        (BookStatus::Reading, UiTheme::Dark) => Color32::from_rgb(112, 198, 134),
        (BookStatus::OnHold, UiTheme::Dark) => Color32::from_rgb(218, 168, 86),
        (BookStatus::Completed, UiTheme::Dark) => Color32::from_rgb(122, 168, 224),
        (BookStatus::Dropped, UiTheme::Dark) => Color32::from_rgb(224, 108, 96),
        (BookStatus::Reading, UiTheme::Light) => Color32::from_rgb(44, 128, 72),
        (BookStatus::OnHold, UiTheme::Light) => Color32::from_rgb(168, 108, 28),
        (BookStatus::Completed, UiTheme::Light) => Color32::from_rgb(48, 94, 168),
        (BookStatus::Dropped, UiTheme::Light) => Color32::from_rgb(184, 54, 42),
    }
}

fn surface_card<R>(
    ui: &mut egui::Ui,
    p: Palette,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let response = egui::Frame::new()
        .fill(p.card)
        .stroke(egui::Stroke::new(1.0, p.outline))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(20))
        .shadow(egui::epaint::Shadow {
            offset: [0, 8],
            blur: 22,
            spread: 0,
            color: p.shadow,
        })
        .show(ui, add_contents);
    let rect = response.response.rect;
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 18.0, rect.top() + 1.0),
            egui::pos2(rect.right() - 18.0, rect.top() + 1.0),
        ],
        egui::Stroke::new(1.0, p.text.gamma_multiply(0.08)),
    );
    response.inner
}

fn paint_page(painter: &egui::Painter, texture: &TextureHandle, rect: egui::Rect, p: Palette) {
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 5.0)),
        egui::CornerRadius::same(2),
        p.shadow,
    );
    painter.image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn dropped_file_paths(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|input| {
        input
            .raw
            .dropped_files
            .iter()
            .map(|file| file.path().to_path_buf())
            .collect()
    })
}

fn apply_theme(ctx: &egui::Context, theme: UiTheme, reduce_motion: bool) {
    apply_theme_palette(ctx, theme, Palette::for_theme(theme), reduce_motion);
}

fn apply_theme_palette(ctx: &egui::Context, theme: UiTheme, p: Palette, reduce_motion: bool) {
    let mut visuals = match theme {
        UiTheme::Dark => egui::Visuals::dark(),
        UiTheme::Light => egui::Visuals::light(),
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.card_soft;
    visuals.faint_bg_color = p.card_soft;
    visuals.override_text_color = Some(p.text);

    visuals.widgets.noninteractive.bg_fill = p.card_soft;
    visuals.widgets.noninteractive.weak_bg_fill = p.card_soft;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.outline);
    visuals.widgets.noninteractive.fg_stroke.color = p.muted;

    visuals.widgets.inactive.bg_fill = p.card_soft;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.inactive.fg_stroke.color = p.text;

    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.card_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, p.outline_strong);
    visuals.widgets.hovered.fg_stroke.color = p.text;

    visuals.widgets.active.bg_fill = p.accent_soft;
    visuals.widgets.active.weak_bg_fill = p.accent_soft;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke.color = p.text;

    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = egui::Stroke::new(1.0, Color32::from_rgb(252, 248, 244));
    ctx.set_visuals(visuals);

    let egui_theme = match theme {
        UiTheme::Dark => egui::Theme::Dark,
        UiTheme::Light => egui::Theme::Light,
    };
    let mut style = (*ctx.style_of(egui_theme)).clone();
    style.animation_time = if reduce_motion {
        0.0
    } else {
        motion::MODAL_OPEN
    };
    style.spacing.item_spacing = Vec2::new(10.0, 9.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(13.5));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(12.0));
    ctx.set_style_of(egui_theme, style);
}

fn collect_folder_pages(folder: &Path) -> Result<Vec<PageSource>, String> {
    let entries = fs::read_dir(folder).map_err(|e| format!("Не удалось открыть папку: {e}"))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("Ошибка чтения папки: {e}"))?;
        let path = entry.path();
        if path.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if is_image_extension(&ext) {
                paths.push(path);
            }
        }
    }
    paths.sort_by(|a, b| {
        natural_cmp(
            a.file_name().and_then(|s| s.to_str()).unwrap_or(""),
            b.file_name().and_then(|s| s.to_str()).unwrap_or(""),
        )
    });
    Ok(paths.into_iter().map(PageSource::File).collect())
}

fn collect_archive_pages(path: &Path) -> Result<Vec<PageSource>, String> {
    let file = File::open(path).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("Повреждённый или неподдерживаемый ZIP/CBZ: {e}"))?;
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|e| format!("Ошибка чтения архива: {e}"))?;
        if !entry.is_file() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|e| format!("Не удалось прочитать имя файла в архиве: {e}"))?
            .into_owned();
        let ext = Path::new(&name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if is_image_extension(&ext) {
            names.push(name);
        }
    }
    names.sort_by(|a, b| natural_cmp(a, b));
    Ok(names
        .into_iter()
        .map(|name| PageSource::ZipEntry {
            archive: path.to_path_buf(),
            name,
        })
        .collect())
}

fn start_page_workers(
    worker_count: usize,
    jobs: Receiver<PageDecodeJob>,
    results: Sender<PageDecodeResult>,
    ctx: egui::Context,
    live_request_ids: Arc<Mutex<HashSet<u64>>>,
) {
    let jobs = Arc::new(Mutex::new(jobs));
    for worker_index in 0..worker_count.max(1) {
        let jobs = Arc::clone(&jobs);
        let results = results.clone();
        let ctx = ctx.clone();
        let live_request_ids = Arc::clone(&live_request_ids);
        let _ = thread::Builder::new()
            .name(format!("kotodama-page-decoder-{worker_index}"))
            .spawn(move || {
                loop {
                    let job = match jobs.lock() {
                        Ok(receiver) => receiver.recv(),
                        Err(_) => break,
                    };
                    let Ok((generation, request_id, index, source)) = job else {
                        break;
                    };

                    let is_live = || {
                        live_request_ids
                            .lock()
                            .map(|live_ids| live_ids.contains(&request_id))
                            .unwrap_or(false)
                    };
                    if !is_live() {
                        continue;
                    }

                    // Decode and convert to egui's pixel representation on the worker,
                    // keeping expensive per-pixel conversion out of the UI frame.
                    let decoded = load_page_image(&source)
                        // Consume the decoded image: for RGBA8 sources this can move the
                        // existing pixel buffer instead of cloning it with `to_rgba8()`.
                        .map(|image| rgba_to_color_image(image.into_rgba8()));
                    if !is_live() {
                        continue;
                    }
                    if results
                        .send((generation, request_id, index, decoded))
                        .is_err()
                    {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
    }
}

fn rgba_to_color_image(rgba: image::RgbaImage) -> egui::ColorImage {
    let size = [rgba.width() as usize, rgba.height() as usize];
    let source_size = Vec2::new(rgba.width() as f32, rgba.height() as f32);
    let raw = rgba.into_raw();
    match bytemuck::try_cast_vec::<u8, Color32>(raw) {
        Ok(mut pixels) => {
            for p in &mut pixels {
                if p.a() != 255 {
                    *p = Color32::from_rgba_unmultiplied(p.r(), p.g(), p.b(), p.a());
                }
            }
            egui::ColorImage {
                size,
                pixels,
                source_size,
            }
        }
        Err((_, raw)) => egui::ColorImage::from_rgba_unmultiplied(size, &raw),
    }
}

fn fit_page_size_for(
    source: Vec2,
    mode: FitMode,
    max_width: f32,
    max_height: f32,
    zoom: f32,
) -> Vec2 {
    if source.x <= 0.0 || source.y <= 0.0 {
        return Vec2::splat(1.0);
    }
    let scale = match mode {
        FitMode::Page => (max_width / source.x).min(max_height / source.y),
        FitMode::Width => max_width / source.x,
        FitMode::Height => max_height / source.y,
    };
    source * (scale.min(1.25).max(0.01) * zoom)
}

fn layout_spread_pages(
    pages: &[(usize, TextureHandle)],
    canvas_rect: egui::Rect,
    rtl: bool,
    fit_mode: FitMode,
    zoom: f32,
    pan: Vec2,
) -> Vec<(TextureHandle, egui::Rect)> {
    if pages.is_empty() {
        return Vec::new();
    }
    let center = canvas_rect.center() + pan;
    if pages.len() == 1 {
        let texture = pages[0].1.clone();
        let size = fit_page_size_for(
            texture.size_vec2(),
            fit_mode,
            canvas_rect.width() * 0.86,
            canvas_rect.height() * 0.94,
            zoom,
        );
        return vec![(texture, egui::Rect::from_center_size(center, size))];
    }

    let ordered: Vec<TextureHandle> = if rtl {
        vec![pages[1].1.clone(), pages[0].1.clone()]
    } else {
        vec![pages[0].1.clone(), pages[1].1.clone()]
    };
    let sizes: Vec<Vec2> = ordered
        .iter()
        .map(|texture| {
            fit_page_size_for(
                texture.size_vec2(),
                fit_mode,
                canvas_rect.width() * 0.475,
                canvas_rect.height() * 0.94,
                zoom,
            )
        })
        .collect();
    let gap = (2.0 * zoom.min(1.5)).max(1.0);
    let total_width = sizes[0].x + sizes[1].x + gap;
    let left_center = egui::pos2(center.x - total_width * 0.5 + sizes[0].x * 0.5, center.y);
    let right_center = egui::pos2(center.x + total_width * 0.5 - sizes[1].x * 0.5, center.y);
    vec![
        (
            ordered[0].clone(),
            egui::Rect::from_center_size(left_center, sizes[0]),
        ),
        (
            ordered[1].clone(),
            egui::Rect::from_center_size(right_center, sizes[1]),
        ),
    ]
}

fn load_page_image(source: &PageSource) -> Result<image::DynamicImage, String> {
    let bytes = match source {
        PageSource::File(path) => {
            fs::read(path).map_err(|e| format!("Не удалось прочитать изображение: {e}"))?
        }
        PageSource::ZipEntry { archive, name } => {
            let file = File::open(archive).map_err(|e| format!("Не удалось открыть архив: {e}"))?;
            let mut zip = ZipArchive::new(file).map_err(|e| format!("Ошибка архива: {e}"))?;
            let mut entry = zip
                .by_name(name)
                .map_err(|e| format!("Страница отсутствует в архиве: {e}"))?;
            if entry.size() > 250 * 1024 * 1024 {
                return Err("Изображение больше лимита прототипа (250 МБ).".to_string());
            }
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut bytes)
                .map_err(|e| format!("Не удалось распаковать страницу: {e}"))?;
            bytes
        }
    };
    image::load_from_memory(&bytes).map_err(|e| format!("Не удалось декодировать изображение: {e}"))
}

fn mimalloc_collect() {
    unsafe extern "C" {
        fn mi_collect(force: bool);
    }
    unsafe {
        mi_collect(true);
    }
}

fn cover_cache_path(book_path: &Path) -> Option<PathBuf> {
    let key = path_key(book_path);
    let mtime = fs::metadata(book_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&key, &mut hasher);
    std::hash::Hash::hash(&mtime, &mut hasher);
    let hash = std::hash::Hasher::finish(&hasher);
    Some(
        app_data_dir()
            .join("cache")
            .join("covers")
            .join(format!("{:016x}.bin", hash)),
    )
}

fn read_cached_cover(cache_path: &Path) -> Option<egui::ColorImage> {
    let bytes = fs::read(cache_path).ok()?;
    if bytes.len() < 8 {
        return None;
    }
    let width = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let height = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let pixel_bytes = &bytes[8..];
    if pixel_bytes.len() != width * height * 4 {
        return None;
    }
    let pixels: Vec<Color32> = match bytemuck::try_cast_vec::<u8, Color32>(pixel_bytes.to_vec()) {
        Ok(casted) => casted,
        Err((_, raw)) => raw
            .chunks_exact(4)
            .map(|chunk| Color32::from_rgba_unmultiplied(chunk[0], chunk[1], chunk[2], chunk[3]))
            .collect(),
    };
    Some(egui::ColorImage::new([width, height], pixels))
}

fn write_cached_cover(cache_path: &Path, image: &egui::ColorImage) {
    if let Some(parent) = cache_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let width = (image.size[0] as u32).to_le_bytes();
    let height = (image.size[1] as u32).to_le_bytes();
    let pixel_bytes: &[u8] = bytemuck::cast_slice(&image.pixels);
    let mut file_bytes = Vec::with_capacity(8 + pixel_bytes.len());
    file_bytes.extend_from_slice(&width);
    file_bytes.extend_from_slice(&height);
    file_bytes.extend_from_slice(pixel_bytes);
    let _ = fs::write(cache_path, file_bytes);
}

fn load_cover_color_image(path: &Path) -> Result<egui::ColorImage, String> {
    let cache_file = cover_cache_path(path);
    if let Some(cache_path) = cache_file.as_ref() {
        if let Some(cached) = read_cached_cover(cache_path) {
            return Ok(cached);
        }
    }

    let first_source = if path.is_dir() {
        collect_folder_pages(path)?.into_iter().next()
    } else {
        let ext = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "cbz" || ext == "zip" {
            collect_archive_pages(path)?.into_iter().next()
        } else {
            None
        }
    };
    let source = first_source.ok_or_else(|| "Не найдена обложка или первая страница".to_owned())?;
    let decoded = load_page_image(&source)?;
    let thumbnail = decoded.thumbnail(520, 780);
    // Drop the full-resolution source before converting the small thumbnail to RGBA.
    drop(decoded);
    let color_image = rgba_to_color_image(thumbnail.into_rgba8());
    if let Some(cache_path) = cache_file.as_ref() {
        write_cached_cover(cache_path, &color_image);
    }
    mimalloc_collect();
    Ok(color_image)
}

fn page_cache_spread_bounds(current: usize, total: usize) -> (usize, usize) {
    let current = current.min(total);
    (
        current.saturating_sub(1),
        current.saturating_add(3).min(total),
    )
}

fn build_spreads(page_count: usize) -> Vec<Vec<usize>> {
    if page_count == 0 {
        return Vec::new();
    }
    if page_count < 4 {
        return (0..page_count).map(|index| vec![index]).collect();
    }

    let mut spreads = vec![vec![0], vec![1]];
    let middle_end = page_count - 2;
    let mut index = 2;
    while index < middle_end {
        if index + 1 < middle_end {
            spreads.push(vec![index, index + 1]);
            index += 2;
        } else {
            spreads.push(vec![index]);
            index += 1;
        }
    }
    spreads.push(vec![page_count - 2]);
    spreads.push(vec![page_count - 1]);
    spreads
}

fn is_image_extension(ext: &str) -> bool {
    matches!(
        ext,
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff"
    )
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ia, mut ib) = (0usize, 0usize);
    let (ba, bb) = (a.as_bytes(), b.as_bytes());
    while ia < ba.len() && ib < bb.len() {
        if ba[ia].is_ascii_digit() && bb[ib].is_ascii_digit() {
            let (sa, sb) = (ia, ib);
            while ia < ba.len() && ba[ia].is_ascii_digit() {
                ia += 1;
            }
            while ib < bb.len() && bb[ib].is_ascii_digit() {
                ib += 1;
            }
            let na = a[sa..ia].trim_start_matches('0');
            let nb = b[sb..ib].trim_start_matches('0');
            let na = if na.is_empty() { "0" } else { na };
            let nb = if nb.is_empty() { "0" } else { nb };
            let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let ca = a[ia..].chars().next().unwrap();
            let cb = b[ib..].chars().next().unwrap();
            let order = ca.to_lowercase().cmp(cb.to_lowercase());
            if order != Ordering::Equal {
                return order;
            }
            ia += ca.len_utf8();
            ib += cb.len_utf8();
        }
    }
    (ba.len() - ia).cmp(&(bb.len() - ib))
}

fn load_progress_db() -> ProgressDb {
    fs::read(progress_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_progress_db(db: &ProgressDb) -> Result<(), String> {
    let path = progress_file();
    let parent = path
        .parent()
        .ok_or_else(|| "Не удалось определить каталог данных".to_string())?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(db).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn app_data_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
            .join("Library/Application Support")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
            .unwrap_or_else(env::temp_dir)
    };
    base.join("Kotodama")
}

fn progress_file() -> PathBuf {
    app_data_dir().join("progress.json")
}

fn preferences_file() -> PathBuf {
    app_data_dir().join("preferences.json")
}

fn load_preferences() -> UiPreferences {
    fs::read(preferences_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_preferences(preferences: &UiPreferences) -> Result<(), String> {
    fs::create_dir_all(app_data_dir()).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(preferences).map_err(|error| error.to_string())?;
    fs::write(preferences_file(), bytes).map_err(|error| error.to_string())
}

fn path_key(path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .into_owned()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(feature = "glow-renderer")]
fn preferred_renderer() -> eframe::Renderer {
    eframe::Renderer::Glow
}

#[cfg(not(feature = "glow-renderer"))]
fn preferred_renderer() -> eframe::Renderer {
    eframe::Renderer::Wgpu
}

#[cfg(not(feature = "glow-renderer"))]
fn native_wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = eframe::egui_wgpu::wgpu::Backends::DX12;
    setup.power_preference = eframe::egui_wgpu::wgpu::PowerPreference::LowPower;
    setup.device_descriptor =
        std::sync::Arc::new(|_adapter| eframe::egui_wgpu::wgpu::DeviceDescriptor {
            label: Some("kotodama wgpu device"),
            required_features: eframe::egui_wgpu::wgpu::Features::default(),
            required_limits: eframe::egui_wgpu::wgpu::Limits {
                max_texture_dimension_2d: 8192,
                ..eframe::egui_wgpu::wgpu::Limits::downlevel_defaults()
            },
            memory_hints: eframe::egui_wgpu::wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        });
    eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(setup),
        surface: eframe::egui_wgpu::SurfaceConfig {
            present_mode: eframe::egui_wgpu::wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: Some(1),
        },
        ..Default::default()
    }
}

#[cfg(feature = "glow-renderer")]
fn native_wgpu_options() -> eframe::egui_wgpu::WgpuConfiguration {
    Default::default()
}

fn main() -> eframe::Result {
    let launch_path = env::args_os().nth(1).map(PathBuf::from);
    let options = eframe::NativeOptions {
        renderer: preferred_renderer(),
        wgpu_options: native_wgpu_options(),
        system_font_fallback: false,
        viewport: egui::ViewportBuilder::default()
            .with_title("KOTODAMA — Manga Reader")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1040.0, 700.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "KOTODAMA — Manga Reader",
        options,
        Box::new(move |cc| Ok(Box::new(KotodamaApp::new(cc, launch_path)))),
    )
}

#[cfg(test)]
mod tests {
    use super::{build_spreads, page_cache_spread_bounds};

    #[test]
    fn page_cache_keeps_one_spread_back_and_two_ahead() {
        assert_eq!(page_cache_spread_bounds(0, 10), (0, 3));
        assert_eq!(page_cache_spread_bounds(5, 10), (4, 8));
        assert_eq!(page_cache_spread_bounds(9, 10), (8, 10));
        assert_eq!(page_cache_spread_bounds(0, 0), (0, 0));
    }

    #[test]
    fn ten_pages_follow_requested_cover_and_back_cover_layout() {
        assert_eq!(
            build_spreads(10),
            vec![
                vec![0],
                vec![1],
                vec![2, 3],
                vec![4, 5],
                vec![6, 7],
                vec![8],
                vec![9]
            ]
        );
    }

    #[test]
    fn short_books_do_not_duplicate_pages() {
        assert_eq!(build_spreads(3), vec![vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn every_page_appears_exactly_once() {
        for count in 0..80 {
            let spreads = build_spreads(count);
            let flattened: Vec<usize> = spreads.into_iter().flatten().collect();
            assert_eq!(flattened, (0..count).collect::<Vec<_>>());
        }
    }

    #[test]
    fn old_progress_entries_default_to_reading_status() {
        let entry: super::ProgressEntry =
            serde_json::from_str(r#"{"page_index": 7, "updated_at": 1234}"#)
                .expect("legacy progress entry should still load");
        assert_eq!(entry.page_index, 7);
        assert_eq!(entry.total_pages, 0);
        assert_eq!(entry.status, super::BookStatus::Reading);
    }

    #[test]
    fn picked_up_filter_is_labeled_as_recent_view() {
        use super::{LibraryFilter, UiLanguage};
        assert_eq!(
            LibraryFilter::PickedUp.label(UiLanguage::Russian),
            "Недавние"
        );
        assert_eq!(LibraryFilter::PickedUp.label(UiLanguage::English), "Recent");
    }

    #[test]
    fn title_count_uses_russian_plural_forms() {
        use super::UiLanguage;
        assert_eq!(super::title_count_label(1, UiLanguage::Russian), "1 тайтл");
        assert_eq!(super::title_count_label(2, UiLanguage::Russian), "2 тайтла");
        assert_eq!(
            super::title_count_label(5, UiLanguage::Russian),
            "5 тайтлов"
        );
        assert_eq!(
            super::title_count_label(12, UiLanguage::Russian),
            "12 тайтлов"
        );
        assert_eq!(
            super::title_count_label(21, UiLanguage::Russian),
            "21 тайтл"
        );
    }

    #[test]
    fn title_count_uses_english_plural_forms() {
        use super::UiLanguage;
        assert_eq!(super::title_count_label(1, UiLanguage::English), "1 title");
        assert_eq!(super::title_count_label(2, UiLanguage::English), "2 titles");
    }
}
