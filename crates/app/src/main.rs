#![cfg_attr(windows, windows_subsystem = "windows")]
//! MediaGrab: Slint window and glue to `mediagrab-core`.
mod app;
mod library_ui;
mod engine;
mod fun;
mod opts;
mod shell;
mod tray;

slint::include_modules!();

use app::App;
use mediagrab_core::cmd::{is_playlist, Mode};
use mediagrab_core::{library, share, store, system, ytdlp};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::Duration;

/// Id of the newest search or channel list. Older answers are dropped.
static SEARCH_ID: AtomicU64 = AtomicU64::new(0);

/// Dev hook value: read `name` only when MEDIAGRAB_DEV=1 is also set.
pub fn dev_env(name: &str) -> Option<String> {
    std::env::var("MEDIAGRAB_DEV")
        .is_ok_and(|v| v == "1")
        .then(|| std::env::var(name).ok())
        .flatten()
        .filter(|v| !v.is_empty())
}

/// Results list no longer shows a search: hide the pager and forget the query.
/// YouTube video id of a watch or short link, or "" when none is found.
pub fn video_id(url: &str) -> &str {
    let t = match url.split_once("v=") {
        Some((_, r)) => r,
        None => url.rsplit('/').next().unwrap_or_default(),
    };
    t.split(['&', '?']).next().unwrap_or_default()
}

pub fn reset_search(st: &AppState) {
    st.set_search_q("".into());
    st.set_search_page(1);
    st.set_search_more(false);
}

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

/// Run `f` on the UI thread state.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

const MODES: [Mode; 7] = [
    Mode::Mp3,
    Mode::Mp4,
    Mode::Flac,
    Mode::M4a,
    Mode::Wav,
    Mode::Opus,
    Mode::Gif,
];

/// Small in-app message. Hides itself after 3 s, up to 6 s for long text. Failure wording shows the error look.
pub fn toast(a: &App, msg: &str) {
    let Some(ui) = a.ui.upgrade() else { return };
    let st = ui.global::<AppState>();
    let low = msg.to_lowercase();
    st.set_toast_err(["failed", "could not", "not saved", "not found", "error"].iter().any(|k| low.contains(k)));
    st.set_toast(msg.into());
    st.set_toast_on(true);
    let w = a.ui.clone();
    let secs = (msg.chars().count() as u64 / 15).clamp(3, 6);
    a.toast_timer
        .start(TimerMode::SingleShot, Duration::from_secs(secs), move || {
            if let Some(u) = w.upgrade() {
                u.global::<AppState>().set_toast_on(false);
            }
        });
}

fn size_text(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.0} KB", b as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", b as f64 / 1_073_741_824.0),
    }
}

pub fn day_text(d: &str) -> String {
    const M: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let p: Vec<&str> = d.split('-').collect();
    match (
        p.get(1).and_then(|m| m.parse::<usize>().ok()),
        p.get(2).and_then(|x| x.parse::<u32>().ok()),
    ) {
        (Some(m @ 1..=12), Some(day)) => format!("{} {day}", M[m - 1]),
        _ => d.into(),
    }
}

pub fn refresh_history(ui: &MainWindow, a: &App) {
    let st = ui.global::<AppState>();
    let lib = ui.global::<LibState>();
    let fmt = ["", "MP3", "MP4", "FLAC", "OTHER"][lib.get_hist_fmt().clamp(0, 4) as usize];
    let days = [0, 7, 30][lib.get_hist_days().clamp(0, 2) as usize];
    let shown = library::filter_history(&a.data.history, &lib.get_hist_q(), fmt, days, store::today());
    let hist: Vec<HistItem> = shown
        .into_iter()
        .map(|i| {
            let h = &a.data.history[i];
            HistItem {
                title: h.title.as_str().into(),
                fmt: h.fmt.as_str().into(),
                date: day_text(&h.date).into(),
                size: size_text(h.size).into(),
                path: h.path.as_str().into(),
                idx: i as i32,
                sel: library_ui::hist_picked(&h.path),
            }
        })
        .collect();
    // Update the one model in place, so the list keeps its scroll position.
    let cur = st.get_hist();
    if let Some(vm) = cur.as_any().downcast_ref::<VecModel<HistItem>>() {
        for (i, h) in hist.iter().enumerate() {
            if i < vm.row_count() {
                if vm.row_data(i).as_ref() != Some(h) {
                    vm.set_row_data(i, h.clone());
                }
            } else {
                vm.push(h.clone());
            }
        }
        while vm.row_count() > hist.len() {
            vm.remove(vm.row_count() - 1);
        }
    } else {
        st.set_hist(ModelRc::new(VecModel::from(hist)));
    }
    let n_sel = st.get_hist().iter().filter(|h| h.sel).count();
    lib.set_hist_n_sel(n_sel as i32);
    let s = &a.data.stats;
    st.set_st_files(s.files as i32);
    st.set_st_gb((s.bytes as f64 / 1_073_741_824.0) as f32);
    st.set_st_lists(s.playlists as i32);
    st.set_tip(store::tip_of_the_day().into());
}

