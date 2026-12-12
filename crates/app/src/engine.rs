//! Glue for the download engine screens: schedule, playlist picker, resume, channel presets, subtitle options.
use crate::app::{App, St};
use crate::{opts, toast, with, CpRow, EngineState, MainWindow, PlRow, MODES};
use mediagrab_core::cmd::{dup_key, is_playlist, Mode};
use mediagrab_core::engine::{self as ce, ChanPreset, Pending};
use mediagrab_core::subs::{SubOpts, AUDIO_LANGS, SUB_LANGS};
use mediagrab_core::{sched, store};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Eng {
    /// Playlist items per URL, like "1,3-5".
    pub items: HashMap<String, String>,
    /// Output folder per URL, from a channel preset.
    pub dest: HashMap<String, String>,
    /// Queued URLs whose channel preset is not looked up yet. These do not start.
    /// With the time each was queued: after 5 s the job starts without the preset.
    pub resolving: Vec<(String, Instant)>,
    /// Channel probes in flight, at most 3.
    res_busy: Vec<String>,
    picker: Option<(String, Mode, String)>,
    /// Rows of the open picker, same order as the dialog list.
    pick_items: Vec<ce::PlItem>,
    /// Playlist links that came in while the picker was open.
    pick_queue: VecDeque<(String, Mode, String)>,
    /// Bumped per picker. A late read for an older one is dropped.
    pick_id: u64,
    /// Set to kill the yt-dlp read of the open picker.
    pick_cancel: Arc<AtomicBool>,
    /// The resume offer is open: do not overwrite the saved unfinished list.
    prompt: bool,
    /// Start time reached, waiting for the conditions.
    due: bool,
    last: Option<Instant>,
    /// 0 never probed, 1 unmetered, 2 metered, 3 probe unavailable.
    meter: Arc<AtomicU8>,
    meter_busy: Arc<AtomicBool>,
    meter_at: Option<Instant>,
}

fn pos(list: &[&str], v: &str) -> i32 {
    list.iter().position(|x| *x == v).unwrap_or(0) as i32
}

pub fn apply_subs(ui: &MainWindow, s: &SubOpts) {
    let e = ui.global::<EngineState>();
    e.set_sub_lang(pos(&SUB_LANGS, &s.lang));
    e.set_sub_burn(s.burn);
    e.set_audio_lang(pos(&AUDIO_LANGS, &s.audio));
}

pub fn collect_subs(ui: &MainWindow) -> SubOpts {
    let e = ui.global::<EngineState>();
    SubOpts {
        lang: SUB_LANGS[e.get_sub_lang().clamp(0, 9) as usize].into(),
        burn: e.get_sub_burn(),
        audio: AUDIO_LANGS[e.get_audio_lang().clamp(0, 8) as usize].into(),
    }
}

fn save(a: &App) {
    let _ = store::save(&a.dir, &a.data);
}

/// Burn embedded subtitles into finished MP4 files, off the UI thread.
pub fn burn(exe: Option<String>, paths: Vec<String>) {
    let Some(exe) = exe else { return };
    std::thread::spawn(move || {
        for p in paths {
            mediagrab_core::subs::burn_in(&exe, &p);
        }
    });
}

/// Add one link. Playlists open the picker when playlist mode is on. False = not added.
pub fn route(a: &mut App, url: &str, mode: Mode, q: String) -> bool {
    let key = dup_key(url);
    let known = a
        .entries
        .iter()
        .any(|e| dup_key(&e.url) == key && e.st != St::Cancelled);
    if !known
        && url.starts_with("http")
        && is_playlist(url)
        && a.data.opts.playlist
        && a.exe.is_some()
    {
        if a.eng.picker.is_some() {
            // One dialog at a time: the next link opens after this one closes.
            if a.eng.picker.as_ref().is_none_or(|p| p.0 != url) && !a.eng.pick_queue.iter().any(|p| p.0 == url) {
                a.eng.pick_queue.push_back((url.into(), mode, q));
            }
        } else {
            open_picker(a, url, mode, q);
        }
        return true;
    }
    a.add(url, mode, q)
}

