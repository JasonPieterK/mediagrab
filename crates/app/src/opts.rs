//! Map between UI properties, `data.json` options and presets.
use crate::app::App;
use crate::{AppState, LibState, MainWindow, PresetItem, Theme};
use mediagrab_core::cmd::Opts;
use mediagrab_core::{share, store};
use serde_json::{json, Value};
use slint::{ComponentHandle, Image, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};

const THEMES: [&str; 7] = ["dark", "light", "mocha", "ocean", "matcha", "snow", "sakura"];
const LIMITS: [&str; 3] = ["", "2M", "5M"];
const COOKIES: [&str; 4] = ["", "chrome", "edge", "firefox"];
const SORTS: [&str; 4] = ["", "channel", "format", "month"];
const NAMING: [&str; 9] = [
    "youtube",
    "song",
    "artist_song",
    "song_artist",
    "channel_title",
    "numbered",
    "date_title",
    "title_id",
    "safe",
];
const CHIMES: [&str; 6] = ["soft", "arcade", "bell", "silent", "retro", "wood"];
const MODES: [&str; 7] = ["mp3", "mp4", "flac", "m4a", "wav", "opus", "gif"];
const MP3_Q: [&str; 8] = ["0", "320K", "256K", "192K", "160K", "128K", "96K", "64K"];
const MP4_Q: [&str; 9] = ["", "2160", "1440", "1080", "720", "480", "360", "240", "144"];

fn idx(list: &[&str], v: &str) -> i32 {
    list.iter().position(|x| *x == v).unwrap_or(0) as i32
}

/// yt-dlp quality text for a mode and the chosen segment.
pub fn quality(mode: i32, q: i32) -> String {
    let q = q.max(0) as usize;
    match mode {
        0 => MP3_Q.get(q).copied(),
        1 => MP4_Q.get(q).copied(),
        _ => Some(""),
    }
    .unwrap_or("")
    .into()
}

fn quality_idx(mode: &str, q: &str) -> i32 {
    match mode {
        "mp3" => idx(&MP3_Q, q),
        "mp4" => idx(&MP4_Q, q),
        _ => 0,
    }
}

pub fn set_theme(ui: &MainWindow, i: i32) {
    let t = ui.global::<Theme>();
    let i = i.clamp(0, THEMES.len() as i32 - 1);
    let b = t.get_blend();
    if i == t.get_idx() {
        return;
    }
    if b < 1.0 && i == t.get_prev() {
        // Reverse mid-fade: ease-in-out is symmetric, so 1 - b keeps the same mix.
        t.set_prev(t.get_idx());
        t.set_blend(1.0 - b);
    } else {
        // shortcut: a third theme mid-fade starts from the nearer end (snap under half), keep a color snapshot if that shows.
        if b >= 0.5 {
            t.set_prev(t.get_idx());
        }
        t.set_blend(0.0);
    }
    t.set_idx(i);
}

