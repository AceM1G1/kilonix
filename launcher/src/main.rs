#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod backup;
mod cleanup;
mod hw;
mod migrate;
mod optimizer;
mod scanner;
mod settings;
mod ui;
mod update;
mod updater;

use iced::widget::image::Handle;
use iced::widget::{
    button, checkbox, column, container, horizontal_space, progress_bar, row, scrollable, text,
    text_input, toggler,
};
use iced::{Background, Border, Color, Element, Length, Size, Task, Theme};
use optimizer::ProcGroup;
use scanner::{Art, Game, LaunchTarget, Source};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, System};

const COLS: usize = 4;
const HISTORY: usize = 60;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const DISCORD_URL: &str = "https://discord.gg/EZMhgv5Bys";
const REPO_URL: &str = "https://github.com/AceM1G1/kilonix";
const MIN_SIZES: [(u64, &str); 5] = [
    (100 * 1024, "100 KB"),
    (1024 * 1024, "1 MB"),
    (10 * 1024 * 1024, "10 MB"),
    (100 * 1024 * 1024, "100 MB"),
    (1024 * 1024 * 1024, "1 GB"),
];
const LOGO: &[u8] = include_bytes!("../assets/logo.png");

fn main() -> iced::Result {
    migrate::run();
    let icon = iced::window::icon::from_file_data(LOGO, None).ok();
    iced::application("Kilonix", App::update, App::view)
        .theme(App::theme)
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: Size::new(1280.0, 760.0),
            icon,
            ..Default::default()
        })
        .run_with(|| {
            (
                App::new(),
                Task::batch(vec![
                    Task::perform(async { scanner::scan_all() }, Message::Scanned),
                    Task::perform(async { hw::gpu_names() }, Message::GpuName),
                    Task::perform(async { cleanup::refresh_installed() }, Message::GoneLoaded),
                    Task::done(Message::SchedTick),
                ]),
            )
        })
}

enum UpdateState {
    Idle,
    Checking,
    Done(update::UpdateInfo),
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Page {
    Library,
    Performance,
    Cleanup,
    About,
}

struct App {
    page: Page,
    procs: Vec<ProcGroup>,
    selected_procs: HashSet<String>,
    games: Vec<Game>,
    selected: Option<usize>,
    zen: bool,
    scanning: bool,
    status: String,
    settings: settings::Settings,
    logo: Handle,
    sys: System,
    cpu_hist: VecDeque<f32>,
    ram_hist: VecDeque<f32>,
    gpu_hist: VecDeque<f32>,
    gpu: Option<hw::GpuInfo>,
    gpu_name: String,
    cpu_temp: Option<f32>,
    disks: Vec<hw::DiskRow>,
    game_settings: HashMap<String, settings::GameSettings>,
    dups: Vec<cleanup::CleanItem>,
    leftovers: Vec<cleanup::CleanItem>,
    clean_sel: HashSet<PathBuf>,
    pending: Option<Vec<(PathBuf, u64)>>,
    scanning_dups: bool,
    scanning_left: bool,
    gone: Vec<String>,
    left_query: String,
    manual: Vec<cleanup::CleanItem>,
    scanning_manual: bool,
    min_idx: usize,
    dup_tab: u8,
    show_singles: bool,
    pending_all: usize,
    last_removed: usize,
    show_protected: bool,
    skip_programs: bool,
    specs: Option<hw::Specs>,
    specs_loading: bool,
    update: UpdateState,
    update_checked_at: String,
    time_text: String,
    last_auto_try: Option<Instant>,
    show_join: bool,
    open_settings: bool,
    open_backups: bool,
    show_full_specs: bool,
    installing: bool,
    install_error: String,
}

#[derive(Debug, Clone)]
enum Message {
    Rescan,
    Scanned(Vec<Game>),
    ZenToggled(bool),
    CloseOnPlayToggled(bool),
    Select(usize),
    Play(usize),
    AddManual,
    Tick,
    ProcTick,
    Page(Page),
    ToggleProc(String, bool),
    CloseSelected,
    ForceSelected,
    EfficiencySelected,
    RestoreSelected,
    ActionDone(String),
    Status(String),
    Hw(hw::Snapshot),
    GpuName(String),
    ArgsChanged(String),
    CycleClose,
    SaveProfile,
    ClearProfile,
    ProfileCloseToggled(bool),
    PickSaveFolder,
    BackupNow,
    OpenBackups,
    ScanDups,
    DupsFound(Vec<cleanup::CleanItem>),
    ScanLeft,
    LeftFound(Vec<cleanup::CleanItem>),
    QueryChanged(String),
    GoneLoaded(Vec<String>),
    ClearGone,
    ToggleClean(PathBuf, bool),
    SelectExtras,
    ClearSel,
    OpenLoc(PathBuf),
    AskRecycle,
    CancelRecycle,
    ConfirmRecycle,
    RecycleDone(String),
    PickScanFolder,
    PickScanFile,
    CancelScan,
    ManualFound(Vec<cleanup::CleanItem>),
    ScanTick,
    MinSizeCycle,
    DupTab(u8),
    ToggleSingles(bool),
    RestoreLast,
    RestoreDone(String),
    ToggleProtected(bool),
    ToggleSkipPrograms(bool),
    RestoreAll,
    SpecsLoaded(hw::Specs),
    OpenUrl(String),
    OpenDataFolder,
    CheckUpdates,
    UpdateChecked(Result<update::UpdateInfo, String>, bool),
    AutoCheckToggled(bool),
    CheckTimeChanged(String),
    SchedTick,
    ShowJoin(bool),
    ToggleSettings,
    ToggleBackups,
    ToggleFullSpecs(bool),
    InstallUpdate,
    InstallDone(Result<(), String>),
    PlayClientOnly(usize),
    BackupOnPlayToggled(bool),
}

impl App {
    fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_cpu_usage();
        let st = settings::load();
        Self {
            page: Page::Library,
            procs: Vec::new(),
            selected_procs: HashSet::new(),
            sys,
            cpu_hist: VecDeque::new(),
            ram_hist: VecDeque::new(),
            gpu_hist: VecDeque::new(),
            gpu: None,
            gpu_name: String::new(),
            cpu_temp: None,
            disks: Vec::new(),
            game_settings: settings::load_games(),
            dups: Vec::new(),
            leftovers: Vec::new(),
            clean_sel: HashSet::new(),
            pending: None,
            scanning_dups: false,
            scanning_left: false,
            gone: Vec::new(),
            left_query: String::new(),
            manual: Vec::new(),
            scanning_manual: false,
            min_idx: 2,
            dup_tab: 0,
            show_singles: false,
            pending_all: 0,
            last_removed: cleanup::last_batch_count(),
            show_protected: false,
            skip_programs: true,
            specs: None,
            specs_loading: false,
            games: Vec::new(),
            selected: None,
            zen: false,
            scanning: true,
            status: String::new(),
            settings: st.clone(),
            time_text: st.check_time.clone(),
            update: UpdateState::Idle,
            update_checked_at: String::new(),
            last_auto_try: None,
            show_join: false,
            open_settings: false,
            open_backups: false,
            show_full_specs: false,
            installing: false,
            install_error: String::new(),
            logo: Handle::from_bytes(LOGO.to_vec()),
        }
    }

    fn start_check(&mut self, auto: bool) -> Task<Message> {
        self.update = UpdateState::Checking;
        Task::perform(
            async { update::check(REPO_URL, VERSION) },
            move |r| Message::UpdateChecked(r, auto),
        )
    }

    fn start_manual_scan(&mut self, root: PathBuf, target: Option<PathBuf>) -> Task<Message> {
        cleanup::reset_progress();
        self.scanning_manual = true;
        self.dup_tab = 1;
        self.manual.clear();
        let min = MIN_SIZES[self.min_idx].0;
        let skip = self.skip_programs;
        Task::perform(
            async move { cleanup::scan_folder(&root, target.as_deref(), min, skip) },
            Message::ManualFound,
        )
    }

