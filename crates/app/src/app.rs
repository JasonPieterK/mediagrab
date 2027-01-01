//! Queue and state glue. One `App` lives on the UI thread; threads reach it through `invoke_from_event_loop`.
use crate::{AppState, JobItem, MainWindow};
use mediagrab_core::cmd::{dup_key, is_playlist, Config, Mode};
use mediagrab_core::job::{Job, Snapshot};
use mediagrab_core::{store, system, ytdlp};
use slint::{ComponentHandle, Model, VecModel};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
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
    /// Title, channel and duration from `ytdlp::meta`, plus the thumbnail. Fetched once per entry.
    info: Option<ytdlp::Meta>,
    thumb: slint::Image,
    seen: bool,
    job: Option<Arc<Mutex<Job>>>,
    shared: Option<Arc<Mutex<Snapshot>>>,
    /// "Download again" was chosen. Kept so a manual retry skips the archive too.
    force: bool,
    gone: Option<Instant>,
    /// Ticked in bulk select mode.
    pick: bool,
}

pub struct App {
    pub ui: slint::Weak<MainWindow>,
    pub data: store::Data,
    pub dir: std::path::PathBuf,
    pub exe: Option<String>,
    pub entries: Vec<Entry>,
    pub model: Rc<VecModel<JobItem>>,
    pub running: bool,
    /// A job ended as Done since the queue last went idle. Gates the shutdown.
    pub done_ok: bool,
    pub results: Vec<String>,
    pub last_clip: String,
    pub share: Option<mediagrab_core::share::ShareServer>,
    pub toast_timer: slint::Timer,
    pub eng: crate::engine::Eng,
}