fn open(p: &Path) {
    #[cfg(windows)]
    let prog = "explorer";
    #[cfg(not(windows))]
    let prog = "xdg-open";
    let target = if p.is_file() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    let _ = std::process::Command::new(prog).arg(target).spawn();
}

/// Show release notes once after an update, then record this version as seen.
fn whats_new(ui: &MainWindow) {
    use mediagrab_core::update::{changelog_section, fmt_date, should_show_whats_new};
    let cur = env!("CARGO_PKG_VERSION");
    // MEDIAGRAB_FORCE_WHATS_NEW=1 (with MEDIAGRAB_DEV=1): for screenshots only, leaves the saved state alone.
    let force = dev_env("MEDIAGRAB_FORCE_WHATS_NEW").is_some_and(|v| v == "1");
    let show = with(|a| {
        let seen = Some(a.data.seen_version.as_str()).filter(|s| !s.is_empty());
        let show = !a.data.whats_new_off && should_show_whats_new(seen, cur, !a.data.history.is_empty());
        if !force && a.data.seen_version != cur {
            a.data.seen_version = cur.into();
            let _ = store::save(&a.dir, &a.data);
        }
        show
    });
    let sec = changelog_section(include_str!("../../../CHANGELOG.md"), cur);
    if let (true, Some(sec)) = (force || show == Some(true), sec) {
        let st = ui.global::<AppState>();
        let v: Vec<WnItem> = sec
            .items
            .iter()
            .enumerate()
            .map(|(i, (fixed, text))| WnItem {
                fixed: *fixed,
                text: text.as_str().into(),
                first: i == 0 || sec.items[i - 1].0 != *fixed,
            })
            .collect();
        st.set_wn_items(ModelRc::new(VecModel::from(v)));
        st.set_wn_version(cur.into());
        st.set_wn_date(sec.date.as_deref().map(fmt_date).unwrap_or_default().into());
        st.set_wn_open(true);
        st.on_wn_issues(|| open_file("https://github.com/JasonPieterK/mediagrab/issues", false));
        let w = ui.as_weak();
        st.on_wn_close(move || {
            let Some(ui) = w.upgrade() else { return };
            if ui.global::<AppState>().get_wn_off() {
                with(|a| {
                    a.data.whats_new_off = true;
                    let _ = store::save(&a.dir, &a.data);
                });
            }
        });
    }
}
/// Open a file with its default app, or select it in Explorer.
fn open_file(p: &str, select: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer");
        if select {
            c.raw_arg(format!("/select,\"{p}\""));
        } else {
            c.arg(p);
        }
        let _ = c.spawn();
    }
    #[cfg(not(windows))]
    {
        let p = Path::new(p);
        let _ = std::process::Command::new("xdg-open")
            .arg(if select { p.parent().unwrap_or(p) } else { p })
            .spawn();
    }
}

/// Fetch and decode a YouTube thumbnail off the UI thread, then put it in result row `n` if it still shows `id`.
pub fn load_thumb(w: slint::Weak<MainWindow>, n: usize, id: String) {
    std::thread::spawn(move || {
        let bytes = ytdlp::thumbnail_bytes(&id);
        // Decode with limits: a hostile image must not allocate without bound.
        let Some(img) = (|| {
            let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
            let mut lim = image::Limits::default();
            (lim.max_image_width, lim.max_image_height, lim.max_alloc) = (Some(4096), Some(4096), Some(64 << 20));
            r.limits(lim);
            r.decode().ok()
        })() else {
            return;
        };
        let rgb = img.to_rgb8();
        let buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
        );
        let _ = w.upgrade_in_event_loop(move |ui| {
            let m = ui.global::<AppState>().get_results();
            if let Some(mut r) = m.row_data(n).filter(|r| r.id == id.as_str()) {
                r.thumb = slint::Image::from_rgb8(buf);
                m.set_row_data(n, r);
            }
        });
    });
}