    fn do_play(&mut self, i: usize, client_only: bool) -> Task<Message> {
        if client_only && !matches!(self.games.get(i).map(|g| &g.source), Some(Source::Steam)) {
            self.status = "Run Main Client Only is only available for Steam games.".to_string();
            return Task::none();
        }

                if let Some(g) = self.games.get(i).cloned() {
                    let id = g.id();
                    let gs = self.game_settings.get(&id).cloned().unwrap_or_default();
                    let mut notes: Vec<String> = Vec::new();

                    if gs.backup_on_play {
                        if let Some(p) = &gs.save_path {
                            match backup::backup_game(p, &g.name, &id, "auto") {
                                Ok(_) => notes.push("saves backed up".to_string()),
                                Err(e) => notes.push(format!("backup skipped: {e}")),
                            }
                        }
                    }
                    if !gs.profile_apps.is_empty() {
                        optimizer::refresh(&mut self.sys);
                        let pids = optimizer::pids_for_keys(&self.sys, &gs.profile_apps);
                        if !gs.profile_close {
                            settings::eff_add(&gs.profile_apps);
                        }
                        notes.push(if gs.profile_close {
                            optimizer::close_graceful(&pids)
                        } else {
                            optimizer::set_efficiency(&pids, true)
                        });
                    }

                    let result = match &g.target {
                        LaunchTarget::SteamUri(uri) => {
                            if client_only {
                                match (scanner::steam_exe(), &g.app_id) {
                                    (Some(exe), Some(id)) => {
                                        let mut c = Command::new(exe);
                                        c.args([
                                            "-silent",
                                            "-no-browser",
                                            "-nofriendsui",
                                            "-nochatui",
                                            "-applaunch",
                                            id.as_str(),
                                        ]);
                                        c.args(split_args(&gs.launch_args));
                                        hide_window(&mut c);
                                        c.spawn()
                                    }
                                    _ => Err(std::io::Error::new(
                                        std::io::ErrorKind::NotFound,
                                        "Steam was not found in a standard location",
                                    )),
                                }
                            } else {
                                let uri = steam_uri(uri, &gs.launch_args);
                                let mut c = Command::new("cmd");
                                c.args(["/C", "start", "", uri.as_str()]);
                                hide_window(&mut c);
                                c.spawn()
                            }
                        }
                        LaunchTarget::Exe { path } => {
                            let mut c = Command::new(path);
                            c.args(split_args(&gs.launch_args));
                            if let Some(dir) = path.parent() {
                                c.current_dir(dir);
                            }
                            c.spawn()
                        }
                    };
                    let close = match gs.close_mode {
                        1 => true,
                        2 => false,
                        _ => self.settings.close_on_play,
                    };
                    match result {
                        Ok(_) => {
                            if close {
                                return iced::exit();
                            }
                            notes.insert(
                                0,
                                format!(
                                    "Launched {}{}",
                                    g.name,
                                    if client_only { " (Steam client only)" } else { "" }
                                ),
                            );
                            self.status = notes.join(" | ");
                        }
                        Err(e) => self.status = format!("Could not launch {}: {e}", g.name),
                    }
                }
            
        Task::none()
    }

    fn hw_task(&self) -> Task<Message> {
        Task::perform(async { hw::snapshot() }, Message::Hw)
    }

    fn sel_game(&self) -> Option<(String, String, settings::GameSettings)> {
        let g = self.games.get(self.selected?)?;
        let id = g.id();
        let gs = self.game_settings.get(&id).cloned().unwrap_or_default();
        Some((g.name.clone(), id, gs))
    }

