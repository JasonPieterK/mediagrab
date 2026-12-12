//! v0.3.0 shell glue: command palette, undo toast, job detail and move, look settings, window state.
use crate::app::{App, St};
use crate::{with, AppState, MainWindow, PalItem, Shell, Theme};
use mediagrab_core::cmd::Mode;
use mediagrab_core::store::{self, Win};
use slint::{ComponentHandle, ModelRc, PhysicalPosition, PhysicalSize, VecModel};
use std::cell::{Cell, RefCell};
use std::time::Duration;

const ACTIONS: [(&str, &str); 14] = [
    ("Download", "page:0"),
    ("Options", "page:1"),
    ("Queue", "page:2"),
    ("History", "page:3"),
    ("Theme dark", "theme:0"),
    ("Theme light", "theme:1"),
    ("Theme mocha", "theme:2"),
    ("Theme ocean", "theme:3"),
    ("Theme matcha", "theme:4"),
    ("Theme snow", "theme:5"),
    ("Theme sakura", "theme:6"),
    ("Update yt-dlp", "ytdlp"),
    ("Check for updates", "update"),
    ("Paste a link", "paste"),
];

/// Entries whose label holds every word of `q`, case-insensitive.
fn filter(q: &str) -> Vec<(&'static str, &'static str)> {
    let q = q.to_lowercase();
    ACTIONS
        .iter()
        .filter(|(l, _)| {
            let l = l.to_lowercase();
            q.split_whitespace().all(|w| l.contains(w))
        })
        .copied()
        .collect()
}

/// Keep the window on the virtual screen `(x, y, w, h)`.
fn clamp_win(win: (i32, i32, u32, u32), scr: (i32, i32, i32, i32)) -> (i32, i32, u32, u32) {
    let (sx, sy, sw, sh) = scr;
    let w = win.2.clamp(1, sw.max(1) as u32);
    let h = win.3.clamp(1, sh.max(1) as u32);
    let x = win.0.clamp(sx, (sx + sw - w as i32).max(sx));
    let y = win.1.clamp(sy, (sy + sh - h as i32).max(sy));
    (x, y, w, h)
}

#[cfg(windows)]
fn screen() -> Option<(i32, i32, i32, i32)> {
    #[link(name = "user32")]
    extern "system" {
        fn GetSystemMetrics(i: i32) -> i32;
    }
    // SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN
    let m = |i| unsafe { GetSystemMetrics(i) };
    let s = (m(76), m(77), m(78), m(79));
    (s.2 > 0 && s.3 > 0).then_some(s)
}
#[cfg(not(windows))]
fn screen() -> Option<(i32, i32, i32, i32)> {
    None
}

enum Undo {
    Hist(usize, store::Entry),
    Cancel(Vec<(String, Mode, String)>, bool),
}

thread_local! {
    static UNDO: RefCell<Option<Undo>> = const { RefCell::new(None) };
    static GEN: Cell<u32> = const { Cell::new(0) };
}

/// Show the undo toast for 6 s. A newer offer replaces an older one.
fn offer(ui: &MainWindow, msg: &str, u: Undo) {
    let sh = ui.global::<Shell>();
    sh.set_undo_text(msg.into());
    sh.set_undo_on(true);
    UNDO.with(|x| *x.borrow_mut() = Some(u));
    let g = GEN.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    let w = ui.as_weak();
    slint::Timer::single_shot(Duration::from_secs(6), move || {
        if GEN.with(Cell::get) != g {
            return;
        }
        UNDO.with(|x| x.borrow_mut().take());
        if let Some(u) = w.upgrade() {
            u.global::<Shell>().set_undo_on(false);
        }
    });
}