/// Load saved settings into the UI.
pub fn apply(ui: &MainWindow, d: &store::Data) {
    let o = &d.opts;
    let st = ui.global::<AppState>();
    st.set_o_playlist(o.playlist);
    st.set_o_extras(o.extras);
    st.set_o_cover(o.cover);
    st.set_o_dedupe(o.dedupe);
    st.set_o_clean(o.clean);
    st.set_o_sponsor(o.sponsor);
    st.set_o_chapters(o.chapters);
    st.set_o_lyrics(o.lyrics);
    st.set_o_normalize(o.normalize);
    st.set_o_preview(o.preview);
    st.set_o_trim(o.trim.as_str().into());
    st.set_o_shutdown(o.shutdown);
    let lib = ui.global::<LibState>();
    lib.set_o_template(o.template.as_str().into());
    lib.set_o_edit_tags(o.edit_tags);
    crate::library_ui::template_preview(ui);
    crate::engine::apply_subs(ui, &o.subs);
    st.set_o_dest(
        if o.dest.is_empty() {
            store::downloads_dir().display().to_string()
        } else {
            o.dest.clone()
        }
        .into(),
    );
    st.set_o_parallel(o.parallel.clamp(1, 32) as i32);
    st.set_o_limit(idx(&LIMITS, &o.limit));
    st.set_o_cookies(idx(&COOKIES, &o.cookies));
    st.set_o_sort(idx(&SORTS, &o.sort));
    st.set_o_naming(idx(&NAMING, &o.naming));
    st.set_o_chime(idx(&CHIMES, &d.chime));
    st.set_clip_watch(
        d.extra
            .get("clip_watch")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    st.set_o_celebrate(d.extra.get("celebrate").and_then(Value::as_bool).unwrap_or(true));
    st.set_o_ui_sounds(d.extra.get("ui_sounds").and_then(Value::as_bool).unwrap_or(false));
    st.set_o_auto_update(
        d.extra
            .get("auto_update")
            .and_then(Value::as_bool)
            .unwrap_or(true),
    );
    st.set_o_close_tray(
        d.extra
            .get("close_to_tray")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    let t = ui.global::<Theme>();
    t.set_idx(idx(&THEMES, &d.theme));
    t.set_prev(t.get_idx());
    t.set_reduce(
        d.extra
            .get("reduce_motion")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    );
    t.set_fun(d.extra.get("fun_animations").and_then(Value::as_bool).unwrap_or(true));
    show_presets_data(ui, d);
}

/// Read the UI into `data` (options, chime, theme).
pub fn collect(ui: &MainWindow, d: &mut store::Data) {
    let st = ui.global::<AppState>();
    let dest = st.get_o_dest().to_string();
    let o = &mut d.opts;
    *o = Opts {
        playlist: st.get_o_playlist(),
        extras: st.get_o_extras(),
        cover: st.get_o_cover(),
        dedupe: st.get_o_dedupe(),
        clean: st.get_o_clean(),
        sponsor: st.get_o_sponsor(),
        chapters: st.get_o_chapters(),
        lyrics: st.get_o_lyrics(),
        normalize: st.get_o_normalize(),
        sort: SORTS[st.get_o_sort().clamp(0, 3) as usize].into(),
        cookies: COOKIES[st.get_o_cookies().clamp(0, 3) as usize].into(),
        dest: if dest == store::downloads_dir().display().to_string() {
            String::new()
        } else {
            dest
        },
        parallel: st.get_o_parallel().clamp(1, 32) as u32,
        limit: LIMITS[st.get_o_limit().clamp(0, 2) as usize].into(),
        naming: NAMING[st.get_o_naming().clamp(0, 8) as usize].into(),
        preview: st.get_o_preview(),
        trim: st.get_o_trim().to_string(),
        shutdown: st.get_o_shutdown(),
        template: ui.global::<LibState>().get_o_template().trim().to_string(),
        edit_tags: ui.global::<LibState>().get_o_edit_tags(),
        subs: crate::engine::collect_subs(ui),
    };
    d.chime = CHIMES[st.get_o_chime().clamp(0, 5) as usize].into();
    let t = ui.global::<Theme>();
    d.theme = THEMES[t.get_idx().clamp(0, THEMES.len() as i32 - 1) as usize].into();
    d.extra
        .insert("reduce_motion".into(), t.get_reduce().into());
    d.extra.insert("fun_animations".into(), t.get_fun().into());
    d.extra
        .insert("clip_watch".into(), st.get_clip_watch().into());
    d.extra
        .insert("close_to_tray".into(), st.get_o_close_tray().into());
    d.extra
        .insert("auto_update".into(), st.get_o_auto_update().into());
    d.extra.insert("celebrate".into(), st.get_o_celebrate().into());
    d.extra.insert("ui_sounds".into(), st.get_o_ui_sounds().into());
}

fn show_presets_data(ui: &MainWindow, d: &store::Data) {
    let rows: Vec<PresetItem> = d
        .presets
        .iter()
        .map(|p| {
            let q = p["quality"].as_str().unwrap_or("");
            PresetItem {
                name: p["name"].as_str().unwrap_or("Preset").into(),
                desc: format!(
                    "{} {}",
                    p["mode"].as_str().unwrap_or("").to_uppercase(),
                    if q.is_empty() { "best" } else { q }
                )
                .into(),
            }
        })
        .collect();
    ui.global::<AppState>()
        .set_presets(ModelRc::new(VecModel::from(rows)));
}

pub fn show_presets(ui: &MainWindow, a: &App) {
    show_presets_data(ui, &a.data);
}

/// Same shape as the Python app: name, mode, quality, opts. Keeps 5.
pub fn save_preset(ui: &MainWindow, a: &mut App) {
    let st = ui.global::<AppState>();
    let (mode, q) = (
        MODES[st.get_mode().clamp(0, 6) as usize],
        quality(st.get_mode(), st.get_quality()),
    );
    let o = &a.data.opts;
    let name = format!(
        "{} {}{}{}",
        mode.to_uppercase(),
        if q.is_empty() || q == "0" { "best" } else { &q },
        if o.playlist { " playlist" } else { "" },
        if o.sort.is_empty() { "" } else { " sorted" }
    );
    a.data.presets.retain(|p| p["name"] != name.as_str());
    a.data.presets.insert(
        0,
        json!({ "name": name, "mode": mode, "quality": q, "opts": o }),
    );
    a.data.presets.truncate(5);
    show_presets(ui, a);
}

pub fn load_preset(ui: &MainWindow, a: &mut App, i: usize) {
    let Some(p) = a.data.presets.get(i).cloned() else {
        return;
    };
    if let Some(mut o) = p
        .get("opts")
        .and_then(|v| serde_json::from_value::<Opts>(v.clone()).ok())
    {
        o.trim.clear(); // trim is session only
        a.data.opts = o;
    }
    let (mode, q) = (
        p["mode"].as_str().unwrap_or("mp3"),
        p["quality"].as_str().unwrap_or(""),
    );
    apply(ui, &a.data);
    let st = ui.global::<AppState>();
    st.set_mode(idx(&MODES, mode));
    st.set_quality(quality_idx(mode, q));
    st.set_flash_preset(i as i32);
    let w = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(650), move || {
        if let Some(u) = w.upgrade() {
            u.global::<AppState>().set_flash_preset(-1);
        }
    });
}

/// Draw the QR matrix from core as an RGB bitmap. 6 px per module.
pub fn qr_image(url: &str) -> Image {
    let m = share::qr_matrix(url);
    let (n, s) = (m.len(), 6usize);
    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new((n * s).max(1) as u32, (n * s).max(1) as u32);
    let w = n * s;
    for (i, px) in buf.make_mut_slice().iter_mut().enumerate() {
        let dark = m
            .get(i / w.max(1) / s)
            .and_then(|r| r.get(i % w.max(1) / s))
            .copied()
            .unwrap_or(false);
        *px = if dark {
            Rgb8Pixel {
                r: 17,
                g: 17,
                b: 17,
            }
        } else {
            Rgb8Pixel {
                r: 255,
                g: 255,
                b: 255,
            }
        };
    }
    Image::from_rgb8(buf)
}