    fn edit_game<F: FnOnce(&mut settings::GameSettings)>(&mut self, f: F) {
        let id = match self.selected.and_then(|i| self.games.get(i)) {
            Some(g) => g.id(),
            None => return,
        };
        let entry = self.game_settings.entry(id).or_default();
        f(entry);
        settings::save_games(&self.game_settings);
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        // Zen mode: nothing runs in the background at all.
        if self.zen {
            return iced::Subscription::none();
        }
        let mut subs = Vec::new();
        if self.page == Page::Performance {
            subs.push(iced::time::every(Duration::from_secs(1)).map(|_| Message::Tick));
            subs.push(iced::time::every(Duration::from_secs(3)).map(|_| Message::ProcTick));
        }
        if self.scanning_manual || self.installing {
            subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Message::ScanTick));
        }
        if self.settings.auto_check {
            subs.push(iced::time::every(Duration::from_secs(60)).map(|_| Message::SchedTick));
        }
        iced::Subscription::batch(subs)
    }

    fn refresh_procs(&mut self) {
        optimizer::refresh(&mut self.sys);
        self.procs = optimizer::collect_groups(&self.sys);
    }

    fn selected_pids(&self) -> Vec<u32> {
        self.procs
            .iter()
            .filter(|g| !g.protected && self.selected_procs.contains(&g.key))
            .flat_map(|g| g.pids.iter().copied())
            .collect()
    }

    fn theme(&self) -> Theme {
        Theme::custom(
            "Obsidian".to_string(),
            iced::theme::Palette {
                background: Color::from_rgb8(0x0D, 0x0F, 0x12),
                text: Color::from_rgb8(0xE6, 0xE8, 0xEB),
                primary: Color::from_rgb8(0x00, 0xE5, 0xFF),
                success: Color::from_rgb8(0xFF, 0xB3, 0x00),
                danger: Color::from_rgb8(0xFF, 0x52, 0x52),
            },
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Rescan => {
                self.scanning = true;
                return Task::perform(async { scanner::scan_all() }, Message::Scanned);
            }
            Message::Scanned(games) => {
                self.status = format!("{} games found", games.len());
                self.games = games;
                self.scanning = false;
                self.selected = None;
            }
            Message::ZenToggled(z) => {
                self.zen = z;
                if z {
                    // Stop everything and free what only the monitoring tabs use.
                    self.page = Page::Library;
                    hw::stop_gpu_monitor();
                    if self.scanning_manual {
                        cleanup::cancel();
                    }
                    self.sys = System::new();
                    self.procs.clear();
                    self.selected_procs.clear();
                    self.cpu_hist.clear();
                    self.ram_hist.clear();
                    self.gpu_hist.clear();
                    self.gpu = None;
                    self.cpu_temp = None;
                    self.disks.clear();
                    self.specs = None;
                    self.specs_loading = false;
                } else {
                    return Task::done(Message::SchedTick);
                }
            }
            Message::Page(p) => {
                self.page = p;
                if p == Page::Performance {
                    self.refresh_procs();
                    let mut tasks = vec![self.hw_task()];
                    if self.specs.is_none() && !self.specs_loading {
                        self.specs_loading = true;
                        tasks.push(Task::perform(async { hw::load_specs() }, Message::SpecsLoaded));
                    }
                    return Task::batch(tasks);
                }
                hw::stop_gpu_monitor();
            }
            Message::ProcTick => {
                self.refresh_procs();
                return self.hw_task();
            }
            Message::Hw(s) => {
                if self.zen {
                    hw::stop_gpu_monitor();
                    return Task::none();
                }
                self.cpu_temp = s.cpu_temp;
                self.disks = s.disks;
                if let Some(g) = s.gpu {
                    push_sample(&mut self.gpu_hist, g.util);
                    self.gpu = Some(g);
                }
            }
            Message::GpuName(n) => self.gpu_name = n,
            Message::Status(s) => self.status = s,
            Message::ArgsChanged(s) => self.edit_game(|g| g.launch_args = s),
            Message::CycleClose => self.edit_game(|g| g.close_mode = (g.close_mode + 1) % 3),
            Message::ClearProfile => self.edit_game(|g| g.profile_apps.clear()),
            Message::ProfileCloseToggled(v) => self.edit_game(|g| g.profile_close = v),
            Message::BackupOnPlayToggled(v) => self.edit_game(|g| g.backup_on_play = v),
            Message::SaveProfile => {
                let mut keys: Vec<String> = self.selected_procs.iter().cloned().collect();
                keys.sort();
                if keys.is_empty() {
                    self.status = "Select apps in the PC Performance tab first, then save them here.".to_string();
                } else {
                    let n = keys.len();
                    self.edit_game(move |g| g.profile_apps = keys);
                    self.status = format!("Saved {n} app(s) to this game's profile.");
                }
            }
            Message::PickSaveFolder => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.edit_game(|g| g.save_path = Some(p));
                }
            }
            Message::BackupNow => {
                if let Some((name, id, gs)) = self.sel_game() {
                    if let Some(p) = gs.save_path {
                        return Task::perform(
                            async move {
                                match backup::backup_game(&p, &name, &id, "manual") {
                                    Ok(s) => s,
                                    Err(e) => format!("Backup failed: {e}"),
                                }
                            },
                            Message::Status,
                        );
                    }
                }
            }
            Message::OpenBackups => {
                if let Some((name, id, _)) = self.sel_game() {
                    match backup::existing_root(&name, &id) {
                        Some(p) => open_folder(p.as_ref()),

                        None => self.status = "No backups yet for this game.".to_string(),
                    }
                }
            }
            Message::ScanDups => {
                self.scanning_dups = true;
                return Task::perform(async { cleanup::find_duplicates() }, Message::DupsFound);
            }
            Message::DupsFound(v) => {
                self.status = format!("Found {} redistributable installer file(s).", v.len());
                self.dups = v;
                self.scanning_dups = false;
            }
            Message::ScanLeft => {
                self.scanning_left = true;
                let gone = self.gone.clone();
                let q = self.left_query.clone();
                return Task::perform(
                    async move { cleanup::find_leftovers(&gone, &q) },
                    Message::LeftFound,
                );
            }
            Message::LeftFound(v) => {
                self.status = format!("Found {} possible leftover item(s). Nothing was changed.", v.len());
                self.leftovers = v;
                self.scanning_left = false;
            }
            Message::QueryChanged(s) => self.left_query = s,
            Message::GoneLoaded(v) => self.gone = v,
            Message::ClearGone => {
                cleanup::clear_gone();
                self.gone.clear();
            }
            Message::ToggleClean(p, on) => {
                if on {
                    self.clean_sel.insert(p);
                } else {
                    self.clean_sel.remove(&p);
                }
            }
            Message::SelectExtras => {
                // Keep the first copy of every identical group, select the rest.
                // Items with a warning (program files, Steam's own folder) are never auto-selected.
                let src = if self.dup_tab == 0 { &self.dups } else { &self.manual };
                let mut seen: HashSet<u64> = HashSet::new();
                for it in src {
                    if it.copies > 1 && !seen.insert(it.group) && it.warning.is_none() {
                        self.clean_sel.insert(it.path.clone());
                    }
                }
            }
            Message::ClearSel => self.clean_sel.clear(),
            Message::OpenLoc(p) => reveal(&p),
            Message::AskRecycle => {
                let all: Vec<&cleanup::CleanItem> = self
                    .dups
                    .iter()
                    .chain(self.manual.iter())
                    .chain(self.leftovers.iter())
                    .collect();
                let items: Vec<(PathBuf, u64)> = all
                    .iter()
                    .filter(|i| self.clean_sel.contains(&i.path))
                    .map(|i| (i.path.clone(), i.size))
                    .collect();
                // Count identical-file groups where EVERY copy is selected.
                let mut total: HashMap<u64, usize> = HashMap::new();
                let mut chosen: HashMap<u64, usize> = HashMap::new();
                for it in &all {
                    if it.group != 0 && it.copies > 1 {
                        *total.entry(it.group).or_default() += 1;
                        if self.clean_sel.contains(&it.path) {
                            *chosen.entry(it.group).or_default() += 1;
                        }
                    }
                }
                self.pending_all = chosen
                    .iter()
                    .filter(|(g, c)| total.get(*g) == Some(*c))
                    .count();
                if items.is_empty() {
                    self.status = "Nothing selected.".to_string();
                } else {
                    self.pending = Some(items);
                }
            }
            Message::CancelRecycle => self.pending = None,
            Message::ConfirmRecycle => {
                if let Some(items) = self.pending.take() {
                    let paths: Vec<PathBuf> = items.into_iter().map(|(p, _)| p).collect();
                    return Task::perform(
                        async move { cleanup::recycle(&paths) },
                        Message::RecycleDone,
                    );
                }
            }
            Message::RecycleDone(s) => {
                self.status = s;
                self.clean_sel.clear();
                self.dups.retain(|i| i.path.exists());
                self.manual.retain(|i| i.path.exists());
                self.leftovers.retain(|i| i.path.exists());
                self.last_removed = cleanup::last_batch_count();
            }
            Message::PickScanFolder => {
                if let Some(root) = rfd::FileDialog::new()
                    .set_title("Choose a folder or drive to scan")
                    .pick_folder()
                {
                    return self.start_manual_scan(root, None);
                }
            }
            Message::PickScanFile => {
                if let Some(file) = rfd::FileDialog::new()
                    .set_title("Choose the file you want to find copies of")
                    .pick_file()
                {
                    if let Some(root) = rfd::FileDialog::new()
                        .set_title("Now choose the folder or drive to search in")
                        .pick_folder()
                    {
                        return self.start_manual_scan(root, Some(file));
                    }
                }
            }
            Message::CancelScan => cleanup::cancel(),
            Message::ManualFound(v) => {
                self.scanning_manual = false;
                if cleanup::cancelled() {
                    self.status = "Scan cancelled.".to_string();
                    self.manual.clear();
                } else {
                    self.status = format!("Found {} files that have identical copies. Nothing was changed.", v.len());
                    self.manual = v;
                }
            }
            Message::ScanTick => {}
            Message::MinSizeCycle => self.min_idx = (self.min_idx + 1) % MIN_SIZES.len(),
            Message::DupTab(n) => self.dup_tab = n,
            Message::ToggleSingles(v) => self.show_singles = v,
            Message::RestoreLast => {
                return Task::perform(async { cleanup::restore_last() }, Message::RestoreDone);
            }
            Message::RestoreDone(s) => {
                self.status = s;
                self.last_removed = cleanup::last_batch_count();
            }
            Message::ToggleProtected(v) => self.show_protected = v,
            Message::ToggleSkipPrograms(v) => self.skip_programs = v,
            Message::SpecsLoaded(s) => {
                if !self.zen {
                    self.specs = Some(s);
                }
                self.specs_loading = false;
            }
            Message::RestoreAll => {
                let keys = settings::load_eff();
                if keys.is_empty() {
                    self.status = "No Efficiency-mode changes to undo.".to_string();
                } else {
                    optimizer::refresh(&mut self.sys);
                    let pids = optimizer::pids_for_keys(&self.sys, &keys);
                    settings::eff_clear();
                    return Task::perform(
                        async move { optimizer::set_efficiency(&pids, false) },
                        Message::ActionDone,
                    );
                }
            }
            Message::ShowJoin(v) => self.show_join = v,
            Message::CheckUpdates => {
                if !matches!(self.update, UpdateState::Checking) {
                    return self.start_check(false);
                }
            }
            Message::UpdateChecked(res, _auto) => match res {
                Ok(info) => {
                    let (today, now) = update::now_local();
                    self.update_checked_at = format!("{:02}:{:02}", now / 60, now % 60);
                    self.settings.last_check_date = today;
                    settings::save(&self.settings);
                    if info.newer {
                        self.status = format!("Update available: {}", info.latest);
                    }
                    self.update = UpdateState::Done(info);
                }
                Err(e) => self.update = UpdateState::Failed(e),
            },
            Message::AutoCheckToggled(v) => {
                self.settings.auto_check = v;
                settings::save(&self.settings);
            }
            Message::CheckTimeChanged(s) => {
                self.time_text = s.clone();
                if s.len() == 5 && update::parse_time(&s).is_some() {
                    self.settings.check_time = s;
                    settings::save(&self.settings);
                }
            }
            Message::SchedTick => {
                if self.settings.auto_check && !matches!(self.update, UpdateState::Checking) {
                    if let Some(sched) = update::parse_time(&self.settings.check_time) {
                        let (today, now) = update::now_local();
                        let due = now >= sched && self.settings.last_check_date != today;
                        let cooled = self
                            .last_auto_try
                            .map_or(true, |t| t.elapsed() > Duration::from_secs(1800));
                        if due && cooled {
                            self.last_auto_try = Some(Instant::now());
                            return self.start_check(true);
                        }
                    }
                }
            }
            Message::ToggleSettings => self.open_settings = !self.open_settings,
            Message::ToggleBackups => self.open_backups = !self.open_backups,
            Message::ToggleFullSpecs(v) => self.show_full_specs = v,
            Message::InstallUpdate => {
                if let UpdateState::Done(info) = &self.update {
                    if info.newer && !self.installing {
                        self.installing = true;
                        self.install_error.clear();
                        let info = info.clone();
                        return Task::perform(
                            async move { updater::install(&info, REPO_URL, VERSION) },
                            Message::InstallDone,
                        );
                    }
                }
            }
            Message::InstallDone(res) => {
                self.installing = false;
                match res {
                    Ok(()) => match std::env::current_exe().and_then(|exe| Command::new(exe).spawn()) {
                        Ok(_) => return iced::exit(),
                        Err(_) => {
                            self.install_error = "Updated, but Kilonix could not restart itself. Please open it again.".to_string();
                        }
                    },
                    Err(e) => self.install_error = e,
                }
            }
            Message::OpenUrl(u) => {
                if u.contains("YOUR-GITHUB-USERNAME") {
                    self.status = "The GitHub link is not set yet (REPO_URL in main.rs).".to_string();
                } else {
                    open_url(&u);
                }
            }
            Message::OpenDataFolder => match dirs::config_dir().map(|d| d.join("Kilonix")) {
                Some(d) if d.is_dir() => open_folder(&d),
                _ => self.status = "No data folder yet.".to_string(),
            },
            Message::ToggleProc(key, on) => {
                if on {
                    self.selected_procs.insert(key);
                } else {
                    self.selected_procs.remove(&key);
                }
            }
            Message::CloseSelected => {
                let pids = self.selected_pids();
                return Task::perform(async move { optimizer::close_graceful(&pids) }, Message::ActionDone);
            }
            Message::ForceSelected => {
                let pids = self.selected_pids();
                return Task::perform(async move { optimizer::force_close(&pids) }, Message::ActionDone);
            }
            Message::EfficiencySelected => {
                let pids = self.selected_pids();
                let keys: Vec<String> = self.selected_procs.iter().cloned().collect();
                settings::eff_add(&keys);
                return Task::perform(async move { optimizer::set_efficiency(&pids, true) }, Message::ActionDone);
            }
            Message::RestoreSelected => {
                let pids = self.selected_pids();
                let keys: Vec<String> = self.selected_procs.iter().cloned().collect();
                settings::eff_remove(&keys);
                return Task::perform(async move { optimizer::set_efficiency(&pids, false) }, Message::ActionDone);
            }
            Message::ActionDone(s) => {
                self.status = s;
                self.selected_procs.clear();
                self.refresh_procs();
            }
            Message::CloseOnPlayToggled(v) => {
                self.settings.close_on_play = v;
                settings::save(&self.settings);
            }
            Message::Select(i) => {
                if self.zen {
                    // Zen is a pure launcher: one click starts the game.
                    return self.do_play(i, false);
                }
                self.selected = Some(i);
            }
            Message::Tick => {
                self.sys.refresh_cpu_specifics(CpuRefreshKind::new().with_cpu_usage().with_frequency());
                self.sys.refresh_memory();
                push_sample(&mut self.cpu_hist, self.sys.global_cpu_usage());
                let ram = self.sys.used_memory() as f32 / self.sys.total_memory().max(1) as f32 * 100.0;
                push_sample(&mut self.ram_hist, ram);
            }
            Message::AddManual => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Program", &["exe"])
                    .pick_file()
                {
                    scanner::add_manual(p);
                    return Task::done(Message::Rescan);
                }
            }
            Message::Play(i) => return self.do_play(i, false),
            Message::PlayClientOnly(i) => return self.do_play(i, true),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let mut header = row![
            iced::widget::image(self.logo.clone())
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0)),
            text("KILONIX").size(22),
            container(text("BETA").size(11))
                .padding([2, 8])
                .style(ui::pill(Color::from_rgb8(0x8A, 0x5A, 0x00))),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center);

        if !self.zen {
            let nav = |label: &'static str, p: Page| {
                button(text(label).size(14))
                    .padding([8, 16])
                    .on_press(Message::Page(p))
                    .style(ui::tab_btn(self.page == p))
            };
            header = header
                .push(nav("Library", Page::Library))
                .push(nav("PC Performance", Page::Performance))
                .push(nav("Cleanup", Page::Cleanup))
                .push(nav("About", Page::About));
        }
        if let UpdateState::Done(info) = &self.update {
            if info.newer {
                header = header.push(
                    button(text("Update available").size(12))
                        .padding([6, 12])
                        .on_press(Message::Page(Page::About))
                        .style(ui::primary_btn),
                );
            }
        }
        header = header.push(horizontal_space());
        if !self.zen {
            header = header.push(
                button(text("Join Founding Tester").size(12))
                    .padding([6, 12])
                    .on_press(Message::ShowJoin(true))
                    .style(ui::amber_btn),
            );
        }
        header = header.push(
            toggler(self.settings.close_on_play)
                .label("Close on play")
                .on_toggle(Message::CloseOnPlayToggled),
        );
        if !self.zen && self.page == Page::Library {
            header = header
                .push(button("+ Add game").on_press(Message::AddManual).style(ui::ghost_btn))
                .push(button("Rescan").on_press(Message::Rescan).style(ui::ghost_btn));
        }
        header = header.push(iced::widget::tooltip(
            toggler(self.zen)
                .label("Zen mode")
                .on_toggle(Message::ZenToggled),
            container(
                text("Zen mode shows only your games and stops all monitoring, scans and background update checks, to use as little CPU and RAM as possible. Click a game to launch it.")
                    .size(12),
            )
            .padding(10)
            .width(Length::Fixed(300.0))
            .style(ui::panel),
            iced::widget::tooltip::Position::Bottom,
        ));

        let body: Element<Message> = match self.page {
            Page::Library => self.view_library(),
            Page::Performance => self.view_performance(),
            Page::Cleanup => self.view_cleanup(),
            Page::About => self.view_about(),
        };

        let mut page = column![header, container(body).height(Length::Fill)].spacing(16);
        if !self.zen || self.status.starts_with("Could not launch") {
            page = page.push(text(&self.status).size(13));
        }
        let base: Element<Message> = container(page).padding(20).into();
        if !self.show_join {
            return base;
        }

        let panel = container(
            column![
                text("Join the Founding Testers").size(22).color(ui::amber()),
                text("To join the beta test you must join our Discord and submit your user ID.")
                    .size(15),
                text("User IDs arrive with the upcoming profile update. If you are downloading before then, just join the Discord and tell us you want to be a Founding Tester. We will assign your tier when profiles launch.")
                    .size(12)
                    .color(ui::dim()),
                row![
                    button(text("Join Discord").size(14))
                        .padding([10, 20])
                        .on_press(Message::OpenUrl(DISCORD_URL.to_string()))
                        .style(ui::primary_btn),
                    button(text("Close").size(14))
                        .padding([10, 20])
                        .on_press(Message::ShowJoin(false))
                        .style(ui::ghost_btn),
                ]
                .spacing(10),
            ]
            .spacing(14),
        )
        .padding(24)
        .width(Length::Fixed(480.0))
        .style(ui::warn_panel);

        let overlay = iced::widget::opaque(
            container(panel)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_t: &Theme| container::Style {
                    background: Some(Background::Color(Color { a: 0.7, ..Color::BLACK })),
                    ..container::Style::default()
                }),
        );

        iced::widget::stack(vec![base, overlay])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_cleanup(&self) -> Element<'_, Message> {
        let dim = ui::dim();

        let mut head = column![
            text("CLEANUP").size(20).color(ui::cyan()),
            text("Kilonix only shows what it finds. It never deletes anything on its own, and it never changes the registry. Removing items sends them to the Recycle Bin, where you can restore them.")
                .size(12)
                .color(dim),
        ]
        .spacing(6);

        if let Some(p) = &self.pending {
            let total: u64 = p.iter().map(|(_, s)| *s).sum();
            let mut preview = column![].spacing(2);
            for (path, _) in p.iter().take(6) {
                preview = preview.push(text(path.display().to_string()).size(11).color(dim));
            }
            if p.len() > 6 {
                preview = preview.push(text(format!("...and {} more", p.len() - 6)).size(11).color(dim));
            }
            head = head.push(
                container(
                    column![
                        text(format!(
                            "Move {} item(s) ({}) to the Recycle Bin?",
                            p.len(),
                            fmt_mem(total)
                        ))
                        .size(16),
                        text("Nothing is permanently deleted. You can restore everything from the Recycle Bin. Please check the locations first.")
                            .size(12)
                            .color(dim),
                        preview,
                        text(if self.pending_all > 0 {
                            format!("Warning: for {} file(s) you selected EVERY identical copy, so no copy would be left (you can still restore from the Recycle Bin). Consider unticking one copy.", self.pending_all)
                        } else {
                            String::new()
                        })
                        .size(12)
                        .color(ui::amber()),
                        row![
                            button(text("Cancel").size(13))
                                .on_press(Message::CancelRecycle)
                                .style(ui::ghost_btn),
                            button(text("Move to Recycle Bin").size(13))
                                .on_press(Message::ConfirmRecycle)
                                .style(ui::danger_btn),
                        ]
                        .spacing(10),
                    ]
                    .spacing(8),
                )
                .padding(14)
                .width(Length::Fill)
                .style(ui::warn_panel),
            );
        }

        // ---- duplicates (two tabs: games / manual) ----
        let tab = |label: &'static str, n: u8| {
            button(text(label).size(12))
                .padding([6, 12])
                .on_press(Message::DupTab(n))
                .style(ui::tab_btn(self.dup_tab == n))
        };
        let src: &Vec<cleanup::CleanItem> = if self.dup_tab == 0 { &self.dups } else { &self.manual };
        let mut dup_list = column![].spacing(8);
        let mut shown = 0;
        for it in src {
            if self.dup_tab == 0 && it.copies <= 1 && !self.show_singles {
                continue;
            }
            dup_list = dup_list.push(clean_row(it, self.clean_sel.contains(&it.path)));
            shown += 1;
        }
        if shown == 0 {
            let msg = if self.dup_tab == 0 {
                if self.scanning_dups {
                    "Scanning your Steam and Epic game folders...".to_string()
                } else if self.dups.is_empty() {
                    "Press Scan to look for installers bundled inside your games.".to_string()
                } else {
                    format!(
                        "No duplicates found. {} installer(s) exist, but each is a single copy and not a duplicate. Turn on 'Show single copies' to see them.",
                        self.dups.len()
                    )
                }
            } else if self.scanning_manual {
                cleanup::progress_text()
            } else {
                "Choose a folder or a whole drive to scan for identical files.".to_string()
            };
            dup_list = dup_list.push(text(msg).size(13).color(dim));
        }

        let controls: Element<Message> = if self.dup_tab == 0 {
            column![
                text("DirectX, Visual C++ and .NET installers bundled inside your Steam and Epic games. They are only needed the first time a game is installed. Identical copies are grouped together.")
                    .size(12)
                    .color(dim),
                row![
                    toggler(self.show_singles)
                        .label("Show single copies")
                        .on_toggle(Message::ToggleSingles),
                    horizontal_space(),
                    button(text("Select extra copies").size(12))
                        .on_press(Message::SelectExtras)
                        .style(ui::ghost_btn),
                    button(text("Scan").size(12))
                        .on_press(Message::ScanDups)
                        .style(ui::primary_btn),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(8)
            .into()
        } else {
            let mut c = column![
                text("Duplicate DLLs inside program folders are usually required by those programs, so they are skipped by default. Pick any folder or a whole drive. Software leaves duplicates behind too, not just games. Only files that are byte-for-byte identical are listed. Nothing is changed.")
                    .size(12)
                    .color(dim),
                row![
                    button(text("Scan folder or drive...").size(12))
                        .on_press_maybe((!self.scanning_manual).then_some(Message::PickScanFolder))
                        .style(ui::primary_btn),
                    button(text("Find copies of one file...").size(12))
                        .on_press_maybe((!self.scanning_manual).then_some(Message::PickScanFile))
                        .style(ui::ghost_btn),
                    horizontal_space(),
                    button(text(format!("Min size: {}", MIN_SIZES[self.min_idx].1)).size(12))
                        .on_press(Message::MinSizeCycle)
                        .style(ui::ghost_btn),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                row![
                    toggler(self.skip_programs)
                        .label("Skip program files (faster, safer)")
                        .on_toggle(Message::ToggleSkipPrograms)
                        .width(Length::Fill),
                    button(text("Select extra copies").size(12))
                        .on_press(Message::SelectExtras)
                        .style(ui::ghost_btn),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            ]
            .spacing(8);
            if self.scanning_manual {
                c = c.push(
                    row![
                        text(cleanup::progress_text()).size(12).color(ui::cyan()),
                        horizontal_space(),
                        button(text("Cancel scan").size(12))
                            .on_press(Message::CancelScan)
                            .style(ui::danger_btn),
                    ]
                    .align_y(iced::Alignment::Center),
                );
            }
            c.into()
        };

        let left = container(
            column![
                row![
                    text("DUPLICATE FILES").size(13).color(dim),
                    horizontal_space(),
                    tab("Game installers", 0),
                    tab("Manual scan", 1),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                controls,
                slim_scroll(dup_list).height(Length::Fill),
            ]
            .spacing(10),
        )
        .padding(18)
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(ui::panel);

        // ---- leftovers ----
        let mut left_list = column![].spacing(8);
        for it in &self.leftovers {
            left_list = left_list.push(clean_row(it, self.clean_sel.contains(&it.path)));
        }
        if self.leftovers.is_empty() {
            left_list = left_list.push(
                text(if self.scanning_left {
                    "Searching..."
                } else {
                    "Press Scan to look for leftovers."
                })
                .size(13)
                .color(dim),
            );
        }
        let gone_text = if self.gone.is_empty() {
            "No uninstalled programs noticed yet. Kilonix remembers what is installed and will notice programs you remove from now on.".to_string()
        } else {
            let names: Vec<&str> = self.gone.iter().take(6).map(|s| s.as_str()).collect();
            format!(
                "Programs removed since Kilonix last looked ({}): {}{}",
                self.gone.len(),
                names.join(", "),
                if self.gone.len() > 6 { ", ..." } else { "" }
            )
        };
        let right = container(
            column![
                row![
                    text("LEFTOVER FILES").size(13).color(dim),
                    horizontal_space(),
                    button(text("Forget removed list").size(12))
                        .on_press(Message::ClearGone)
                        .style(ui::ghost_btn),
                    button(text("Scan").size(12))
                        .on_press(Message::ScanLeft)
                        .style(ui::primary_btn),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                text("Looks for game folders Steam no longer knows about, and for folders left in AppData, ProgramData and Program Files by programs you removed. Documents, Saved Games and OneDrive are never searched, so saves are not at risk.")
                    .size(12)
                    .color(dim),
                text_input("Name of a program you removed (optional)", &self.left_query)
                    .on_input(Message::QueryChanged)
                    .padding(8),
                text(gone_text).size(12).color(dim),
                slim_scroll(left_list).height(Length::Fill),
            ]
            .spacing(10),
        )
        .padding(18)
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .style(ui::panel);

        // ---- bottom bar ----
        let sel_count = self.clean_sel.len();
        let sel_size: u64 = self
            .dups
            .iter()
            .chain(self.manual.iter())
            .chain(self.leftovers.iter())
            .filter(|i| self.clean_sel.contains(&i.path))
            .map(|i| i.size)
            .sum();
        let bar = row![
            text(format!("{sel_count} selected ({})", fmt_mem(sel_size))).size(13),
            horizontal_space(),
            text(if self.last_removed > 0 {
                format!("Last removal: {} item(s)", self.last_removed)
            } else {
                String::new()
            })
            .size(12)
            .color(dim),
            button(text("Restore last removal").size(13))
                .on_press_maybe((self.last_removed > 0).then_some(Message::RestoreLast))
                .style(ui::ghost_btn),
            button(text("Clear selection").size(13))
                .on_press(Message::ClearSel)
                .style(ui::ghost_btn),
            button(text("Move selected to Recycle Bin").size(13))
                .on_press_maybe((sel_count > 0).then_some(Message::AskRecycle))
                .style(ui::danger_btn),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center);

        column![head, row![left, right].spacing(16).height(Length::Fill), bar]
            .spacing(12)
            .into()
    }

    fn view_about(&self) -> Element<'_, Message> {
        let dim = ui::dim();
        let link = |label: &'static str, url: String, primary: bool| {
            let b = button(text(label).size(13))
                .padding([8, 16])
                .on_press(Message::OpenUrl(url));
            if primary {
                b.style(ui::primary_btn)
            } else {
                b.style(ui::ghost_btn)
            }
        };

        let header = row![
            iced::widget::image(self.logo.clone())
                .width(Length::Fixed(56.0))
                .height(Length::Fixed(56.0)),
            column![
                text("Kilonix").size(28),
                text(format!("Version {VERSION} (beta)")).size(13).color(dim),
            ]
            .spacing(2),
        ]
        .spacing(16)
        .align_y(iced::Alignment::Center);

        let buttons = row![
            button(text("Check for updates").size(13))
                .padding([8, 16])
                .on_press(Message::CheckUpdates)
                .style(ui::primary_btn),
            link("Report a bug", format!("{REPO_URL}/issues/new/choose"), false),
            link("GitHub page", REPO_URL.to_string(), false),
            link("Discord", DISCORD_URL.to_string(), false),
            button(text("Open data folder").size(13))
                .padding([8, 16])
                .on_press(Message::OpenDataFolder)
                .style(ui::ghost_btn),
        ]
        .spacing(10);

        let update_status: Element<Message> = match &self.update {
            UpdateState::Idle => text("Not checked yet. Checking contacts GitHub only, and sends no personal information.")
                .size(12)
                .color(dim)
                .into(),
            UpdateState::Checking => text("Checking GitHub...").size(13).color(ui::cyan()).into(),
            UpdateState::Failed(e) => text(e.clone()).size(13).color(ui::amber()).into(),
            UpdateState::Done(i) if i.newer => {
                let can_install = i.zip_url.is_some() && i.sha_url.is_some();
                let mut c = column![
                    text(format!("Update available: {} (you have {VERSION})", i.latest))
                        .size(14)
                        .color(ui::cyan()),
                    text(i.notes.clone()).size(12).color(dim),
                ]
                .spacing(8);
                if self.installing {
                    c = c.push(text(updater::progress_text()).size(13).color(ui::cyan()));
                } else if can_install {
                    c = c.push(
                        button(text("Install Update & Restart").size(13))
                            .padding([8, 16])
                            .on_press(Message::InstallUpdate)
                            .style(ui::primary_btn),
                    );
                    c = c.push(
                        text("Downloads the new version from this project's GitHub release, checks its SHA-256 checksum, replaces Kilonix and restarts it. Your settings and data are kept.")
                            .size(11)
                            .color(dim),
                    );
                }
                if !self.install_error.is_empty() {
                    c = c.push(text(self.install_error.clone()).size(12).color(ui::amber()));
                }
                if !self.installing {
                    c = c.push(
                        button(text("Open download page").size(11))
                            .padding([4, 10])
                            .on_press(Message::OpenUrl(i.page.clone()))
                            .style(ui::ghost_btn),
                    );
                }
                c.into()
            }
            UpdateState::Done(i) => text(format!(
                "You're up to date ({VERSION}). Latest on GitHub: {}. Checked at {}.",
                i.latest, self.update_checked_at
            ))
            .size(13)
            .into(),
        };
        let update_panel = column![
            text("UPDATES").size(12).color(dim),
            update_status,
            toggler(self.settings.auto_check)
                .label("Check for updates automatically once a day")
                .on_toggle(Message::AutoCheckToggled),
            row![
                text("Time (24-hour, e.g. 18:00)").size(13),
                text_input("18:00", &self.time_text)
                    .on_input(Message::CheckTimeChanged)
                    .width(Length::Fixed(90.0))
                    .padding(6),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
            text("Automatic checks run only while Kilonix is open. If it was closed at that time, it checks the next time you open it. They only read the latest version number from GitHub. Off by default.")
                .size(11)
                .color(dim),
        ]
        .spacing(10);

        let bullet = |s: &'static str| text(format!("-  {s}")).size(13);

        let touches = column![
            text("WHAT KILONIX DOES AND DOESN'T TOUCH").size(12).color(dim),
            bullet("It sends no files, personal data or telemetry. Its only network use is GitHub: checking for a new version when you click 'Check for updates' (or once a day if you turn that on, off by default), and downloading an update when you click 'Install Update & Restart'."),
            bullet("Installing an update replaces Kilonix's own program file (kilonix.exe) and keeps a copy of the old version in %LOCALAPPDATA%\\Kilonix\\previous."),
            bullet("Links open in your browser only when you click them."),
            bullet("It never edits, overwrites or moves your game files."),
            bullet("Save backups only COPY files into Kilonix's own backup folder."),
            bullet("It reads the list of installed programs from the Windows registry (read-only) and never changes the registry."),
            bullet("Cleanup only shows what it finds. Items go to the Recycle Bin, only after you confirm, and can be restored."),
            bullet("Close / Force close / Efficiency mode act on apps only when you click them. Windows, security and anti-cheat processes are protected."),
            bullet("It uses PowerShell for some hardware readings and temporary helper files in your Temp folder."),
        ]
        .spacing(6);

        let storage = column![
            text("WHERE YOUR DATA IS STORED").size(12).color(dim),
            bullet("Settings, per-game settings, logs: %APPDATA%\\Kilonix"),
            bullet("Backups and image cache: %LOCALAPPDATA%\\Kilonix"),
        ]
        .spacing(6);

        container(slim_scroll(
            column![
                header,
                text("A lightweight game library and PC optimizer. This is an early beta: please report anything odd.")
                    .size(13)
                    .color(dim),
                buttons,
                container(update_panel).padding(14).width(Length::Fill).style(ui::inset),
                container(touches).padding(14).width(Length::Fill).style(ui::inset),
                container(storage).padding(14).width(Length::Fill).style(ui::inset),
                text("Released under the MIT License. Provided as is, without warranty.")
                    .size(12)
                    .color(dim),
            ]
            .spacing(16),
        ))
        .padding(24)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(ui::panel)
        .into()
    }

    fn view_library(&self) -> Element<'_, Message> {
        let mut grid = column![].spacing(16);
        for (r, chunk) in self.games.chunks(COLS).enumerate() {
            let mut line = row![].spacing(16);
            for (c, g) in chunk.iter().enumerate() {
                let idx = r * COLS + c;
                line = line.push(self.card(idx, g, self.selected == Some(idx)));
            }
            grid = grid.push(line);
        }
        if self.games.is_empty() {
            grid = grid.push(
                container(
                    column![
                        text(if self.scanning { "Scanning your drives..." } else { "No games found yet" }).size(20),
                        text("Use + Add game to add any .exe, or install Steam / Epic and press Rescan.")
                            .size(14)
                            .color(ui::dim()),
                    ]
                    .spacing(8),
                )
                .padding(24)
                .style(ui::panel),
            );
        }

        let mut heading = row![
            text("LIBRARY").size(13).color(ui::dim()),
            text(format!("{} games", self.games.len())).size(13).color(ui::cyan()),
        ]
        .spacing(10);
        if self.zen {
            heading = heading.push(
                text("Zen mode: click a game to launch it. Nothing runs in the background.")
                    .size(12)
                    .color(ui::dim()),
            );
        }

        let main = column![
            heading,
            slim_scroll(grid).width(Length::Fill).height(Length::Fill)
        ]
        .spacing(12)
        .width(Length::Fill);

        let mut body = row![main].spacing(20);
        if !self.zen {
            if let Some(i) = self.selected {
                if let Some(g) = self.games.get(i) {
                    body = body.push(self.drawer(i, g));
                }
            }
        }
        body.height(Length::Fill).into()
    }

    fn cpu_card<'a>(&self) -> Element<'a, Message> {
        let cpu = self.cpu_hist.back().copied().unwrap_or(0.0);
        let sub = match self.cpu_temp {
            Some(t) => format!("{t:.0}°C"),
            None => "temp n/a".to_string(),
        };
        stat_card("CPU", format!("{cpu:.0}%"), sub, cpu, ui::cyan(), &self.cpu_hist)
    }

    fn ram_card<'a>(&self) -> Element<'a, Message> {
        let ram = self.ram_hist.back().copied().unwrap_or(0.0);
        let gb = 1_073_741_824.0_f64;
        let used_gb = self.sys.used_memory() as f64 / gb;
        let total_gb = self.sys.total_memory() as f64 / gb;
        stat_card(
            "RAM",
            format!("{ram:.0}%"),
            format!("{used_gb:.1} / {total_gb:.1} GB"),
            ram,
            ui::amber(),
            &self.ram_hist,
        )
    }

    fn gpu_card<'a>(&self) -> Element<'a, Message> {
        match &self.gpu {
            Some(g) => {
                let mut parts: Vec<String> = Vec::new();
                if let Some(temp) = g.temp {
                    parts.push(format!("{temp:.0}°C"));
                }
                parts.push(match g.mem_total {
                    Some(total) => format!("VRAM {:.1}/{:.1} GB", g.mem_used / 1024.0, total / 1024.0),
                    None => format!("VRAM {:.1} GB used", g.mem_used / 1024.0),
                });
                stat_card(
                    "GPU",
                    format!("{:.0}%", g.util),
                    parts.join(" · "),
                    g.util,
                    ui::violet(),
                    &self.gpu_hist,
                )
            }
            None => {
                let name = if self.gpu_name.is_empty() {
                    "GPU not detected".to_string()
                } else {
                    self.gpu_name.clone()
                };
                container(
                    column![
                        text("GPU").size(12).color(ui::dim()),
                        text(name).size(16),
                        text("Reading live GPU data... (uses Windows performance counters; needs English Windows). Temperature appears if LibreHardwareMonitor is running.")
                            .size(12)
                            .color(ui::dim()),
                    ]
                    .spacing(8),
                )
                .padding(14)
                .width(Length::Fill)
                .style(ui::inset)
                .into()
            }
        }
    }

    fn specs_card<'a>(&self) -> Element<'a, Message> {
        let dim = ui::dim();
        let full = self.show_full_specs;
        let body: Element<Message> = match &self.specs {
            None => text("Reading your PC details...").size(12).color(dim).into(),
            Some(sp) if !sp.ok => text("Could not read hardware details on this PC.")
                .size(12)
                .color(dim)
                .into(),
            Some(sp) if !full => {
                let mut c = column![].spacing(10);
                c = c.push(spec_block("CPU", sp.cpu_short.clone(), vec![sp.cpu_short_detail.clone()]));
                if !sp.ram_short.is_empty() {
                    c = c.push(spec_block("RAM", sp.ram_short.clone(), vec![]));
                }
                if !sp.gpus_short.is_empty() {
                    c = c.push(spec_block("GPU", sp.gpus_short[0].clone(), sp.gpus_short[1..].to_vec()));
                }
                if !sp.disks_short.is_empty() {
                    c = c.push(spec_block("STORAGE", sp.disks_short[0].clone(), sp.disks_short[1..].to_vec()));
                }
                if !sp.board_short.is_empty() {
                    c = c.push(spec_block("BOARD / OS", sp.board_short.clone(), vec![sp.os_short.clone()]));
                }
                c.into()
            }
            Some(sp) => {
                let mut c = column![].spacing(10);
                let mut cpu_extra = vec![sp.cpu_detail.clone()];
                if let Some(mhz) = self.sys.cpus().first().map(|c| c.frequency()) {
                    if mhz > 0 {
                        cpu_extra.push(format!("Clock now: {mhz} MHz (as reported by Windows)"));
                    }
                }
                c = c.push(spec_block("CPU", sp.cpu_name.clone(), cpu_extra));
                if !sp.ram_summary.is_empty() {
                    c = c.push(spec_block("RAM", sp.ram_summary.clone(), sp.ram_modules.clone()));
                }
                if !sp.gpus.is_empty() {
                    c = c.push(spec_block("GPU", sp.gpus[0].clone(), sp.gpus[1..].to_vec()));
                }
                if !sp.disks.is_empty() {
                    c = c.push(spec_block("STORAGE", sp.disks[0].clone(), sp.disks[1..].to_vec()));
                }
                if !sp.board.is_empty() {
                    c = c.push(spec_block("BOARD / OS", sp.board.clone(), vec![sp.os.clone()]));
                }
                c = c.push(
                    text("Live clock speed and power draw (watts) need a hardware driver, so only the clock Windows reports is shown.")
                        .size(11)
                        .color(dim),
                );
                c.into()
            }
        };
        container(
            column![
                row![
                    text("YOUR PC").size(12).color(dim),
                    horizontal_space(),
                    toggler(full)
                        .label("Full hardware details")
                        .text_size(12.0)
                        .on_toggle(Message::ToggleFullSpecs),
                ]
                .align_y(iced::Alignment::Center),
                body
            ]
            .spacing(10),
        )
        .padding(14)
        .width(Length::Fill)
        .style(ui::inset)
        .into()
    }

    fn view_performance(&self) -> Element<'_, Message> {
        let dim = ui::dim();
        let up = System::uptime();

        let mut col1 = column![
            self.specs_card(),
            text("PROCESSOR & MEMORY").size(13).color(dim),
            self.cpu_card(),
            self.ram_card(),
            text(format!("Uptime: {}h {}m", up / 3600, (up % 3600) / 60)).size(13),
        ]
        .spacing(12);
        if self.cpu_temp.is_none() {
            col1 = col1.push(
                text("CPU temperature isn't available to normal apps on most PCs. Run LibreHardwareMonitor in the background and the real value will appear here.")
                    .size(12)
                    .color(dim),
            );
        }
        let col1 = container(slim_scroll(col1))
            .padding(18)
            .width(Length::Fixed(300.0))
            .height(Length::Fill)
            .style(ui::panel);

        let mut disk_list = column![text("DISKS").size(13).color(dim)].spacing(8);
        for d in &self.disks {
            disk_list = disk_list.push(disk_row(d));
        }
        if self.disks.is_empty() {
            disk_list = disk_list.push(text("Reading disks...").size(13).color(dim));
        }
        let col2 = container(slim_scroll(
            column![
                text("GRAPHICS & STORAGE").size(13).color(dim),
                self.gpu_card(),
                disk_list,
            ]
            .spacing(12),
        ))
        .padding(18)
        .width(Length::Fixed(300.0))
        .height(Length::Fill)
        .style(ui::panel);

        let hidden: Vec<&ProcGroup> = self.procs.iter().filter(|g| g.protected).collect();
        let hidden_mem: u64 = hidden.iter().map(|g| g.mem).sum();

        let mut list = column![row![
            text("App").size(12).color(dim).width(Length::Fill),
            text("Procs").size(12).color(dim).width(Length::Fixed(60.0)),
            text("Memory").size(12).color(dim).width(Length::Fixed(90.0)),
        ]]
        .spacing(8);

        let mut shown = 0;
        for g in &self.procs {
            if g.protected && !self.show_protected {
                continue;
            }
            if shown >= 40 {
                break;
            }
            shown += 1;
            let name_el: Element<Message> = if g.protected {
                text(format!("{}  (protected)", g.name))
                    .size(14)
                    .color(dim)
                    .width(Length::Fill)
                    .into()
            } else {
                let key = g.key.clone();
                checkbox(g.name.clone(), self.selected_procs.contains(&g.key))
                    .on_toggle(move |v| Message::ToggleProc(key.clone(), v))
                    .width(Length::Fill)
                    .into()
            };
            list = list.push(row![
                name_el,
                text(g.pids.len().to_string()).size(14).width(Length::Fixed(60.0)),
                text(fmt_mem(g.mem)).size(14).width(Length::Fixed(90.0)),
            ]);
        }
        if !self.show_protected && !hidden.is_empty() {
            list = list.push(
                text(format!(
                    "{} protected Windows/system app group(s) are hidden. Together they use {}.",
                    hidden.len(),
                    fmt_mem(hidden_mem)
                ))
                .size(12)
                .color(dim),
            );
        }

        let n = self.selected_procs.len();
        let has = n > 0;
        // Safest first, strongest last.
        let actions = row![
            button(text("Efficiency mode").size(13))
                .on_press_maybe(has.then_some(Message::EfficiencySelected))
                .style(ui::primary_btn),
            button(text("Restore").size(13))
                .on_press_maybe(has.then_some(Message::RestoreSelected))
                .style(ui::ghost_btn),
            button(text("Close").size(13))
                .on_press_maybe(has.then_some(Message::CloseSelected))
                .style(ui::ghost_btn),
            button(text("Force close").size(13))
                .on_press_maybe(has.then_some(Message::ForceSelected))
                .style(ui::danger_btn),
            horizontal_space(),
            button(text("Refresh").size(13))
                .on_press(Message::ProcTick)
                .style(ui::ghost_btn),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        let col3 = container(
            column![
                row![
                    text("BACKGROUND APPS (BY MEMORY)").size(13).color(dim),
                    info("Efficiency mode lowers an app's priority but keeps it open (safest). Close asks it to quit like the X button. Force close ends it instantly and unsaved work is lost."),
                    horizontal_space(),
                    text(format!("{n} selected")).size(13).color(dim)
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
                actions,
                row![
                    toggler(self.show_protected)
                        .label("Show protected system processes")
                        .on_toggle(Message::ToggleProtected),
                    horizontal_space(),
                    button(text("Restore all optimizations").size(12))
                        .on_press(Message::RestoreAll)
                        .style(ui::ghost_btn),
                ]
                .align_y(iced::Alignment::Center),
                slim_scroll(list).height(Length::Fill),
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(ui::panel);

        column![
            text("PC PERFORMANCE & OPTIMIZATION").size(20).color(ui::cyan()),
            row![col1, col2, col3].spacing(16).height(Length::Fill)
        ]
        .spacing(14)
        .into()
    }

    fn card<'a>(&self, i: usize, g: &'a Game, selected: bool) -> Element<'a, Message> {
        button(
            column![
                art_view(g),
                text(&g.name).size(15),
                tag(&g.source),
            ]
            .spacing(8),
        )
        .on_press(Message::Select(i))
        .width(Length::Fixed(190.0))
        .height(Length::Fixed(290.0))
        .padding(12)
        .style(ui::card_btn(selected))
        .into()
    }

    fn drawer<'a>(&self, i: usize, g: &'a Game) -> Element<'a, Message> {
        let dim = ui::dim();
        let id = g.id();
        let gs = self.game_settings.get(&id).cloned().unwrap_or_default();

        // ---- game settings (accordion) ----
        let close_label = match gs.close_mode {
            1 => "Always close",
            2 => "Never close",
            _ => "Global setting",
        };
        let profile_text = if gs.profile_apps.is_empty() {
            "Optimizer profile: none. Select apps in PC Performance, then save them here.".to_string()
        } else {
            let names: Vec<&str> = gs.profile_apps.iter().take(4).map(|s| s.as_str()).collect();
            format!(
                "Optimizer profile: {} app(s) handled on Play ({}{})",
                gs.profile_apps.len(),
                names.join(", "),
                if gs.profile_apps.len() > 4 { ", ..." } else { "" }
            )
        };
        let settings_inner = section(
            column![
                text_input("Launch options, e.g. -windowed", &gs.launch_args)
                    .on_input(Message::ArgsChanged)
                    .padding(8),
                row![
                    text("Close launcher on play").size(13),
                    horizontal_space(),
                    button(text(close_label).size(12))
                        .on_press(Message::CycleClose)
                        .style(ui::ghost_btn),
                ]
                .align_y(iced::Alignment::Center),
                text(profile_text).size(12).color(dim),
                row![
                    button(text("Save selected apps").size(12))
                        .on_press(Message::SaveProfile)
                        .style(ui::ghost_btn),
                    button(text("Clear").size(12))
                        .on_press(Message::ClearProfile)
                        .style(ui::ghost_btn),
                ]
                .spacing(8),
                toggler(gs.profile_close)
                    .label("Close those apps instead of Efficiency mode")
                    .on_toggle(Message::ProfileCloseToggled),
            ]
            .spacing(10)
            .into(),
        );
        let settings_box = accordion("GAME SETTINGS", self.open_settings, Message::ToggleSettings, settings_inner, None);

        // ---- save backups (accordion) ----
        let has_path = gs.save_path.is_some();
        let save_line = match &gs.save_path {
            Some(p) => format!("Save folder: {}", p.display()),
            None => "No save folder chosen yet.".to_string(),
        };
        let backups = backup::list(&g.name, &id);
        let backup_line = format!(
            "{} backup(s) | latest: {}",
            backups.len(),
            backups.first().cloned().unwrap_or_else(|| "none".to_string())
        );
        let backup_inner = section(
            column![
                text(save_line).size(12).color(dim),
                row![
                    button(text("Choose folder").size(12))
                        .on_press(Message::PickSaveFolder)
                        .style(ui::ghost_btn),
                    button(text("Back up now").size(12))
                        .on_press_maybe(has_path.then_some(Message::BackupNow))
                        .style(ui::ghost_btn),
                    button(text("Open backups").size(12))
                        .on_press(Message::OpenBackups)
                        .style(ui::ghost_btn),
                ]
                .spacing(6),
                text(backup_line).size(12).color(dim),
                toggler(gs.backup_on_play)
                    .label("Back up saves before playing")
                    .on_toggle(Message::BackupOnPlayToggled),
            ]
            .spacing(10)
            .into(),
        );
        let backup_box = accordion(
            "SAVE BACKUPS",
            self.open_backups,
            Message::ToggleBackups,
            backup_inner,
            Some("Backups only COPY files into a separate folder. Kilonix never overwrites, moves or deletes your saves. To restore, copy the files back yourself."),
        );

        // ---- Steam client-only button ----
        let client_btn: Element<Message> = if g.source == Source::Steam {
            row![
                button(
                    text("Run Main Client Only")
                        .size(14)
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Center)
                )
                .on_press(Message::PlayClientOnly(i))
                .padding([10, 24])
                .width(Length::Fill)
                .style(ui::ghost_btn),
                info("Starts Steam without its web interface (no store, chat or overlay), then launches this game. Can save a few hundred MB of RAM and suits single-player games. The Steam overlay (Shift+Tab) and friend invites through it won't work; a game's own invite screen may still work. Experimental: if a game won't start, use PLAY. Needs Steam set to stay signed in."),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center)
            .into()
        } else {
            column![].into()
        };

        let head = row![
            art_view(g),
            column![text(&g.name).size(22), tag(&g.source)]
                .spacing(8)
                .width(Length::Fill),
        ]
        .spacing(14);

        container(quiet_scroll(
            column![
                head,
                button(
                    text("PLAY")
                        .size(20)
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Center)
                )
                .on_press(Message::Play(i))
                .padding([12, 24])
                .width(Length::Fill)
                .style(ui::primary_btn),
                client_btn,
                settings_box,
                backup_box,
            ]
            .spacing(14),
        ))
        .padding(18)
        .width(Length::Fixed(360.0))
        .height(Length::Fill)
        .style(ui::panel)
        .into()
    }
}