/// "Cancel all" with an undo offer. Running jobs restart from the start on undo.
pub fn cancel_all(ui: &MainWindow) {
    let snap = with(|a| {
        let v: Vec<_> = a
            .entries
            .iter()
            .filter(|e| matches!(e.st, St::Queued | St::Running | St::Error))
            .map(|e| (e.url.clone(), e.mode, e.quality.clone()))
            .collect();
        let run = a.running;
        a.cancel_all();
        (v, run)
    });
    if let Some((v, run)) = snap.filter(|(v, _)| !v.is_empty()) {
        offer(ui, "Queue cleared.", Undo::Cancel(v, run));
    }
}

fn move_job(a: &mut App, ui: &MainWindow, i: i32, d: i32) {
    let (i, j) = (i as usize, i + d);
    if j < 0 || j as usize >= a.entries.len() || i >= a.entries.len() {
        return;
    }
    a.entries.swap(i, j as usize);
    ui.global::<Shell>().set_job_sel(j);
    a.sync(ui);
}

/// Fill the detail panel for the selected job. Called from `App::sync`.
pub fn detail(a: &App, ui: &MainWindow) {
    let sh = ui.global::<Shell>();
    let i = sh.get_job_sel();
    if i < 0 {
        return;
    }
    let Some(e) = a.entries.get(i as usize) else {
        return sh.set_job_sel(-1);
    };
    let s = &e.snap;
    let mut l = vec![format!("Link: {}", e.url)];
    if !s.pos.is_empty() {
        l.push(format!("Item: {}", s.pos));
    }
    if s.attempts > 1 {
        l.push(format!("Attempts: {}", s.attempts));
    }
    if !s.err.is_empty() {
        l.push(format!("Error: {}", s.err));
    }
    l.extend(s.files.iter().map(|f| format!("Saved: {}", f.path)));
    // The size is read from disk once per selected job and file count, not on every tick.
    thread_local! { static SIZE: Cell<(i32, usize, u64)> = const { Cell::new((-1, 0, 0)) }; }
    let (ci, cn, cb) = SIZE.with(|c| c.get());
    let bytes = if (ci, cn) == (i, s.files.len()) {
        cb
    } else {
        let b: u64 = s.files.iter().filter_map(|f| std::fs::metadata(&f.path).ok()).map(|m| m.len()).sum();
        SIZE.with(|c| c.set((i, s.files.len(), b)));
        b
    };
    sh.set_det_lines(l.join("\n").into());
    sh.set_det_size(if bytes > 0 { crate::size_text(bytes) } else { "--".into() }.into());
}

pub fn apply_look(ui: &MainWindow, d: &store::Data) {
    let t = ui.global::<Theme>();
    t.set_accent_idx(d.accent.min(8) as i32);
    t.set_scale(if d.text_pct == 0 { 100 } else { d.text_pct.clamp(90, 125) } as f32 / 100.0);
}

fn restore_window(ui: &MainWindow, w: &Win) {
    if !w.set {
        return;
    }
    let (x, y, ww, hh) = match screen() {
        Some(s) => clamp_win((w.x, w.y, w.w, w.h), s),
        None => (w.x, w.y, w.w, w.h),
    };
    ui.window().set_size(PhysicalSize::new(ww, hh));
    ui.window().set_position(PhysicalPosition::new(x, y));
}

