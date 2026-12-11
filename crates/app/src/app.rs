//! Queue and state glue. One `App` lives on the UI thread; threads reach it through `invoke_from_event_loop`.
use crate::{AppState, JobItem, MainWindow};
use mediagrab_core::cmd::{is_playlist, Config, Mode};
use mediagrab_core::job::{Job, Snapshot};
use mediagrab_core::{store, system, ytdlp};
use slint::{ComponentHandle, Model, VecModel};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum St {
    Queued,
    Running,
    Done,
    Error,
    Cancelled,
}

pub struct Entry {
    pub url: String,
    pub mode: Mode,
    pub quality: String,
    pub st: St,
    pub snap: Snapshot,
    seen: bool,
    job: Option<Arc<Mutex<Job>>>,
    shared: Option<Arc<Mutex<Snapshot>>>,
    polling: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    gone: Option<Instant>,
}

pub struct App {
    pub ui: slint::Weak<MainWindow>,
    pub data: store::Data,
    pub dir: std::path::PathBuf,
    pub exe: Option<String>,
    pub entries: Vec<Entry>,
    pub model: Rc<VecModel<JobItem>>,
    pub running: bool,
    pub results: Vec<String>,
    pub last_clip: String,
    pub share: Option<mediagrab_core::share::ShareServer>,
    pub toast_timer: slint::Timer,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn host(url: &str) -> String {
    url.split("//")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or(url)
        .trim_start_matches("www.")
        .into()
}

impl App {
    pub fn add(&mut self, url: &str, mode: Mode, quality: String) -> bool {
        let url = url.trim();
        if !url.starts_with("http")
            || self
                .entries
                .iter()
                .any(|e| e.url == url && e.st != St::Cancelled)
        {
            return false;
        }
        let snap = Snapshot {
            url: url.into(),
            title: host(url),
            speed: "--".into(),
            eta: "--".into(),
            ..Default::default()
        };
        self.entries.push(Entry {
            url: url.into(),
            mode,
            quality,
            st: St::Queued,
            snap,
            seen: false,
            job: None,
            shared: None,
            polling: Arc::default(),
            done: Arc::default(),
            gone: None,
        });
        self.model.push(JobItem::default());
        true
    }

    fn config(&self, e: &Entry) -> Config {
        let o = &self.data.opts;
        let dest = if o.dest.is_empty() {
            store::downloads_dir().display().to_string()
        } else {
            o.dest.clone()
        };
        Config {
            opts: o.clone(),
            mode: e.mode,
            out_dir: dest,
            quality: e.quality.clone(),
            archive: store::archive_path(&self.dir, e.mode.as_str())
                .display()
                .to_string(),
            items: HashMap::new(),
        }
    }

    fn start_job(&mut self, i: usize) {
        let Some(exe) = self.exe.clone() else { return };
        let cfg = self.config(&self.entries[i]);
        let e = &mut self.entries[i];
        let mut job = Job::new(&exe, &e.url, &cfg, false);
        if job.start().is_err() {
            e.st = St::Error;
            e.snap.err = "Could not start yt-dlp.".into();
            return;
        }
        e.shared = Some(job.shared());
        e.job = Some(Arc::new(Mutex::new(job)));
        e.st = St::Running;
    }

    /// Poll off the UI thread: a retry sleeps one second.
    fn spawn_poll(e: &Entry) {
        let Some(job) = e.job.clone() else { return };
        if e.polling.swap(true, SeqCst) {
            return;
        }
        let (p, d) = (e.polling.clone(), e.done.clone());
        std::thread::spawn(move || {
            if lock(&job).poll() {
                d.store(true, SeqCst);
            }
            p.store(false, SeqCst);
        });
    }

