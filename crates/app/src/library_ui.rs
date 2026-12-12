//! Glue for the Library features: history row actions, duplicate prompt, tag editor.
use crate::app::App;
use crate::{toast, with, LibState, MainWindow};
use mediagrab_core::cmd::Mode;
use mediagrab_core::store::FileRec;
use mediagrab_core::{library, tags};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

struct Dup {
    url: String,
    mode: Mode,
    quality: String,
    date: String,
    path: String,
}

#[derive(Default)]
struct Pending {
    dups: VecDeque<Dup>,
    tags: VecDeque<PathBuf>,
    ffmpeg: Option<PathBuf>,
    /// Links to download even if the skip archive knows them.
    force: HashSet<String>,
}

thread_local! { static ST: RefCell<Pending> = RefCell::default(); }

/// True once for a link the user chose to download again.
pub fn take_force(url: &str) -> bool {
    ST.with(|s| s.borrow_mut().force.remove(url))
}

/// Queue the link, or ask first when history already has it. True = handled.
pub fn add(a: &mut App, ui: &MainWindow, url: &str, mode: Mode, quality: String) -> bool {
    let url = url.trim();
    if mediagrab_core::ytdlp::is_web_url(url) {
        if let Some(h) = library::find_dup(&a.data.history, url).map(|i| &a.data.history[i]) {
            let d = Dup {
                url: url.into(),
                mode,
                quality,
                date: h.date.clone(),
                path: h.path.clone(),
            };
            ST.with(|s| s.borrow_mut().dups.push_back(d));
            show_dup(ui);
            return true;
        }
    }
    crate::engine::route(a, url, mode, quality)
}

fn show_dup(ui: &MainWindow) {
    let lib = ui.global::<LibState>();
    if lib.get_dup_open() {
        return;
    }
    ST.with(|s| {
        if let Some(d) = s.borrow().dups.front() {
            lib.set_dup_msg(format!("Already downloaded on {}.", crate::day_text(&d.date)).into());
            lib.set_dup_has_file(Path::new(&d.path).is_file());
            lib.set_dup_open(true);
        }
    });
}

fn next_dup(ui: &MainWindow) -> Option<Dup> {
    ui.global::<LibState>().set_dup_open(false);
    let d = ST.with(|s| s.borrow_mut().dups.pop_front());
    show_dup(ui);
    d
}

pub fn template_preview(ui: &MainWindow) {
    let lib = ui.global::<LibState>();
    let p = lib.get_o_template();
    let (ok, err) = match p.trim() {
        "" => (String::new(), String::new()),
        t => match library::template_preview(t) {
            Ok(s) => (s, String::new()),
            Err(e) => (String::new(), e),
        },
    };
    lib.set_tpl_preview(ok.into());
    lib.set_tpl_err(err.into());
}

/// Ask for tags of each finished music file.
pub fn queue_tags(a: &App, ui: &MainWindow, files: &[FileRec]) {
    let Some(ff) = a.exe.as_deref().and_then(tags::find_ffmpeg) else {
        return toast(a, "ffmpeg was not found, so tags cannot be edited.");
    };
    ST.with(|s| {
        let mut s = s.borrow_mut();
        s.ffmpeg = Some(ff);
        s.tags
            .extend(files.iter().map(|f| PathBuf::from(&f.path)).filter(|p| p.is_file()));
    });
    show_tag(ui);
}

fn show_tag(ui: &MainWindow) {
    let lib = ui.global::<LibState>();
    if lib.get_tag_open() {
        return;
    }
    let Some((path, ff)) = ST.with(|s| {
        let s = s.borrow();
        s.tags.front().cloned().zip(s.ffmpeg.clone())
    }) else {
        return;
    };
    // Open at once with the file name as title; ffmpeg reads the real tags off the UI thread.
    let name: String = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stem: String = path.file_stem().map(|s| s.to_string_lossy().into()).unwrap_or_default();
    lib.set_tag_file(name.as_str().into());
    lib.set_tag_cover_ok(tags::cover_ok(&path.to_string_lossy()));
    lib.set_tag_title(stem.as_str().into());
    lib.set_tag_artist("".into());
    lib.set_tag_album("".into());
    lib.set_tag_cover("".into());
    lib.set_tag_open(true);
    let w = ui.as_weak();
    std::thread::spawn(move || {
        let t = tags::read_tags(&ff, &path);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = w.upgrade() else { return };
            let lib = ui.global::<LibState>();
            // Skip when the dialog moved on to another file.
            if !lib.get_tag_open() || lib.get_tag_file() != name.as_str() {
                return;
            }
            if !t.title.is_empty() {
                lib.set_tag_title(t.title.into());
            }
            lib.set_tag_artist(t.artist.into());
            lib.set_tag_album(t.album.into());
        });
    });
}