/// Wire the shell callbacks and restore the saved look, window and page.
pub fn init(ui: &MainWindow) {
    let sh = ui.global::<Shell>();
    let w = ui.as_weak();
    sh.on_pal_query({
        let w = w.clone();
        move |q| {
            let Some(ui) = w.upgrade() else { return };
            let items: Vec<PalItem> = filter(&q)
                .into_iter()
                .map(|(l, a)| PalItem { label: l.into(), action: a.into() })
                .collect();
            let sh = ui.global::<Shell>();
            sh.set_pal_sel(0);
            sh.set_pal_items(ModelRc::new(VecModel::from(items)));
        }
    });
    sh.on_pal_run({
        let w = w.clone();
        move |act| {
            let Some(ui) = w.upgrade() else { return };
            ui.global::<Shell>().set_pal_open(false);
            let st = ui.global::<AppState>();
            match act.split_once(':') {
                Some(("page", n)) => ui.global::<Shell>().set_goto_req(n.parse().unwrap_or(0)),
                Some(("theme", n)) => st.invoke_theme_changed(n.parse().unwrap_or(0)),
                _ => match act.as_str() {
                    "ytdlp" => st.invoke_update_ytdlp(),
                    "update" => st.invoke_check_update(),
                    "paste" => {
                        ui.global::<Shell>().set_goto_req(0);
                        st.invoke_paste();
                        st.set_paste_tick(st.get_paste_tick() + 1);
                    }
                    _ => {}
                },
            }
        }
    });
    sh.on_undo({
        let w = w.clone();
        move || {
            let (Some(ui), Some(u)) = (w.upgrade(), UNDO.with(|x| x.borrow_mut().take())) else {
                return;
            };
            ui.global::<Shell>().set_undo_on(false);
            with(|a| match u {
                Undo::Hist(i, e) => {
                    a.data.history.insert(i.min(a.data.history.len()), e);
                    save_data(a);
                    crate::refresh_history(&ui, a);
                }
                Undo::Cancel(v, run) => {
                    for (url, m, q) in v {
                        a.add(&url, m, q);
                    }
                    a.running = run;
                }
            });
        }
    });
    sh.on_move_job({
        let w = w.clone();
        move |i, d| {
            if let Some(ui) = w.upgrade() {
                with(|a| move_job(a, &ui, i, d));
            }
        }
    });
    sh.on_remove_hist({
        let w = w.clone();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            let e = with(|a| {
                let i = usize::try_from(i).ok().filter(|&i| i < a.data.history.len())?;
                let e = a.data.history.remove(i);
                save_data(a);
                crate::refresh_history(&ui, a);
                Some((i, e))
            })
            .flatten();
            if let Some((i, e)) = e {
                offer(&ui, "Removed from history.", Undo::Hist(i, e));
            }
        }
    });
    sh.on_look_changed({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let t = ui.global::<Theme>();
            with(|a| {
                a.data.accent = t.get_accent_idx().max(0) as u32;
                a.data.text_pct = (t.get_scale() * 100.0).round() as u32;
                save_data(a);
            });
        }
    });
    // The close handler lives in `tray::setup` (one handler only): it calls `save_window`.
    with(|a| {
        apply_look(ui, &a.data);
        restore_window(ui, &a.data.win);
        if a.data.win.set {
            ui.global::<AppState>().set_page(a.data.win.page.clamp(0, 3));
        }
    });
}

/// Remember window position, size and page, then save data. Called when the main window closes.
pub fn save_window(ui: &MainWindow) {
    with(|a| {
        let (p, s) = (ui.window().position(), ui.window().size());
        // A minimized window reports a far off position; keep the last good one.
        if p.x > -30000 {
            a.data.win = Win { set: true, x: p.x, y: p.y, w: s.width, h: s.height, page: 0 };
        }
        a.data.win.page = ui.global::<AppState>().get_page();
        save_data(a);
    });
}

/// Save `data.json`. A failed save shows a toast, so the user knows.
pub fn save_data(a: &App) {
    if let Err(e) = store::save(&a.dir, &a.data) {
        crate::toast(a, &format!("Could not save settings: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_matches_all_words() {
        assert_eq!(filter("").len(), ACTIONS.len());
        assert_eq!(filter("THEME oce"), vec![("Theme ocean", "theme:3")]);
        assert!(filter("zzz").is_empty());
    }

    #[test]
    fn clamp_keeps_window_on_screen() {
        let scr = (0, 0, 1920, 1080);
        assert_eq!(clamp_win((5000, 5000, 1100, 720), scr), (820, 360, 1100, 720));
        assert_eq!(clamp_win((-400, -50, 3000, 2000), scr), (0, 0, 1920, 1080));
        assert_eq!(clamp_win((-1500, 10, 800, 600), (-1920, 0, 3840, 1080)), (-1500, 10, 800, 600));
    }
}
