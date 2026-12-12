//! Tray icon, close-to-tray and the mini player. Slint has no tray API, so this uses `tray-icon`.
use crate::{AppState, JobItem, MainWindow, MiniPlayer, Theme};
use slint::{ComponentHandle, Model, Timer, TimerMode};
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// First running job, else the first paused one.
fn pick(ui: &MainWindow) -> Option<JobItem> {
    let all: Vec<JobItem> = ui.global::<AppState>().get_jobs().iter().collect();
    all.iter()
        .find(|j| j.state == "running")
        .or_else(|| all.iter().find(|j| j.state == "paused"))
        .cloned()
}

fn refresh_mini(ui: &MainWindow, mini: &MiniPlayer) {
    let j = pick(ui).unwrap_or_default();
    mini.set_job_title(j.title);
    mini.set_pct(j.pct);
    mini.set_speed(j.speed);
    mini.set_eta(j.eta);
    mini.set_job_state(if j.state.is_empty() { "running".into() } else { j.state });
    // The mini window has its own Theme global: copy the look from the main window.
    let (a, b) = (ui.global::<Theme>(), mini.global::<Theme>());
    b.set_idx(a.get_idx());
    b.set_prev(a.get_idx());
    b.set_blend(1.0);
    b.set_accent_idx(a.get_accent_idx());
    b.set_scale(a.get_scale());
    b.set_reduce(a.get_reduce());
    b.set_fun(a.get_fun());
}

fn open_mini(ui: &MainWindow, mini: &MiniPlayer) {
    refresh_mini(ui, mini);
    let _ = mini.show();
}

/// Wire tray, mini player and close handling. The returned values must live until the loop ends.
pub fn setup(ui: &MainWindow) -> (Option<TrayIcon>, Timer, MiniPlayer) {
    let mini = MiniPlayer::new().expect("mini window");
    let (w, m) = (ui.as_weak(), mini.as_weak());
    mini.on_pause({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                ui.global::<AppState>().invoke_pause_all();
            }
        }
    });
    mini.on_open({
        let w = w.clone();
        move || {
            if let Some(ui) = w.upgrade() {
                ui.global::<AppState>().invoke_open_dest();
            }
        }
    });
    ui.on_open_mini({
        let (w, m) = (w.clone(), m.clone());
        move || {
            if let (Some(ui), Some(mini)) = (w.upgrade(), m.upgrade()) {
                open_mini(&ui, &mini);
            }
        }
    });
    let items = [
        MenuItem::new("Show MediaGrab", true, None),
        MenuItem::new("Mini player", true, None),
        MenuItem::new("Pause all", true, None),
        MenuItem::new("Open download folder", true, None),
        MenuItem::new("Quit", true, None),
    ];
    let menu = Menu::new();
    for i in &items {
        let _ = menu.append(i);
    }
    let ids: Vec<_> = items.iter().map(|i| i.id().clone()).collect();
    // Resource 1 is the icon the build script embeds in the exe.
    let tray = tray_icon::Icon::from_resource(1, None).ok().and_then(|icon| {
        TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("MediaGrab")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .ok()
    });
    // The only close handler. Save window state and data, then hide to the tray, or quit.
    // Without a tray icon there is no way back to a hidden window, so quit.
    let has_tray = tray.is_some();
    ui.window().on_close_requested({
        let w = w.clone();
        move || {
            let keep = w.upgrade().is_some_and(|u| {
                crate::shell::save_window(&u);
                has_tray && u.global::<AppState>().get_o_close_tray()
            });
            if !keep {
                let _ = slint::quit_event_loop();
            }
            slint::CloseRequestResponse::HideWindow
        }
    });
    let t = Timer::default();
    t.start(TimerMode::Repeated, Duration::from_millis(200), move || {
        let _keep = &items;
        let (Some(ui), Some(mini)) = (w.upgrade(), m.upgrade()) else { return };
        if mini.window().is_visible() {
            refresh_mini(&ui, &mini);
        }
        while let Ok(e) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = ui.show();
            }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            let st = ui.global::<AppState>();
            match &e.id {
                i if *i == ids[0] => {
                    let _ = ui.show();
                }
                i if *i == ids[1] => open_mini(&ui, &mini),
                i if *i == ids[2] => st.invoke_pause_all(),
                i if *i == ids[3] => st.invoke_open_dest(),
                _ => {
                    let _ = slint::quit_event_loop();
                }
            }
        }
    });
    (tray, t, mini)
}