fn next_tag(ui: &MainWindow) -> Option<(PathBuf, Option<PathBuf>)> {
    ui.global::<LibState>().set_tag_open(false);
    let r = ST.with(|s| {
        let mut s = s.borrow_mut();
        s.tags.pop_front().map(|p| (p, s.ffmpeg.clone()))
    });
    show_tag(ui);
    r
}

pub fn init(ui: &MainWindow) {
    init_bulk(ui);
    let lib = ui.global::<LibState>();
    let w = ui.as_weak();
    lib.on_template_edited({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                template_preview(&ui);
            }
        }
    });
    lib.on_hist_changed({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                with(|a| crate::refresh_history(&ui, a));
            }
        }
    });
    lib.on_hist_remove({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                if (i as usize) < a.data.history.len() {
                    a.data.history.remove(i as usize);
                    crate::shell::save_data(a);
                    crate::refresh_history(&ui, a);
                    toast(a, "Removed from the list. The file stays on disk.");
                }
            });
        }
    });
    lib.on_hist_again(|i| {
        with(|a| {
            let Some(e) = a.data.history.get(i as usize).cloned() else { return };
            let Some(mode) = library::mode_from_str(&e.fmt) else {
                return toast(a, "Unknown format.");
            };
            if a.add(&e.url, mode, String::new()) {
                ST.with(|s| s.borrow_mut().force.insert(e.url.trim().into()));
                toast(a, "Added to the queue.");
            } else {
                toast(a, "That link is already in the queue.");
            }
        });
    });
    lib.on_dup_skip({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                next_dup(&ui);
            }
        }
    });
    lib.on_dup_open_file({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            if let Some(d) = next_dup(&ui) {
                crate::open_file(&d.path, false);
            }
        }
    });
    lib.on_dup_again({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let Some(d) = next_dup(&ui) else { return };
            with(|a| {
                if a.add(&d.url, d.mode, d.quality) {
                    ST.with(|s| s.borrow_mut().force.insert(d.url));
                    toast(a, "Added to the queue.");
                }
            });
        }
    });
    lib.on_tag_skip({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                next_tag(&ui);
            }
        }
    });
    lib.on_tag_pick_cover({
        let w = w.clone();
        move || {
            let w = w.clone();
            std::thread::spawn(move || {
                let Some(p) = tags::pick_image() else { return };
                let _ = w.upgrade_in_event_loop(move |ui| ui.global::<LibState>().set_tag_cover(p.into()));
            });
        }
    });
    lib.on_tag_save({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let lib = ui.global::<LibState>();
            let t = tags::Tags {
                title: lib.get_tag_title().trim().into(),
                artist: lib.get_tag_artist().trim().into(),
                album: lib.get_tag_album().trim().into(),
            };
            let cover = Some(lib.get_tag_cover().to_string()).filter(|c| !c.is_empty());
            let Some((path, Some(ff))) = next_tag(&ui) else { return };
            std::thread::spawn(move || {
                let r = tags::write_tags(&ff, &path, &t, cover.as_deref());
                let _ = slint::invoke_from_event_loop(move || {
                    with(|a| match r {
                        Ok(()) => toast(a, "Tags saved."),
                        Err(e) => toast(a, &format!("Tags not saved: {e}")),
                    });
                });
            });
        }
    });
}