fn tag<'a>(src: &Source) -> Element<'a, Message> {
    let color = match src {
        Source::Steam => Color::from_rgb8(0x1B, 0x4F, 0x7A),
        Source::Epic => Color::from_rgb8(0x3A, 0x3F, 0x4B),
        Source::Manual => Color::from_rgb8(0x2E, 0x5E, 0x45),
    };
    container(text(src.label()).size(11))
        .padding([2, 10])
        .style(ui::pill(color))
        .into()
}

fn stat_card<'a>(
    title: &'static str,
    big: String,
    sub: String,
    pct: f32,
    color: Color,
    hist: &VecDeque<f32>,
) -> Element<'a, Message> {
    container(
        column![
            row![
                text(title).size(12).color(ui::dim()),
                horizontal_space(),
                text(sub).size(12).color(ui::dim())
            ],
            text(big).size(36).color(color),
            progress_bar(0.0..=100.0, pct)
                .height(Length::Fixed(6.0))
                .style(ui::bar(color)),
            spark(hist, color),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(ui::inset)
    .into()
}

fn tile<'a>(content: Element<'a, Message>, bg: Color) -> Element<'a, Message> {
    container(content)
        .width(Length::Fixed(art::W as f32))
        .height(Length::Fixed(art::H as f32))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme: &Theme| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                radius: 8.0.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn art_view<'a>(g: &'a Game) -> Element<'a, Message> {
    match &g.art {
        Art::Cover(p) => iced::widget::image(Handle::from_path(p))
            .width(Length::Fixed(art::W as f32))
            .height(Length::Fixed(art::H as f32))
            .into(),
        Art::Icon(p) => tile(
            iced::widget::image(Handle::from_path(p))
                .width(Length::Fixed(112.0))
                .height(Length::Fixed(112.0))
                .into(),
            Color::from_rgb8(0x16, 0x19, 0x20),
        ),
        Art::None => {
            const COLORS: [(u8, u8, u8); 6] = [
                (0x1E, 0x3A, 0x4C),
                (0x3A, 0x2A, 0x4C),
                (0x2A, 0x4C, 0x3A),
                (0x4C, 0x3A, 0x1E),
                (0x4C, 0x2A, 0x2A),
                (0x2A, 0x3A, 0x5C),
            ];
            let idx = g.name.bytes().fold(0usize, |a, b| a.wrapping_add(b as usize)) % COLORS.len();
            let (r, gr, b) = COLORS[idx];
            let letter = g
                .name
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            tile(text(letter).size(64).into(), Color::from_rgb8(r, gr, b))
        }
    }
}