/// Add every http line of `text`. Returns the count.
fn add_lines(a: &mut App, ui: &MainWindow, text: &str) -> usize {
    let st = ui.global::<AppState>();
    let (mode, q) = (
        MODES[st.get_mode().clamp(0, 6) as usize],
        opts::quality(st.get_mode(), st.get_quality()),
    );
    let added: Vec<&str> = text
        .lines()
        .flat_map(|l| l.split_whitespace())
        .filter(|w| library_ui::add(a, ui, w, mode, q.clone()))
        .collect();
    let n = added.len();
    if n > 0 && a.data.opts.preview {
        if let (Some(exe), Some(url)) = (a.exe.clone(), added.iter().find(|w| is_playlist(w))) {
            let (url, ck) = (url.trim().to_string(), a.data.opts.cookies.clone());
            std::thread::spawn(move || {
                let t = ytdlp::playlist_titles(&exe, &url, &ck);
                let msg = format!(
                    "Playlist has {} items: {}",
                    t.len(),
                    t.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                );
                let _ = slint::invoke_from_event_loop(move || {
                    with(|a| toast(a, &msg));
                });
            });
        }
    }
    n
}

const LIST_MAX: u64 = 1 << 20;

/// Text of a link list file. None when it is not a .txt and over 1 MB, or unreadable.
fn read_list(p: &Path) -> Option<String> {
    use std::io::Read;
    let txt = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"));
    if !txt && !std::fs::metadata(p).is_ok_and(|m| m.len() <= LIST_MAX) {
        return None;
    }
    let mut buf = Vec::new();
    std::fs::File::open(p)
        .ok()?
        .take(LIST_MAX)
        .read_to_end(&mut buf)
        .ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn run_search(w: slint::Weak<MainWindow>, q: String, page: i32) {
    if q.trim().is_empty() {
        return with(|a| toast(a, "Type a song name first.")).unwrap_or(());
    }
    let exe = with(|a| a.exe.clone()).flatten();
    let (Some(exe), Some(ui)) = (exe, w.upgrade()) else {
        return with(|a| toast(a, "yt-dlp was not found.")).unwrap_or(());
    };
    let st = ui.global::<AppState>();
    if st.get_search_busy() {
        return;
    }
    let id = SEARCH_ID.fetch_add(1, SeqCst) + 1;
    st.set_status("Searching...".into());
    st.set_search_q(q.as_str().into());
    st.set_search_busy(true);
    let w = w.clone();
    std::thread::spawn(move || {
        let rows = ytdlp::search(&exe, &q, page as u32);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = w.upgrade() else { return };
            let st = ui.global::<AppState>();
            st.set_search_busy(false);
            if SEARCH_ID.load(SeqCst) != id {
                return;
            }
            if rows.is_empty() && page > 1 {
                // Keep the page the user sees; there is nothing after it.
                st.set_status("".into());
                st.set_search_more(false);
                with(|a| toast(a, "No more results."));
                return;
            }
            let items: Vec<ResultItem> = rows
                .iter()
                .map(|r| ResultItem {
                    id: r.id.as_str().into(),
                    title: r.title.as_str().into(),
                    sub: r.channel.as_str().into(),
                    dur: r.dur.as_str().into(),
                    views: r.views.map(ytdlp::views_text).unwrap_or_default().into(),
                    ..Default::default()
                })
                .collect();
            with(|a| a.results = rows.iter().map(|r| r.url.clone()).collect());
            st.set_status(if items.is_empty() { "No results." } else { "" }.into());
            if items.is_empty() {
                with(|a| toast(a, "No results."));
            }
            st.set_sel(-1);
            st.set_search_page(page);
            st.set_search_more(items.len() as u32 >= ytdlp::PAGE);
            st.set_results(ModelRc::new(VecModel::from(items)));
            for (n, r) in rows.into_iter().enumerate() {
                load_thumb(w.clone(), n, r.id);
            }
        });
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let dir = store::data_dir();
    let data = store::load(&dir);
    let model = Rc::new(VecModel::<JobItem>::default());
    ui.global::<AppState>()
        .set_jobs(ModelRc::from(model.clone()));
    let app = App {
        ui: ui.as_weak(),
        data,
        dir,
        exe: ytdlp::find_exe().map(|p| p.display().to_string()),
        entries: vec![],
        model,
        running: false,
        done_ok: false,
        results: vec![],
        last_clip: String::new(),
        share: None,
        toast_timer: Timer::default(),
        eng: Default::default(),
    };
    opts::apply(&ui, &app.data);
    refresh_history(&ui, &app);
    APP.with(|a| *a.borrow_mut() = Some(app));
    shell::init(&ui);
    fun::init(&ui);
    let st = ui.global::<AppState>();
    // For scripts/shots/capture.ps1: open on a given page.
    if let Some(p) = std::env::var("MEDIAGRAB_START_PAGE")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
    {
        st.set_page(p.clamp(0, 3));
    }
    engine::init(&ui);
    st.set_version(env!("CARGO_PKG_VERSION").into());
    whats_new(&ui);
    library_ui::init(&ui);
    st.on_check_update(|| app::check_app_update(false));
    st.on_install_update(app::install_app_update);
    if st.get_o_auto_update() {
        app::check_app_update(true);
    }

    let w = ui.as_weak();
    st.on_add_link({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let st = ui.global::<AppState>();
            let text = st.get_link_text().to_string();
            let n = with(|a| add_lines(a, &ui, &text)).unwrap_or(0);
            if n > 0 {
                st.set_link_text("".into());
                st.set_status(format!("Added {n}").into());
            } else if text.contains("http") {
                if !ui.global::<LibState>().get_dup_open() {
                    with(|a| toast(a, "Already in the queue"));
                }
            } else if !text.trim().is_empty() {
                st.invoke_search(text.into());
            }
        }
    });
    st.on_search({
        let w = w.clone();
        move |q| run_search(w.clone(), q.into(), 1)
    });
    st.on_search_next({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let st = ui.global::<AppState>();
            if st.get_search_more() && !st.get_search_busy() {
                run_search(
                    w.clone(),
                    st.get_search_q().into(),
                    st.get_search_page() + 1,
                );
            }
        }
    });
    st.on_search_prev({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let st = ui.global::<AppState>();
            if st.get_search_page() > 1 && !st.get_search_busy() {
                run_search(
                    w.clone(),
                    st.get_search_q().into(),
                    st.get_search_page() - 1,
                );
            }
        }
    });
    st.on_pick_result({
        let w = w.clone();
        move |n| {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                if let Some(u) = a.results.get(n as usize).cloned() {
                    add_lines(a, &ui, &u);
                }
                a.results.clear();
            });
            ui.global::<AppState>().set_sel(-1);
            ui.global::<AppState>().set_results(ModelRc::default());
            reset_search(&ui.global::<AppState>());
        }
    });
    st.on_paste({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                let st = ui.global::<AppState>();
                let cur = st.get_link_text();
                let sep = if cur.is_empty() || cur.ends_with('\n') { "" } else { "\n" };
                st.set_link_text(format!("{cur}{sep}{}\n", t.trim()).trim_start().into());
            }
        }
    });
    st.on_load_txt({
        let w = w.clone();
        move || {
            let w = w.clone();
            std::thread::spawn(move || {
                let Some(p) = system::pick_txt() else { return };
                let text = read_list(&p);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    let Some(text) = text else {
                        with(|a| toast(a, "Not a list file"));
                        return;
                    };
                    let n = with(|a| add_lines(a, &ui, &text)).unwrap_or(0);
                    ui.global::<AppState>()
                        .set_status(format!("Added {n} from file").into());
                });
            });
        }
    });
    ui.on_pick_dest({
        let w = w.clone();
        move || {
            let w = w.clone();
            std::thread::spawn(move || {
                let Some(p) = system::pick_folder() else {
                    return;
                };
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    let st = ui.global::<AppState>();
                    st.set_o_dest(p.into());
                    st.invoke_opts_changed();
                });
            });
        }
    });
    st.on_drop_files({
        let w = w.clone();
        move |d| {
            let Some(ui) = w.upgrade() else { return };
            let mut text = d.plain_text().map(|s| s.to_string()).unwrap_or_default();
            let mut bad = false;
            if let Ok(files) = d.file_paths() {
                for f in files {
                    match read_list(f) {
                        Some(t) => {
                            text.push('\n');
                            text.push_str(&t);
                        }
                        None => bad = true,
                    }
                }
            }
            let n = with(|a| add_lines(a, &ui, &text)).unwrap_or(0);
            if bad && n == 0 {
                with(|a| toast(a, "Not a list file"));
                return;
            }
            if n > 0 {
                ui.global::<AppState>()
                    .set_status(format!("Added {n} from drop").into());
            } else {
                with(|a| toast(a, "No valid links"));
            }
        }
    });
    st.on_start(|| {
        with(|a| {
            if a.entries.is_empty() {
                toast(a, "The queue is empty.");
            } else if a.exe.is_none() {
                toast(a, "yt-dlp was not found.");
            } else {
                a.running = true;
            }
        });
    });
    st.on_cancel_job(|i| {
        with(|a| a.cancel(i as usize));
    });
    st.on_pause_job(|i| {
        with(|a| a.pause(i as usize));
    });
    st.on_retry_job(|i| {
        with(|a| a.retry(i as usize));
    });
    st.on_trash_job(|i| {
        with(|a| a.trash(i as usize));
    });
    st.on_toggle_sel(|i| {
        with(|a| a.toggle_sel(i as usize));
    });
    st.on_sel_all(|| {
        with(|a| a.set_sel(true));
    });
    st.on_sel_none(|| {
        with(|a| a.set_sel(false));
    });
    st.on_sel_exit(|| {
        with(|a| a.exit_sel());
    });
    st.on_bulk_pause(|| {
        with(|a| a.bulk_pause(false));
    });
    st.on_bulk_resume(|| {
        with(|a| a.bulk_pause(true));
    });
    st.on_bulk_retry(|| {
        with(|a| a.bulk_retry());
    });
    st.on_bulk_remove(|| {
        with(|a| a.bulk_remove());
    });
    st.on_pause_all(|| {
        with(|a| a.pause_all());
    });
    st.on_cancel_all({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                shell::cancel_all(&ui);
            }
        }
    });
    st.on_play_chime(|| {
        with(|a| system::play_chime(&a.data.chime, true));
    });
    st.on_click_sound(|| {
        with(|a| {
            if a.data.extra.get("ui_sounds").and_then(|v| v.as_bool()) == Some(true) {
                system::play_click(&a.data.chime);
            }
        });
    });
    st.on_open_path(|p| open(Path::new(p.as_str())));
    st.on_open_file(|p| open_file(&p, false));
    st.on_reveal(|p| open_file(&p, true));
    st.on_open_dest({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                let d = PathBuf::from(ui.global::<AppState>().get_o_dest().as_str());
                let _ = std::fs::create_dir_all(&d);
                open(&d);
            }
        }
    });
    st.on_opts_changed({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                let was = a.data.opts.shutdown;
                opts::collect(&ui, &mut a.data);
                if was && !a.data.opts.shutdown {
                    system::cancel_shutdown();
                }
                let _ = store::save(&a.dir, &a.data);
            });
        }
    });
    st.on_theme_changed({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            opts::set_theme(&ui, i);
            with(|a| {
                opts::collect(&ui, &mut a.data);
                let _ = store::save(&a.dir, &a.data);
            });
        }
    });
    st.on_save_preset({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                opts::collect(&ui, &mut a.data);
                opts::save_preset(&ui, a);
                let _ = store::save(&a.dir, &a.data);
                toast(a, "Preset saved.");
            });
        }
    });
    st.on_load_preset({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                opts::load_preset(&ui, a, i as usize);
                toast(a, "Preset loaded.");
            });
        }
    });
    st.on_delete_preset({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                if (i as usize) < a.data.presets.len() {
                    a.data.presets.remove(i as usize);
                }
                opts::show_presets(&ui, a);
                let _ = store::save(&a.dir, &a.data);
            });
        }
    });
    st.on_export_csv(|| {
        with(|a| {
            let p = store::downloads_dir().join("mediagrab_history.csv");
            let msg = match system::export_csv(&a.data.history, &p) {
                Ok(p) => format!("Saved {}", p.display()),
                Err(e) => format!("Export failed: {e}"),
            };
            toast(a, &msg);
        });
    });
    st.on_share({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            // History is an editable file: share only files that sit under the download folder.
            let dest = ui.global::<AppState>().get_o_dest();
            with(|a| {
                let root = if dest.is_empty() { store::downloads_dir() } else { PathBuf::from(dest.as_str()) };
                let paths = share::files_under(a.data.history.iter().map(|h| PathBuf::from(&h.path)), &root, 20);
                if paths.is_empty() {
                    return toast(a, "Nothing to share yet.");
                }
                match share::share_files(&paths) {
                    Ok((srv, url)) => {
                        let st = ui.global::<AppState>();
                        st.set_qr(opts::qr_image(&url));
                        st.set_share_url(url.into());
                        st.set_share_open(true);
                        a.share = Some(srv);
                    }
                    Err(e) => toast(a, &format!("Share failed: {e}")),
                }
            });
        }
    });
    st.on_close_share({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                ui.global::<AppState>().set_share_open(false);
            }
            with(|a| a.share = None);
        }
    });
    st.on_update_ytdlp({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            match with(|a| a.exe.clone()).flatten() {
                Some(exe) if !ui.global::<AppState>().get_updating() => {
                    ui.global::<AppState>().set_updating(true);
                    app::update_ytdlp(exe);
                }
                Some(_) => {}
                None => {
                    with(|a| toast(a, "yt-dlp was not found."));
                }
            }
        }
    });
    st.on_channels({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let text = ui.global::<AppState>().get_link_text().trim().to_string();
            let (exe, chans, ck) = with(|a| {
                if ytdlp::is_web_url(&text)
                    && !a.data.channels.iter().any(|c| c.as_str() == Some(&text))
                {
                    a.data.channels.push(text.clone().into());
                    let _ = store::save(&a.dir, &a.data);
                    toast(a, "Channel followed.");
                }
                (
                    a.exe.clone(),
                    a.data
                        .channels
                        .iter()
                        .filter_map(|c| c.as_str().map(String::from))
                        .collect::<Vec<_>>(),
                    a.data.opts.cookies.clone(),
                )
            })
            .unwrap_or_default();
            if ytdlp::is_web_url(&text) {
                ui.global::<AppState>().set_link_text("".into());
                return;
            }
            let Some(exe) = exe else {
                with(|a| toast(a, "yt-dlp was not found."));
                return;
            };
            if chans.is_empty() {
                with(|a| toast(a, "Paste a channel link, then press Channels to follow it."));
                return;
            }
            let st = ui.global::<AppState>();
            st.set_status(format!("Checking {} channels...", chans.len()).into());
            st.set_results(ModelRc::default());
            st.set_search_busy(true);
            let w = w.clone();
            let id = SEARCH_ID.fetch_add(1, SeqCst) + 1;
            std::thread::spawn(move || {
                let items: Vec<_> = chans
                    .iter()
                    .flat_map(|c| ytdlp::channel_latest(&exe, c, 8, &ck))
                    .collect();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    if SEARCH_ID.load(SeqCst) != id {
                        return;
                    }
                    let w = ui.as_weak();
                    let rows: Vec<ResultItem> = items
                        .iter()
                        .map(|i| ResultItem {
                            id: video_id(&i.url).into(),
                            title: i.title.as_str().into(),
                            sub: SharedString::from("new"),
                            ..Default::default()
                        })
                        .collect();
                    with(|a| a.results = items.iter().map(|i| i.url.clone()).collect());
                    let st = ui.global::<AppState>();
                    st.set_status(
                        if rows.is_empty() {
                            "No followed channels, or no uploads."
                        } else {
                            ""
                        }
                        .into(),
                    );
                    st.set_sel(-1);
                    st.set_search_busy(false);
                    reset_search(&st);
                    let ids: Vec<String> = rows.iter().map(|r| r.id.to_string()).collect();
                    st.set_results(ModelRc::new(VecModel::from(rows)));
                    for (n, id) in ids.into_iter().enumerate() {
                        load_thumb(w.clone(), n, id);
                    }
                });
            });
        }
    });

    let tick = Timer::default();
    tick.start(TimerMode::Repeated, Duration::from_millis(100), || {
        with(|a| a.tick());
    });
    let clip = Timer::default();
    let wc = ui.as_weak();
    let was_on = std::cell::Cell::new(false);
    clip.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(ui) = wc.upgrade() else { return };
        let on = ui.global::<AppState>().get_clip_watch();
        let just_on = on && !was_on.replace(on);
        if !on {
            return;
        }
        let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) else {
            return;
        };
        if just_on {
            // The link already copied when the watch is switched on is not a new copy.
            with(|a| a.last_clip = t);
            return;
        }
        with(|a| {
            if t == a.last_clip {
                return;
            }
            // Every change counts, so copying the same link again after other text queues it.
            a.last_clip = t.clone();
            if t.trim().starts_with("http") {
                let n = add_lines(a, &ui, &t);
                if n > 0 {
                    toast(a, "Link queued from clipboard.");
                }
            }
        });
    });
    let _tray = tray::setup(&ui);
    ui.show()?;
    let r = slint::run_event_loop_until_quit();
    // Quit must not leave yt-dlp or ffmpeg running.
    with(|a| a.kill_all());
    r
}
