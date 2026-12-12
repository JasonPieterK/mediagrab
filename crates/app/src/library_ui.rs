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