fn push_sample(hist: &mut VecDeque<f32>, v: f32) {
    if hist.len() >= HISTORY {
        hist.pop_front();
    }
    hist.push_back(v);
}

fn spark<'a>(hist: &VecDeque<f32>, color: Color) -> Element<'a, Message> {
    let mut r = row![]
        .spacing(1)
        .align_y(iced::Alignment::End)
        .height(Length::Fixed(50.0));
    for v in hist {
        let h = (v.clamp(0.0, 100.0) / 100.0 * 48.0).max(1.0);
        r = r.push(
            container(horizontal_space())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(h))
                .style(move |_t: &Theme| container::Style {
                    background: Some(Background::Color(color)),
                    ..container::Style::default()
                }),
        );
    }
    r.into()
}

fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        format!("{:.2} GB", mb / 1024.0)
    } else {
        format!("{mb:.0} MB")
    }
}

fn section<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(12)
        .width(Length::Fill)
        .style(ui::inset)
        .into()
}

fn fmt_gb(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1000.0 {
        format!("{:.2} TB", gb / 1024.0)
    } else {
        format!("{gb:.0} GB")
    }
}

fn disk_row<'a>(d: &hw::DiskRow) -> Element<'a, Message> {
    let used = d.total.saturating_sub(d.free);
    let pct = used as f32 / d.total.max(1) as f32 * 100.0;
    let color = if pct > 90.0 {
        ui::red()
    } else if pct > 75.0 {
        ui::amber()
    } else {
        ui::cyan()
    };
    container(
        column![
            row![
                text(d.mount.clone()).size(14),
                horizontal_space(),
                text(format!("{} free of {}", fmt_gb(d.free), fmt_gb(d.total)))
                    .size(12)
                    .color(ui::dim()),
            ],
            progress_bar(0.0..=100.0, pct)
                .height(Length::Fixed(6.0))
                .style(ui::bar(color)),
        ]
        .spacing(6),
    )
    .padding(12)
    .width(Length::Fill)
    .style(ui::inset)
    .into()
}

fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in s.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn steam_uri(uri: &str, args: &str) -> String {
    let a = args.trim();
    if a.is_empty() {
        return uri.to_string();
    }
    format!("{}//{}/", uri.replace("rungameid", "run"), a.replace(' ', "%20"))
}

fn clean_row<'a>(it: &cleanup::CleanItem, selected: bool) -> Element<'a, Message> {
    let dim = ui::dim();
    let key = it.path.clone();
    let title = it
        .path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| it.path.display().to_string());
    let top = row![
        checkbox(title, selected)
            .on_toggle(move |v| Message::ToggleClean(key.clone(), v))
            .width(Length::Fill),
        text(fmt_mem(it.size)).size(13),
        button(text("Show").size(12))
            .on_press(Message::OpenLoc(it.path.clone()))
            .style(ui::ghost_btn),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);

    let mut col = column![
        top,
        text(it.path.display().to_string()).size(11).color(dim),
        text(format!("{} | {}", it.kind, it.note)).size(11).color(dim),
    ]
    .spacing(4);
    if let Some(w) = &it.warning {
        col = col.push(text(w.clone()).size(11).color(ui::amber()));
    }
    container(col)
        .padding(10)
        .width(Length::Fill)
        .style(ui::inset)
        .into()
}

fn open_folder(p: &Path) {
    let _ = Command::new("explorer").arg(p).spawn();
}