    pub fn tick(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        for i in 0..self.entries.len() {
            let e = &mut self.entries[i];
            if e.st != St::Running {
                continue;
            }
            if let Some(s) = &e.shared {
                e.snap = lock(s).clone();
            }
            Self::spawn_poll(e);
            if e.done.load(SeqCst) {
                self.finish(i, &ui);
            }
        }
        let now = Instant::now();
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i]
                .gone
                .is_some_and(|t| now.duration_since(t) > Duration::from_millis(330))
            {
                self.entries.remove(i);
                self.model.remove(i);
            } else {
                i += 1;
            }
        }
        if self.running {
            let cap = self.data.opts.parallel.max(1) as usize;
            let busy = self.entries.iter().filter(|e| e.st == St::Running).count();
            let next: Vec<usize> = (0..self.entries.len())
                .filter(|&i| self.entries[i].st == St::Queued)
                .take(cap.saturating_sub(busy))
                .collect();
            for i in next {
                self.start_job(i);
            }
            if !self
                .entries
                .iter()
                .any(|e| matches!(e.st, St::Queued | St::Running))
            {
                self.running = false;
                let ok = |e: &Entry| e.st == St::Done;
                if self.entries.iter().any(ok) && self.entries.iter().all(|e| ok(e) || e.st == St::Cancelled) {
                    let st = ui.global::<AppState>();
                    st.set_done_tick(st.get_done_tick() + 1);
                }
                if self.data.opts.shutdown && !self.entries.is_empty() {
                    system::schedule_shutdown(60);
                    crate::toast(
                        self,
                        "PC shuts down in 60 s. Turn off the switch on the Queue page to cancel.",
                    );
                }
            }
        }
        self.sync(&ui);
    }

    fn finish(&mut self, i: usize, ui: &MainWindow) {
        let e = &mut self.entries[i];
        if let Some(s) = &e.shared {
            e.snap = lock(s).clone();
        }
        e.st = if e.snap.ok { St::Done } else { St::Error };
        let (ok, snap, mode, url) = (e.snap.ok, e.snap.clone(), e.mode, e.url.clone());
        let playlists = u64::from(is_playlist(&url) && self.data.opts.playlist);
        let mut badges = vec![];
        if ok && !snap.skipped {
            store::record(
                &self.dir,
                &mut self.data,
                &snap.files,
                mode.as_str(),
                playlists,
            );
            badges = mediagrab_core::badges::award(&mut self.data, store::local_hour());
            if !badges.is_empty() {
                let _ = store::save(&self.dir, &self.data);
            }
            if self.data.opts.lyrics && mode.is_audio() {
                let files = snap.files.clone();
                std::thread::spawn(move || {
                    for f in files {
                        mediagrab_core::lyrics::fetch_lyrics(
                            &f.title,
                            std::path::Path::new(&f.path),
                        );
                    }
                });
            }
            crate::refresh_history(ui, self);
        }
        system::play_chime(&self.data.chime, ok);
        let msg = if ok {
            let b = if badges.is_empty() { String::new() } else { format!(". Badge: {}", badges.join(", ")) };
            format!("Done: {}{b}", snap.title)
        } else {
            format!("Failed: {}", snap.title)
        };
        if self.ui.upgrade().is_some_and(|u| !u.window().is_visible()) {
            let m = msg.clone();
            std::thread::spawn(move || system::toast(&m));
        }
        crate::toast(self, &msg);
    }

    fn item(&self, e: &Entry) -> JobItem {
        let s = &e.snap;
        let (state, pct) = match e.st {
            St::Queued => ("queued", 0.0),
            St::Running => (if s.paused { "paused" } else { "running" }, s.pct),
            St::Done => ("done", 100.0),
            St::Error => ("error", s.pct),
            St::Cancelled => ("queued", 0.0),
        };
        let label = e.mode.as_str().to_uppercase();
        let sub = match e.st {
            St::Done if s.skipped => "Already saved".to_string(),
            St::Done => format!("Saved {} file(s)", s.files.len()),
            _ => format!("{label} - {}", host(&e.url)),
        };
        JobItem {
            title: s.title.as_str().into(),
            sub: sub.into(),
            pos: s.pos.as_str().into(),
            pct: pct as f32,
            speed: s.speed.as_str().into(),
            eta: s.eta.as_str().into(),
            err: s.err.as_str().into(),
            icon: (if e.mode == Mode::Mp4 {
                "film-strip"
            } else if e.mode == Mode::Gif {
                "gif"
            } else {
                "music-note"
            })
            .into(),
            state: state.into(),
            opened: e.seen,
            removing: e.gone.is_some(),
            path: match e.st {
                St::Done => s
                    .files
                    .first()
                    .map(|f| f.path.as_str())
                    .unwrap_or("")
                    .into(),
                _ => "".into(),
            },
        }
    }

    pub fn sync(&mut self, ui: &MainWindow) {
        for (i, e) in self.entries.iter().enumerate() {
            let it = self.item(e);
            if self.model.row_data(i).as_ref() != Some(&it) {
                self.model.set_row_data(i, it);
            }
        }
        for e in &mut self.entries {
            e.seen = true;
        }
        let n = |f: &dyn Fn(&Entry) -> bool| self.entries.iter().filter(|e| f(e)).count() as i32;
        let st = ui.global::<AppState>();
        st.set_n_running(n(&|e| e.st == St::Running && !e.snap.paused));
        st.set_n_paused(n(&|e| e.st == St::Running && e.snap.paused));
        st.set_n_failed(n(&|e| e.st == St::Error));
        st.set_running(self.running);
    }

    fn remove(&mut self, i: usize) {
        let Some(e) = self.entries.get_mut(i) else {
            return;
        };
        if e.st == St::Running {
            if let Some(j) = &e.job {
                lock(j).kill();
            }
            Self::spawn_poll(e);
        }
        e.st = St::Cancelled;
        e.gone = Some(Instant::now());
    }

    pub fn cancel(&mut self, i: usize) {
        self.remove(i);
    }
    pub fn cancel_all(&mut self) {
        for i in 0..self.entries.len() {
            if self.entries[i].gone.is_none() {
                self.remove(i);
            }
        }
        self.running = false;
    }
    pub fn pause(&mut self, i: usize) {
        if let Some(j) = self.entries.get(i).and_then(|e| e.job.as_ref()) {
            if let Ok(mut j) = j.try_lock() {
                j.toggle_pause();
            }
        }
    }
    pub fn pause_all(&mut self) {
        for i in 0..self.entries.len() {
            if self.entries[i].st == St::Running {
                self.pause(i);
            }
        }
    }
    pub fn retry(&mut self, i: usize) {
        if let Some(e) = self.entries.get_mut(i).filter(|e| e.st == St::Error) {
            e.st = St::Queued;
            e.job = None;
            e.shared = None;
            e.done = Arc::default();
            e.snap = Snapshot {
                url: e.url.clone(),
                title: host(&e.url),
                speed: "--".into(),
                eta: "--".into(),
                ..Default::default()
            };
            self.running = true;
        }
    }
}