/// Called by `App::add` for every new job.
pub fn queued(a: &mut App, url: &str) {
    if !a.data.chan_presets.is_empty() && a.exe.is_some() {
        a.eng.resolving.push((url.into(), Instant::now()));
    }
}

fn open_picker(a: &mut App, url: &str, mode: Mode, q: String) {
    let (Some(exe), Some(ui)) = (a.exe.clone(), a.ui.upgrade()) else {
        return;
    };
    a.eng.picker = Some((url.into(), mode, q));
    a.eng.pick_items.clear();
    a.eng.pick_id += 1;
    let (id, cancel, cookies) = (a.eng.pick_id, Arc::new(AtomicBool::new(false)), a.data.opts.cookies.clone());
    a.eng.pick_cancel = cancel.clone();
    let e = ui.global::<EngineState>();
    e.set_pl_rows(ModelRc::default());
    e.set_pl_error("".into());
    e.set_pl_note("".into());
    e.set_pl_count("".into());
    e.set_pl_busy(true);
    e.set_pl_open(true);
    let url = url.to_string();
    std::thread::spawn(move || {
        let r = ce::fetch_playlist(&exe, &url, &cookies, &cancel);
        let _ = slint::invoke_from_event_loop(move || {
            with(|a| show_items(a, id, r));
        });
    });
}

fn show_items(a: &mut App, id: u64, r: Result<Vec<ce::PlItem>, String>) {
    let Some(url) = a.eng.picker.as_ref().map(|p| p.0.clone()).filter(|_| a.eng.pick_id == id) else {
        return;
    };
    let Some(ui) = a.ui.upgrade() else { return };
    let e = ui.global::<EngineState>();
    e.set_pl_busy(false);
    let items = match r {
        Ok(i) => i,
        // A failed read never queues the link: the user sees why and closes.
        Err(msg) => return e.set_pl_error(msg.into()),
    };
    let mut note = vec![];
    if ce::list_cap(&url).is_some_and(|c| items.len() >= c) {
        note.push(format!("Mix list: only the first {} items are read.", ce::MIX_CAP));
    }
    if items.len() > ce::ADD_CAP {
        note.push(format!("At most {} items are added at once, in list order.", ce::ADD_CAP));
    }
    e.set_pl_note(note.join(" ").into());
    let rows: Vec<PlRow> = items
        .iter()
        .map(|i| PlRow {
            title: i.title.as_str().into(),
            dur: i.dur.as_str().into(),
            on: true,
        })
        .collect();
    a.eng.pick_items = items;
    e.set_pl_rows(ModelRc::new(VecModel::from(rows)));
    count_text(&e);
}

fn count_text(e: &EngineState) {
    let m = e.get_pl_rows();
    let on = m.iter().filter(|r| r.on).count();
    e.set_pl_count(format!("{on} of {} selected", m.row_count()).into());
}

fn set_all(on: bool) -> impl Fn() {
    move || {
        with(|a| {
            let Some(ui) = a.ui.upgrade() else { return };
            let e = ui.global::<EngineState>();
            let m = e.get_pl_rows();
            for i in 0..m.row_count() {
                if let Some(mut r) = m.row_data(i) {
                    r.on = on;
                    m.set_row_data(i, r);
                }
            }
            count_text(&e);
        });
    }
}

fn confirm(a: &mut App) {
    let Some(ui) = a.ui.upgrade() else { return };
    let e = ui.global::<EngineState>();
    let sel: Vec<bool> = e.get_pl_rows().iter().map(|r| r.on).collect();
    if !sel.iter().any(|&x| x) {
        return toast(a, "Tick at least one item.");
    }
    let Some((url, mode, q)) = a.eng.picker.take() else {
        return;
    };
    e.set_pl_open(false);
    a.eng.items.remove(&url);
    // One row per ticked item, so a Mix list stays the same list.
    let ticked: Vec<String> = a
        .eng
        .pick_items
        .iter()
        .zip(&sel)
        .filter(|(_, &on)| on)
        .map(|(i, _)| i.url.clone())
        .collect();
    let over = ticked.len() > ce::ADD_CAP;
    let n = ticked
        .iter()
        .take(ce::ADD_CAP)
        .filter(|u| a.add(u, mode, q.clone()))
        .count();
    let tried = ticked.len().min(ce::ADD_CAP);
    let mut msg = match n {
        0 => "Nothing added. Those items are already queued.".to_string(),
        _ => format!("Added {n} items."),
    };
    if n > 0 && n < tried {
        msg += &format!(" {} were already queued.", tried - n);
    }
    if over {
        msg += &format!(" Limit is {} per add.", ce::ADD_CAP);
    }
    toast(a, &msg);
    open_next(a);
}