fn bps(e: &Entry) -> f64 {
    match e.st {
        St::Running if !e.snap.paused => e.snap.speeds.back().copied().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Move a file to the Recycle Bin (reversible). Errors are ignored: the row is removed either way.
fn recycle(p: &str) {
    use std::os::windows::process::CommandExt;
    let esc = p.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{esc}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
    );
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(0x0800_0000)
        .status();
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
                .any(|e| dup_key(&e.url) == dup_key(url) && !matches!(e.st, St::Cancelled | St::Done))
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
            info: None,
            thumb: slint::Image::default(),
            seen: false,
            job: None,
            shared: None,
            force: false,
            gone: None,
            pick: false,
        });
        self.model.push(JobItem::default());
        crate::engine::queued(self, url);
        if let Some(exe) = self.exe.clone() {
            fetch_info(exe, url.into(), self.data.opts.cookies.clone());
        }
        true
    }

    fn config(&self, e: &Entry) -> Config {
        let o = &self.data.opts;
        let dest = if o.dest.is_empty() {
            store::downloads_dir().display().to_string()
        } else {
            o.dest.clone()
        };
        let dest = self.eng.dest.get(&e.url).cloned().unwrap_or(dest);
        Config {
            opts: o.clone(),
            mode: e.mode,
            out_dir: dest,
            quality: e.quality.clone(),
            archive: store::archive_path(&self.dir, e.mode.as_str())
                .display()
                .to_string(),
            items: self.eng.items.clone(),
        }
    }

    fn start_job(&mut self, i: usize) {
        let Some(exe) = self.exe.clone() else { return };
        let cfg = self.config(&self.entries[i]);
        let e = &mut self.entries[i];
        e.force |= crate::library_ui::take_force(&e.url);
        let mut job = Job::new(&exe, &e.url, &cfg, e.force);
        if job.start().is_err() {
            e.st = St::Error;
            e.snap.err = "Could not start yt-dlp.".into();
            return;
        }
        e.shared = Some(job.shared());
        e.job = Some(Arc::new(Mutex::new(job)));
        e.st = St::Running;
    }

    /// Poll without blocking: a busy lock (pause or kill running) just waits for the next tick.
    fn poll_job(e: &Entry) -> bool {
        e.job
            .as_ref()
            .and_then(|j| j.try_lock().ok())
            .is_some_and(|mut j| j.poll())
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
            if Self::poll_job(e) {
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
                // Keep the open detail panel on the same job when a row above it goes.
                let sh = ui.global::<crate::Shell>();
                let sel = sh.get_job_sel();
                if sel == i as i32 {
                    sh.set_job_sel(-1);
                } else if sel > i as i32 {
                    sh.set_job_sel(sel - 1);
                }
            } else {
                i += 1;
            }
        }
        if self.running {
            let cap = self.data.opts.parallel.max(1) as usize;
            let busy = self.entries.iter().filter(|e| e.st == St::Running).count();
            let next: Vec<usize> = (0..self.entries.len())
                .filter(|&i| {
                    self.entries[i].st == St::Queued
                        && !self.eng.resolving.iter().any(|r| r.0 == self.entries[i].url)
                })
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
                if self.data.opts.shutdown && std::mem::take(&mut self.done_ok) {
                    system::schedule_shutdown(60);
                    crate::toast(
                        self,
                        "PC shuts down in 60 s. Turn off the switch on the Queue page to cancel.",
                    );
                }
            }
        }
        crate::engine::tick(self);
        self.sync(&ui);
    }

    fn finish(&mut self, i: usize, ui: &MainWindow) {
        let e = &mut self.entries[i];
        if let Some(s) = &e.shared {
            e.snap = lock(s).clone();
        }
        e.st = if e.snap.ok { St::Done } else { St::Error };
        if e.st == St::Done {
            // Error keeps them: a retry needs the folder and items.
            self.eng.items.remove(&e.url);
            self.eng.dest.remove(&e.url);
        }
        self.done_ok |= e.st == St::Done;
        let (ok, snap, mode, url) = (e.snap.ok, e.snap.clone(), e.mode, e.url.clone());
        let playlists = u64::from(is_playlist(&url) && self.data.opts.playlist);
        // A playlist with one private video fails, but its other files are saved.
        if !snap.files.is_empty() {
            store::record(
                &self.dir,
                &mut self.data,
                &snap.files,
                mode.as_str(),
                playlists,
            );
            if mode == Mode::Mp4 && self.data.opts.subs.burn && !self.data.opts.subs.lang.is_empty()
            {
                let paths = snap.files.iter().map(|f| f.path.clone()).collect();
                crate::engine::burn(self.exe.clone(), paths);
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
            if self.data.opts.edit_tags && mode.is_audio() {
                crate::library_ui::queue_tags(self, ui, &snap.files);
            }
            crate::refresh_history(ui, self);
        }
        system::play_chime(&self.data.chime, ok);
        let msg = if ok {
            format!("Done: {}", snap.title)
        } else {
            format!("Failed: {}", snap.title)
        };
        if self.ui.upgrade().is_some_and(|u| !u.window().is_visible()) {
            let m = msg.clone();
            std::thread::spawn(move || system::toast(&m));
        }
        crate::toast(self, &msg);
    }

    /// `live` = rows moving data, `top` = the fastest speed. Both computed once per sync.
    fn item(&self, e: &Entry, live: usize, top: f64) -> JobItem {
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
            _ => match &e.info {
                Some(m) => [label.as_str(), &m.channel, &m.dur]
                    .iter()
                    .filter(|t| !t.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" · "),
                None => label,
            },
        };
        JobItem {
            title: s.title.as_str().into(),
            sub: sub.into(),
            host: host(&e.url).into(),
            url: e.url.as_str().into(),
            thumb: e.thumb.clone(),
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
            fast: live > 1 && bps(e) >= top,
            sel: e.pick,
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
        let live = self.entries.iter().filter(|e| bps(e) > 0.0).count();
        let top = self.entries.iter().map(bps).fold(0.0, f64::max);
        for (i, e) in self.entries.iter().enumerate() {
            let it = self.item(e, live, top);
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
        st.set_n_sel(n(&|e| e.pick && e.gone.is_none()));
        st.set_running(self.running);
        crate::shell::detail(self, ui);
    }

    fn remove(&mut self, i: usize) {
        let Some(e) = self.entries.get_mut(i) else {
            return;
        };
        if e.st == St::Running {
            if let Some(j) = e.job.clone() {
                // Off the UI thread: the poll thread may hold the lock while pipes drain.
                std::thread::spawn(move || lock(&j).kill());
            }
        }
        e.st = St::Cancelled;
        e.gone = Some(Instant::now());
        self.eng.items.remove(&e.url);
        self.eng.dest.remove(&e.url);
    }

    pub fn cancel(&mut self, i: usize) {
        self.remove(i);
        // Cancelling the last job ends the run without a shutdown.
        if !self.entries.iter().any(|e| matches!(e.st, St::Queued | St::Running)) {
            self.running = false;
            self.done_ok = false;
        }
    }
    /// Send the saved file of row `i` to the Recycle Bin, then drop the row.
    pub fn trash(&mut self, i: usize) {
        let path = self.entries.get(i).and_then(|e| e.snap.files.first()).map(|f| f.path.clone());
        if let Some(p) = path {
            recycle(&p);
        }
        self.remove(i);
        self.sync_now();
    }
    pub fn cancel_all(&mut self) {
        for i in 0..self.entries.len() {
            if self.entries[i].gone.is_none() {
                self.remove(i);
            }
        }
        self.running = false;
        self.done_ok = false;
    }
    pub fn pause(&mut self, i: usize) {
        if let Some(j) = self.entries.get(i).and_then(|e| e.job.clone()) {
            // A thread, so a busy lock delays the click but never drops it.
            std::thread::spawn(move || lock(&j).toggle_pause());
        }
    }
    /// Bulk select: tick or untick one row.
    pub fn toggle_sel(&mut self, i: usize) {
        if let Some(e) = self.entries.get_mut(i) {
            e.pick = !e.pick;
        }
        self.sync_now();
    }
    /// Tick every row that is not leaving, or clear all ticks.
    pub fn set_sel(&mut self, on: bool) {
        for e in &mut self.entries {
            e.pick = on && e.gone.is_none();
        }
        self.sync_now();
    }
    /// Leave select mode and drop all ticks.
    pub fn exit_sel(&mut self) {
        for e in &mut self.entries {
            e.pick = false;
        }
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<AppState>().set_sel_mode(false);
        }
        self.sync_now();
    }
    fn sync_now(&mut self) {
        if let Some(ui) = self.ui.upgrade() {
            self.sync(&ui);
        }
    }
    fn picked(&self, f: impl Fn(&Entry) -> bool) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| self.entries[i].pick && self.entries[i].gone.is_none() && f(&self.entries[i]))
            .collect()
    }
    /// Pause the ticked rows that run, or resume the ticked rows that are paused.
    pub fn bulk_pause(&mut self, resume: bool) {
        for i in self.picked(|e| e.st == St::Running && e.snap.paused == resume) {
            self.pause(i);
        }
    }
    pub fn bulk_retry(&mut self) {
        for i in self.picked(|e| e.st == St::Error) {
            self.retry(i);
        }
    }
    /// Cancel the ticked rows (running ones are killed) and remove them.
    pub fn bulk_remove(&mut self) {
        for i in self.picked(|_| true) {
            self.remove(i);
        }
        if !self.entries.iter().any(|e| matches!(e.st, St::Queued | St::Running) && e.gone.is_none()) {
            self.running = false;
            self.done_ok = false;
        }
        self.sync_now();
    }
    /// Pause only: rows that are already paused stay paused.
    pub fn pause_all(&mut self) {
        for i in 0..self.entries.len() {
            if self.entries[i].st == St::Running && !self.entries[i].snap.paused {
                self.pause(i);
            }
        }
    }
    /// App quit: stop every running yt-dlp tree (and its ffmpeg).
    pub fn kill_all(&mut self) {
        for e in self.entries.iter().filter(|e| e.st == St::Running) {
            if let Some(j) = &e.job {
                lock(j).kill();
            }
        }
    }
    /// Failed rows try again; done rows download again, past the skip archive.
    pub fn retry(&mut self, i: usize) {
        if let Some(e) = self.entries.get_mut(i).filter(|e| matches!(e.st, St::Error | St::Done)) {
            e.force |= e.st == St::Done;
            e.st = St::Queued;
            e.job = None;
            e.shared = None;
            e.snap = Snapshot {
                url: e.url.clone(),
                title: e.info.as_ref().map_or_else(|| host(&e.url), |m| m.title.clone()),
                speed: "--".into(),
                eta: "--".into(),
                ..Default::default()
            };
            self.running = true;
        }
    }
}