static RELEASE: Mutex<Option<mediagrab_core::update::Release>> = Mutex::new(None);

fn set_upd(f: impl FnOnce(&AppState) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        crate::with(|a| {
            if let Some(ui) = a.ui.upgrade() {
                f(&ui.global::<AppState>());
            }
        });
    });
}

/// Check GitHub off the UI thread. `quiet` hides "up to date" and errors (startup check).
pub fn check_app_update(quiet: bool) {
    std::thread::spawn(move || {
        let r = mediagrab_core::update::check(env!("CARGO_PKG_VERSION"));
        let _ = slint::invoke_from_event_loop(move || {
            crate::with(|a| {
                let msg = match r {
                    Ok(Some(rel)) => {
                        if let Some(ui) = a.ui.upgrade() {
                            let st = ui.global::<AppState>();
                            st.set_upd_version(rel.version.as_str().into());
                            st.set_upd_msg("".into());
                        }
                        *RELEASE.lock().unwrap() = Some(rel);
                        return;
                    }
                    Ok(None) => "MediaGrab is up to date.".to_string(),
                    Err(e) => format!("Update check failed: {e}"),
                };
                if !quiet {
                    crate::toast(a, &msg);
                }
            });
        });
    });
}

/// Download, verify SHA256, then run the installer silently and quit.
pub fn install_app_update() {
    let Some(rel) = RELEASE.lock().unwrap().take() else {
        return;
    };
    set_upd(|st| {
        st.set_upd_busy(true);
        st.set_upd_msg("Downloading...".into());
    });
    std::thread::spawn(move || {
        let res = mediagrab_core::update::download(&rel, |p| {
            set_upd(move |st| st.set_upd_msg(format!("Downloading {p}%").into()))
        });
        match res.and_then(|p| {
            std::process::Command::new(p)
                .arg("/S")
                .spawn()
                .map_err(|e| e.to_string())
        }) {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                *RELEASE.lock().unwrap() = Some(rel);
                set_upd(move |st| {
                    st.set_upd_busy(false);
                    st.set_upd_msg(e.into());
                });
            }
        }
    });
}

pub fn update_ytdlp(exe: String) {
    std::thread::spawn(move || {
        let msg = ytdlp::update_ytdlp(&exe);
        let _ = slint::invoke_from_event_loop(move || {
            crate::with(|a| {
                if let Some(ui) = a.ui.upgrade() {
                    ui.global::<AppState>().set_updating(false);
                }
                crate::toast(a, &msg);
            });
        });
    });
}