fn cancel_picker(a: &mut App) {
    a.eng.pick_cancel.store(true, SeqCst);
    a.eng.pick_id += 1;
    a.eng.picker = None;
    if let Some(ui) = a.ui.upgrade() {
        ui.global::<EngineState>().set_pl_open(false);
    }
    open_next(a);
}

/// Open the next waiting playlist link, if any.
fn open_next(a: &mut App) {
    while a.eng.picker.is_none() {
        let Some((u, m, q)) = a.eng.pick_queue.pop_front() else {
            break;
        };
        route(a, &u, m, q);
    }
}

fn sync_pending(a: &mut App) {
    if a.eng.prompt {
        return;
    }
    let cur: Vec<Pending> = a
        .entries
        .iter()
        .filter(|e| matches!(e.st, St::Queued | St::Running))
        .map(|e| Pending {
            url: e.url.clone(),
            mode: e.mode.as_str().into(),
            quality: e.quality.clone(),
            items: a.eng.items.get(&e.url).cloned().unwrap_or_default(),
        })
        .collect();
    if cur != a.data.pending {
        a.data.pending = cur;
        save(a);
    }
}

fn resume(a: &mut App) {
    let list = std::mem::take(&mut a.data.pending);
    a.eng.prompt = false;
    for p in list {
        if let Some(mode) = ce::mode_from_str(&p.mode) {
            if !p.items.is_empty() {
                a.eng.items.insert(p.url.clone(), p.items);
            }
            a.add(&p.url, mode, p.quality);
        }
    }
    a.running = !a.entries.is_empty() && a.exe.is_some();
    if let Some(ui) = a.ui.upgrade() {
        ui.global::<EngineState>().set_resume_open(false);
    }
}

fn dismiss_resume(a: &mut App) {
    a.eng.prompt = false;
    a.data.pending.clear();
    save(a);
    if let Some(ui) = a.ui.upgrade() {
        ui.global::<EngineState>().set_resume_open(false);
    }
}

fn resolve_next(a: &mut App) {
    let now = Instant::now();
    // Drop cancelled URLs and URLs that waited 5 s: those jobs start without the preset.
    let ents = &a.entries;
    a.eng.resolving.retain(|(u, t)| {
        now.duration_since(*t) < Duration::from_secs(5)
            && ents.iter().any(|e| e.url == *u && e.st == St::Queued)
    });
    let Some(exe) = a.exe.clone() else {
        a.eng.resolving.clear();
        return;
    };
    while a.eng.res_busy.len() < 3 {
        let Some(url) = a
            .eng
            .resolving
            .iter()
            .map(|r| r.0.clone())
            .find(|u| !a.eng.res_busy.contains(u))
        else {
            break;
        };
        a.eng.res_busy.push(url.clone());
        let (exe, ck) = (exe.clone(), a.data.opts.cookies.clone());
        std::thread::spawn(move || {
            let r = ce::probe_channel(&exe, &url, &ck);
            let _ = slint::invoke_from_event_loop(move || {
                with(|a| {
                    a.eng.res_busy.retain(|u| *u != url);
                    a.eng.resolving.retain(|r| r.0 != url);
                    if let Some((id, _)) = r {
                        apply_preset(a, &url, &id);
                    }
                });
            });
        });
    }
}

fn apply_preset(a: &mut App, url: &str, id: &str) {
    let Some(p) = a.data.chan_presets.iter().find(|p| p.id == id).cloned() else {
        return;
    };
    let Some(mode) = ce::mode_from_str(&p.mode) else {
        return;
    };
    if let Some(e) = a
        .entries
        .iter_mut()
        .find(|e| e.url == url && e.st == St::Queued)
    {
        e.mode = mode;
        e.quality = p.quality;
        if !p.dest.is_empty() {
            a.eng.dest.insert(url.into(), p.dest);
        }
        toast(a, &format!("Preset applied: {}", p.name));
    }
}