/// Row lookups wait here. Three workers run them, so a big paste does not start a hundred yt-dlp.
#[allow(clippy::type_complexity)]
static INFO: Mutex<(VecDeque<(String, String, String)>, usize)> = Mutex::new((VecDeque::new(), 0));

fn fetch_info(exe: String, url: String, cookies: String) {
    let mut g = lock(&INFO);
    g.0.push_back((exe, url, cookies));
    if g.1 < 3 {
        g.1 += 1;
        std::thread::spawn(|| loop {
            let job = {
                let mut g = lock(&INFO);
                match g.0.pop_front() {
                    Some(j) => j,
                    None => {
                        g.1 -= 1;
                        return;
                    }
                }
            };
            fetch_one(job.0, job.1, job.2);
        });
    }
}

/// Fetch title, channel, duration and thumbnail. On failure the row keeps the host text.
fn fetch_one(exe: String, url: String, cookies: String) {
    {
        let Some(m) = ytdlp::meta(&exe, &url, &cookies) else {
            return;
        };
        // Only YouTube ids have an i.ytimg.com thumbnail.
        let yt = host(&url).contains("youtu");
        let px = yt
            .then(|| image::load_from_memory(&ytdlp::thumbnail_bytes(&m.id)).ok())
            .flatten()
            .map(|img| {
                let rgb = img.to_rgb8();
                slint::SharedPixelBuffer::<slint::Rgb8Pixel>::clone_from_slice(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                )
            });
        let _ = slint::invoke_from_event_loop(move || {
            crate::with(|a| {
                let Some(e) = a.entries.iter_mut().find(|e| e.url == url && e.info.is_none()) else {
                    return;
                };
                // The job may already show the real title; only replace the host placeholder.
                if e.snap.title == host(&url) && !m.title.is_empty() {
                    e.snap.title = m.title.clone();
                }
                if let Some(px) = px {
                    e.thumb = slint::Image::from_rgb8(px);
                }
                e.info = Some(m);
                if let Some(ui) = a.ui.upgrade() {
                    a.sync(&ui);
                }
            });
        });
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
    if fake_update().is_some() {
        set_upd(|st| st.set_upd_version("9.9.9".into()));
        return;
    }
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
                        *RELEASE.lock().unwrap_or_else(|e| e.into_inner()) = Some(rel);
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
/// Demo hook: MEDIAGRAB_FAKE_UPDATE=1 (success) or =error. Never downloads or installs.
/// Works only with MEDIAGRAB_DEV=1, so a stray variable cannot fake an update for a user.
fn fake_update() -> Option<String> {
    crate::dev_env("MEDIAGRAB_FAKE_UPDATE")
}

/// Set when the banner asked to stop running downloads; the next click confirms.
static CONFIRMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn upd_stage(stage: &'static str, p: f32) {
    set_upd(move |st| {
        st.set_upd_stage(stage.into());
        st.set_upd_progress(p);
    });
}

/// Start the installer silently. Detached, so its `taskkill /T` on this app cannot reach the installer.
/// `/UPDATE` makes the installer start the new version when it is done.
fn spawn_installer(p: &std::path::Path) -> Result<std::process::Child, String> {
    let mut c = std::process::Command::new(p);
    c.args(["/S", "/UPDATE"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    c.spawn().map_err(|e| e.to_string())
}

pub fn install_app_update() {
    if let Some(mode) = fake_update() {
        set_upd(|st| {
            st.set_upd_busy(true);
            st.set_upd_msg("".into());
        });
        std::thread::spawn(move || {
            let ms = std::time::Duration::from_millis;
            for i in 0..=40 {
                let p = i as f32 / 40.0;
                if mode == "error" && p >= 0.6 {
                    upd_stage("error", p);
                    return set_upd(|st| {
                        st.set_upd_busy(false);
                        st.set_upd_msg("Fake failure at 60%.".into());
                    });
                }
                upd_stage("download", p);
                std::thread::sleep(ms(100));
            }
            upd_stage("verify", 1.0);
            std::thread::sleep(ms(1000));
            upd_stage("done", 1.0);
        });
        return;
    }
    if RELEASE.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        return;
    }
    let busy = crate::with(|a| a.entries.iter().any(|e| matches!(e.st, St::Queued | St::Running))).unwrap_or(false);
    if busy && !CONFIRMED.swap(true, SeqCst) {
        return set_upd(|st| {
            st.set_upd_stage("confirm".into());
            st.set_upd_msg("Downloads are running or queued. Stop them and install?".into());
        });
    }
    CONFIRMED.store(false, SeqCst);
    let Some(rel) = RELEASE.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    set_upd(|st| {
        st.set_upd_busy(true);
        st.set_upd_msg("".into());
        st.set_upd_stage("download".into());
        st.set_upd_progress(0.0);
    });
    std::thread::spawn(move || {
        // The small installer has no yt-dlp, ffmpeg or deno. Use the full one when any is missing.
        let full = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())).is_none_or(|d| {
            ["yt-dlp.exe", "ffmpeg.exe", "deno.exe"].iter().any(|f| !d.join(f).exists())
        });
        let pick = if full { rel.clone() } else { rel.clone().slim() };
        let res = mediagrab_core::update::download(&pick, |p| {
            // 100% means bytes are in; the SHA256 check runs next.
            upd_stage(if p >= 100 { "verify" } else { "download" }, p as f32 / 100.0)
        });
        match res.and_then(|p| {
            // Stop downloads only now, so a failed download costs the user nothing.
            let _ = slint::invoke_from_event_loop(|| {
                crate::with(|a| {
                    a.cancel_all();
                    let _ = store::save(&a.dir, &a.data);
                });
            });
            let mut child = spawn_installer(&p)?;
            upd_stage("done", 1.0);
            // Let the banner show "Restarting..." while an installer that fails at once reports its code.
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                match child.try_wait() {
                    Ok(Some(s)) if !s.success() => {
                        return Err(format!("The installer failed (code {}). This version is unchanged.", s.code().unwrap_or(-1)))
                    }
                    Ok(Some(_)) => break,
                    _ => {}
                }
            }
            Ok(())
        }) {
            Ok(()) => {
                let _ = slint::invoke_from_event_loop(|| {
                    crate::with(|a| {
                        let _ = store::save(&a.dir, &a.data);
                    });
                    let _ = slint::quit_event_loop();
                });
            }
            Err(e) => {
                *RELEASE.lock().unwrap_or_else(|e| e.into_inner()) = Some(rel);
                set_upd(move |st| {
                    st.set_upd_stage("error".into());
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