/// Opens Explorer with the item highlighted so the user can inspect it.
fn reveal(p: &Path) {
    let mut c = Command::new("explorer");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.raw_arg(format!("/select,\"{}\"", p.display()));
    }
    let _ = c.spawn();
}

fn spec_block<'a>(title: &'static str, main: String, extra: Vec<String>) -> Element<'a, Message> {
    let dim = ui::dim();
    let mut c = column![
        text(title).size(11).color(dim),
        text(main).size(13),
    ]
    .spacing(2);
    for e in extra {
        if !e.trim().is_empty() {
            c = c.push(text(e).size(11).color(dim));
        }
    }
    c.into()
}

/// Opens a web link in the default browser. Only https links made of plain URL
/// characters are accepted, and no shell is involved.
fn open_url(u: &str) {
    let ok = u.starts_with("https://")
        && u.chars().all(|c| c.is_ascii_alphanumeric() || "-._~:/?=#".contains(c));
    if ok {
        let _ = Command::new("explorer").arg(u).spawn();
    }
}

/// Starts child processes without flashing a console window.
fn hide_window(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = c;
}

/// Small round "i" that shows a longer explanation on hover.
fn info<'a>(msg: &'static str) -> Element<'a, Message> {
    let icon = container(text("i").size(11))
        .padding([2, 7])
        .style(ui::pill(Color::from_rgb8(0x2A, 0x30, 0x3C)));
    iced::widget::tooltip(
        icon,
        container(text(msg).size(12))
            .padding(10)
            .width(Length::Fixed(300.0))
            .style(ui::panel),
        iced::widget::tooltip::Position::Left,
    )
    .into()
}