fn show_presets(ui: &MainWindow, a: &App) {
    let rows: Vec<CpRow> = a
        .data
        .chan_presets
        .iter()
        .map(|p| CpRow {
            name: p.name.as_str().into(),
            desc: format!(
                "{} {}{}",
                p.mode.to_uppercase(),
                if p.quality.is_empty() {
                    "best"
                } else {
                    &p.quality
                },
                if p.dest.is_empty() {
                    String::new()
                } else {
                    format!(", {}", p.dest)
                }
            )
            .into(),
        })
        .collect();
    ui.global::<EngineState>()
        .set_cp_rows(ModelRc::new(VecModel::from(rows)));
}

fn save_channel_preset(w: slint::Weak<MainWindow>) {
    let Some(ui) = w.upgrade() else { return };
    let st = ui.global::<crate::AppState>();
    let link = st
        .get_link_text()
        .split_whitespace()
        .find(|x| x.starts_with("http"))
        .map(String::from);
    let (mode, q) = (
        MODES[st.get_mode().clamp(0, 6) as usize],
        opts::quality(st.get_mode(), st.get_quality()),
    );
    let dest = st.get_o_dest().to_string();
    let dest = if dest == store::downloads_dir().display().to_string() {
        String::new()
    } else {
        dest
    };
    let Some((url, exe, ck)) = with(|a| {
        (
            link.or_else(|| a.entries.first().map(|e| e.url.clone())),
            a.exe.clone(),
            a.data.opts.cookies.clone(),
        )
    })
    .and_then(|(u, e, c)| Some((u?, e?, c))) else {
        return void(with(|a| {
            toast(a, "Paste a link from the channel first, or queue one.")
        }));
    };
    with(|a| toast(a, "Reading the channel..."));
    std::thread::spawn(move || {
        let r = ce::probe_channel(&exe, &url, &ck);
        let _ = slint::invoke_from_event_loop(move || {
            with(|a| {
                let Some((id, name)) = r else {
                    return toast(a, "Could not read the channel of that link.");
                };
                a.data.chan_presets.retain(|p| p.id != id);
                a.data.chan_presets.insert(
                    0,
                    ChanPreset {
                        id,
                        name,
                        mode: mode.as_str().into(),
                        quality: q,
                        dest,
                    },
                );
                save(a);
                if let Some(ui) = a.ui.upgrade() {
                    show_presets(&ui, a);
                }
                toast(a, "Channel preset saved.");
            });
        });
    });
}

fn void<T>(_: T) {}

/// Run the schedule once a second: show the next start, start the queue when it is due.
fn schedule(a: &mut App, e: &EngineState) {
    let s = a.data.sched.clone();
    e.set_sched_armed(s.armed);
    if !s.armed {
        return;
    }
    let Some(left) = sched::secs_until(sched::local_secs(), &s.time) else {
        a.data.sched.armed = false;
        return save(a);
    };
    if left == 0 {
        a.eng.due = true;
    }
    if !a.eng.due {
        e.set_sched_text(format!("Starts at {} (in {})", s.time, sched::until_text(left)).into());
        return;
    }
    if s.unmetered_only {
        probe_meter(a);
    }
    // 0 = not probed yet: only matters when the schedule asks for an unmetered link.
    let meter = match (s.unmetered_only, a.eng.meter.load(SeqCst)) {
        (true, 0) => {
            e.set_sched_text("Checking the connection...".into());
            return;
        }
        (true, 1) => Some(true),
        (true, 2) => Some(false),
        _ => None,
    };
    if !sched::conditions_ok(&s, sched::idle_secs(), meter) {
        e.set_sched_text(
            format!(
                "Waiting for {} to start",
                if s.idle_only {
                    "an idle PC"
                } else {
                    "an unmetered connection"
                }
            )
            .into(),
        );
        return;
    }
    a.data.sched.armed = false;
    a.eng.due = false;
    save(a);
    e.set_sched_armed(false);
    if a.entries.is_empty() || a.exe.is_none() {
        toast(a, "Scheduled start skipped: the queue is empty.");
    } else {
        a.running = true;
        toast(a, "Scheduled start.");
    }
}

