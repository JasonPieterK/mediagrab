//! Glue for Wrapped, Surprise me and the race view setting.
use crate::{toast, with, AppState, FunState, MainWindow, ResultItem, WrapStat, WrappedState};
use mediagrab_core::{fun, store, ytdlp};
use slint::{ComponentHandle, ModelRc, VecModel};

fn stat(label: &str, value: String, sub: String) -> WrapStat {
    WrapStat { label: label.into(), value: value.into(), sub: sub.into() }
}

fn files_text(n: u64) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

pub fn init(ui: &MainWindow) {
    let w = ui.as_weak();
    ui.global::<FunState>().set_race(with(|a| a.data.race_view).unwrap_or(false));
    ui.global::<FunState>().on_race_changed({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let on = ui.global::<FunState>().get_race();
            with(|a| {
                a.data.race_view = on;
                let _ = store::save(&a.dir, &a.data);
            });
        }
    });

    ui.global::<WrappedState>().on_show({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let year = store::day_string(store::today())[..4].parse().unwrap_or(0);
            let Some(s) = with(|a| fun::wrapped(&a.data.history, None, year)) else { return };
            let none = || "Not tracked yet".to_string();
            let top = |t: &Option<(String, u64)>, f: fn(&str) -> String| match t {
                Some((k, n)) => (f(k), files_text(*n)),
                None => ("None".into(), String::new()),
            };
            let (chan, chan_sub) = match &s.top_channel {
                Some((k, n)) => (k.clone(), files_text(*n)),
                None => (none(), "Starts with new downloads".into()),
            };
            let (day, day_sub) = top(&s.busiest_day, crate::day_text);
            let (fmt, fmt_sub) = top(&s.top_format, str::to_string);
            let rows = vec![
                stat("Files saved", s.files.to_string(), format!("in {}", s.year)),
                stat("Total size", format!("{:.1} GB", s.bytes as f64 / 1_073_741_824.0), "saved to disk".into()),
                stat("Top channel", chan, chan_sub),
                stat("Busiest day", day, day_sub),
                stat("Favorite format", fmt, fmt_sub),
                stat("Longest streak", format!("{} day{}", s.longest_streak, if s.longest_streak == 1 { "" } else { "s" }), "in a row".into()),
            ];
            let ws = ui.global::<WrappedState>();
            ws.set_year(s.year.to_string().into());
            ws.set_stats(ModelRc::new(VecModel::from(rows)));
            ws.set_open(true);
        }
    });

    ui.global::<WrappedState>().on_save_image({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let ws = ui.global::<WrappedState>();
            let msg = match save_card(&ui, &ws.get_year()) {
                Ok(p) => format!("Saved {}", p.display()),
                Err(e) => format!("Could not save image: {e}"),
            };
            with(|a| toast(a, &msg));
        }
    });

    ui.global::<FunState>().on_surprise({
        let w = w.clone();
        move || {
            let Some(ui) = w.upgrade() else { return };
            let (exe, chans) = with(|a| {
                let c: Vec<String> = a.data.channels.iter().filter_map(|c| c.as_str().map(String::from)).collect();
                (a.exe.clone(), c)
            })
            .unwrap_or_default();
            let Some(exe) = exe else { return with(|a| toast(a, "yt-dlp was not found.")).unwrap_or(()) };
            if chans.is_empty() {
                return with(|a| toast(a, "Paste a channel link, then press Channels to follow it.")).unwrap_or(());
            }
            ui.global::<AppState>().set_status("Picking something for you...".into());
            let w = w.clone();
            std::thread::spawn(move || {
                let items: Vec<_> = chans.iter().flat_map(|c| ytdlp::channel_latest(&exe, c, 3)).collect();
                let pick = fun::pick(&items, fun::random()).cloned();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(ui) = w.upgrade() else { return };
                    let st = ui.global::<AppState>();
                    let Some(it) = pick else {
                        st.set_status("No uploads found.".into());
                        return;
                    };
                    let id = it.url.rsplit("v=").next().unwrap_or_default().to_string();
                    let row = ResultItem { id: id.as_str().into(), title: it.title.as_str().into(), sub: "Surprise pick".into(), ..Default::default() };
                    with(|a| a.results = vec![it.url.clone()]);
                    st.set_status("".into());
                    st.set_sel(-1);
                    st.set_results(ModelRc::new(VecModel::from(vec![row])));
                    crate::load_thumb(w, 0, id);
                });
            });
        }
    });
}

/// The window snapshot cropped to the card. Slint draws the dialog centered, so the card sits at a known spot.
fn save_card(ui: &MainWindow, year: &str) -> Result<std::path::PathBuf, String> {
    let win = ui.window();
    let snap = win.take_snapshot().map_err(|e| e.to_string())?;
    let ws = ui.global::<WrappedState>();
    let k = win.scale_factor();
    let (cw, ch) = ((ws.get_card_w() * k) as u32, (ws.get_card_h() * k) as u32);
    let x = (snap.width().saturating_sub((ws.get_card_w() * k) as u32)) / 2;
    let y = (snap.height().saturating_sub((ws.get_total_h() * k) as u32)) / 2;
    let img = image::RgbaImage::from_raw(snap.width(), snap.height(), snap.as_bytes().to_vec()).ok_or("bad snapshot")?;
    let p = store::downloads_dir().join(format!("mediagrab_wrapped_{year}.png"));
    image::imageops::crop_imm(&img, x, y, cw, ch).to_image().save(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