thread_local! {
    /// Ticked history rows, by file path, so ticks survive a filter change or a list refresh.
    static HSEL: RefCell<HashSet<String>> = RefCell::default();
    /// Bumped on every selection change; a 4 s timer only disarms its own arming.
    static ARM: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub fn hist_picked(path: &str) -> bool {
    HSEL.with(|s| s.borrow().contains(path))
}

/// History indexes of the ticked rows that the filter shows.
fn hist_idx(ui: &MainWindow) -> Vec<usize> {
    use slint::Model;
    let m = ui.global::<crate::AppState>().get_hist();
    m.iter().filter(|h| h.sel).map(|h| h.idx as usize).collect()
}

/// Selection changed: drop the delete arming and redraw.
fn hist_sel_changed(ui: &MainWindow, a: &App) {
    ARM.with(|g| g.set(g.get() + 1));
    ui.global::<LibState>().set_hist_arm(false);
    crate::refresh_history(ui, a);
}

fn hist_shown_paths(ui: &MainWindow) -> Vec<String> {
    use slint::Model;
    ui.global::<crate::AppState>().get_hist().iter().map(|h| h.path.to_string()).collect()
}

/// Wire the History bulk manager.
fn init_bulk(ui: &MainWindow) {
    let lib = ui.global::<LibState>();
    let w = ui.as_weak();
    lib.on_hist_toggle({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                let Some(p) = a.data.history.get(i as usize).map(|h| h.path.clone()) else { return };
                HSEL.with(|s| {
                    let mut s = s.borrow_mut();
                    if !s.remove(&p) {
                        s.insert(p);
                    }
                });
                hist_sel_changed(&ui, a);
            });
        }
    });
    for all in [true, false] {
        let w = w.clone();
        let f = move || {
            let Some(ui) = w.upgrade() else { return };
            let paths = hist_shown_paths(&ui);
            HSEL.with(|s| {
                let mut s = s.borrow_mut();
                for p in paths {
                    if all {
                        s.insert(p);
                    } else {
                        s.remove(&p);
                    }
                }
            });
            with(|a| hist_sel_changed(&ui, a));
        };
        if all {
            lib.on_hist_sel_all(f);
        } else {
            lib.on_hist_sel_none(f);
        }
    }
    lib.on_hist_sel_exit({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            HSEL.with(|s| s.borrow_mut().clear());
            ui.global::<LibState>().set_hist_sel_mode(false);
            with(|a| hist_sel_changed(&ui, a));
        }
    });
    lib.on_hist_open_sel({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            with(|a| match hist_idx(&ui).first().and_then(|&i| a.data.history.get(i)) {
                Some(h) => crate::open_file(&h.path, true),
                None => toast(a, "Select a file first."),
            });
        }
    });
    lib.on_hist_redo_sel({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                let list: Vec<_> = hist_idx(&ui).into_iter().filter_map(|i| a.data.history.get(i).cloned()).collect();
                let mut n = 0;
                for e in &list {
                    let Some(mode) = library::mode_from_str(&e.fmt) else { continue };
                    if a.add(&e.url, mode, String::new()) {
                        ST.with(|s| s.borrow_mut().force.insert(e.url.trim().into()));
                        n += 1;
                    }
                }
                toast(a, &match (n, list.len()) {
                    (0, 0) => "Select a file first.".to_string(),
                    (0, _) => "Nothing added. Those links are already queued.".to_string(),
                    (n, _) => format!("Added {n} to the queue."),
                });
            });
        }
    });
    lib.on_hist_remove_sel({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            with(|a| {
                let n = drop_hist(a, hist_idx(&ui));
                hist_sel_changed(&ui, a);
                toast(a, &if n == 0 { "Select a file first.".to_string() } else { format!("Removed {n} from history. The files stay on disk.") });
            });
        }
    });
    lib.on_hist_delete_sel({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let lib = ui.global::<LibState>();
            let idx = hist_idx(&ui);
            if idx.is_empty() {
                return with(|a| toast(a, "Select a file first.")).unwrap_or(());
            }
            if !lib.get_hist_arm() {
                // First click: arm for 4 s.
                let g = ARM.with(|g| {
                    g.set(g.get() + 1);
                    g.get()
                });
                lib.set_hist_arm(true);
                let w = w.clone();
                slint::Timer::single_shot(std::time::Duration::from_secs(4), move || {
                    if let Some(ui) = w.upgrade().filter(|_| ARM.with(|x| x.get()) == g) {
                        ui.global::<LibState>().set_hist_arm(false);
                    }
                });
                return;
            }
            with(|a| {
                let dest = ui.global::<crate::AppState>().get_o_dest();
                let root = if dest.is_empty() { mediagrab_core::store::downloads_dir() } else { PathBuf::from(dest.as_str()) };
                let (n, skipped) = delete_files(a, &idx, &root);
                hist_sel_changed(&ui, a);
                let mut m = format!("Deleted {n} file(s).");
                if skipped > 0 {
                    m += &format!(" Kept {skipped} outside the download folder.");
                }
                toast(a, &m);
            });
        }
    });
}

/// Remove history rows `idx` (the files stay). Returns how many went.
fn drop_hist(a: &mut App, mut idx: Vec<usize>) -> usize {
    idx.sort_unstable();
    idx.dedup();
    let mut n = 0;
    for &i in idx.iter().rev() {
        if i < a.data.history.len() {
            let p = a.data.history.remove(i).path;
            HSEL.with(|s| s.borrow_mut().remove(&p));
            n += 1;
        }
    }
    if n > 0 {
        crate::shell::save_data(a);
    }
    n
}

/// Delete the files of history rows `idx`. Only files inside `root` are touched (same check as sharing).
/// Rows whose file is gone or deleted leave the history. Returns (deleted, kept outside root).
fn delete_files(a: &mut App, idx: &[usize], root: &Path) -> (usize, usize) {
    let (mut done, mut skipped, mut drop) = (0, 0, vec![]);
    for &i in idx {
        let Some(h) = a.data.history.get(i) else { continue };
        let p = PathBuf::from(&h.path);
        if !p.exists() {
            drop.push(i);
        } else if mediagrab_core::share::files_under(std::iter::once(p.clone()), root, 1).is_empty() {
            skipped += 1;
        } else if std::fs::remove_file(&p).is_ok() {
            done += 1;
            drop.push(i);
        }
    }
    drop_hist(a, drop);
    (done, skipped)
}