/// Refresh the cost probe at most every minute. It starts PowerShell, so it runs on a thread.
fn probe_meter(a: &mut App) {
    let stale = a
        .eng
        .meter_at
        .is_none_or(|t| t.elapsed() > Duration::from_secs(60));
    if !stale || a.eng.meter_busy.swap(true, SeqCst) {
        return;
    }
    a.eng.meter_at = Some(Instant::now());
    let (m, busy) = (a.eng.meter.clone(), a.eng.meter_busy.clone());
    std::thread::spawn(move || {
        m.store(
            match sched::unmetered() {
                Some(true) => 1,
                Some(false) => 2,
                None => 3,
            },
            SeqCst,
        );
        busy.store(false, SeqCst);
    });
}

/// Called from `App::tick` every 100 ms.
pub fn tick(a: &mut App) {
    let Some(ui) = a.ui.upgrade() else { return };
    sync_pending(a);
    resolve_next(a);
    let now = Instant::now();
    if a.eng
        .last
        .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
    {
        return;
    }
    a.eng.last = Some(now);
    schedule(a, &ui.global::<EngineState>());
}

pub fn init(ui: &MainWindow) {
    let e = ui.global::<EngineState>();
    with(|a| {
        let s = &a.data.sched;
        e.set_sched_time(s.time.as_str().into());
        e.set_sched_idle(s.idle_only);
        e.set_sched_wifi(s.unmetered_only);
        e.set_sched_armed(s.armed);
        if !a.data.pending.is_empty() {
            e.set_resume_n(a.data.pending.len() as i32);
            e.set_resume_open(true);
            a.eng.prompt = true;
        }
        show_presets(ui, a);
    });
    e.on_sched_set({
        let w = ui.as_weak();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let e = ui.global::<EngineState>();
            let Some(m) = sched::parse_hhmm(&e.get_sched_time()) else {
                return void(with(|a| toast(a, "Use a time like 23:30.")));
            };
            with(|a| {
                a.data.sched = sched::Schedule {
                    armed: true,
                    time: format!("{:02}:{:02}", m / 60, m % 60),
                    idle_only: e.get_sched_idle(),
                    unmetered_only: e.get_sched_wifi(),
                };
                a.eng.due = false;
                save(a);
                e.set_sched_time(a.data.sched.time.as_str().into());
                schedule(a, &e);
            });
        }
    });
    e.on_sched_cancel({
        let w = ui.as_weak();
        move || {
            with(|a| {
                a.data.sched.armed = false;
                a.eng.due = false;
                save(a);
                if let Some(ui) = w.upgrade() {
                    ui.global::<EngineState>().set_sched_armed(false);
                }
            });
        }
    });
    e.on_pl_toggle({
        let w = ui.as_weak();
        move |i| {
            let Some(ui) = w.upgrade() else { return };
            let e = ui.global::<EngineState>();
            let m = e.get_pl_rows();
            if let Some(mut r) = m.row_data(i as usize) {
                r.on = !r.on;
                m.set_row_data(i as usize, r);
            }
            count_text(&e);
        }
    });
    e.on_pl_all(set_all(true));
    e.on_pl_none(set_all(false));
    e.on_pl_confirm(|| void(with(confirm)));
    e.on_pl_cancel(|| void(with(cancel_picker)));
    e.on_resume_go(|| void(with(resume)));
    e.on_resume_dismiss(|| void(with(dismiss_resume)));
    e.on_cp_save({
        let w = ui.as_weak();
        move || save_channel_preset(w.clone())
    });
    e.on_cp_delete({
        let w = ui.as_weak();
        move |i| {
            with(|a| {
                if (i as usize) < a.data.chan_presets.len() {
                    a.data.chan_presets.remove(i as usize);
                    save(a);
                }
                if let Some(ui) = w.upgrade() {
                    show_presets(&ui, a);
                }
            });
        }
    });
}