/// A collapsible section: a clickable header, with the content shown only when open.
fn accordion<'a>(
    title: &'static str,
    open: bool,
    toggle: Message,
    inner: Element<'a, Message>,
    tip: Option<&'static str>,
) -> Element<'a, Message> {
    let header_btn = button(
        row![
            text(title).size(12).color(ui::dim()),
            horizontal_space(),
            text(if open { "-" } else { "+" }).size(15).color(ui::cyan()),
        ]
        .align_y(iced::Alignment::Center),
    )
    .on_press(toggle)
    .width(Length::Fill)
    .padding([8, 12])
    .style(ui::ghost_btn);

    let mut head = row![header_btn].spacing(8).align_y(iced::Alignment::Center);
    if let Some(t) = tip {
        head = head.push(info(t));
    }
    if open {
        column![head, inner].spacing(8).into()
    } else {
        head.into()
    }
}

/// Scroll area with a thin, unobtrusive bar.
fn slim_scroll<'a>(content: impl Into<Element<'a, Message>>) -> iced::widget::Scrollable<'a, Message> {
    scrollable(content).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(5.0).scroller_width(5.0).margin(2.0),
    ))
}

/// Scroll area with no visible bar (mouse wheel still scrolls).
fn quiet_scroll<'a>(content: impl Into<Element<'a, Message>>) -> iced::widget::Scrollable<'a, Message> {
    scrollable(content).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(0.0).scroller_width(0.0).margin(0.0),
    ))
}
