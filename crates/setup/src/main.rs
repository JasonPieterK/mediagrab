#![windows_subsystem = "windows"]
use mediagrab_core::update;
use slint::ComponentHandle;

slint::include_modules!();

fn run(w: slint::Weak<SetupWindow>) {
    if let Some(u) = w.upgrade() {
        u.set_failed(false);
        u.set_progress(-1.0);
        u.set_status("Finding the latest version".into());
    }
    std::thread::spawn(move || {
        let res = update::latest().and_then(|rel| {
            let msg = format!("Downloading v{}", rel.version);
            let _ = w.upgrade_in_event_loop(move |u| {
                u.set_status(msg.into());
                u.set_progress(0.0);
            });
            let pw = w.clone();
            // download() returns a path only after the SHA256 matches, so a bad file never runs.
            let path = update::download(&rel, move |p| {
                let _ = pw.upgrade_in_event_loop(move |u| u.set_progress(p as f32 / 100.0));
            })?;
            let _ = w.upgrade_in_event_loop(|u| {
                u.set_progress(-1.0);
                u.set_status("Starting the installer".into());
            });
            std::process::Command::new(path).spawn().map_err(|e| e.to_string())
        });
        let _ = w.upgrade_in_event_loop(move |u| match res {
            Ok(_) => {
                let _ = slint::quit_event_loop();
            }
            Err(e) => {
                u.set_status(e.into());
                u.set_failed(true);
            }
        });
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = SetupWindow::new()?;
    let w = ui.as_weak();
    ui.on_retry(move || run(w.clone()));
    ui.on_quit(|| {
        let _ = slint::quit_event_loop();
    });
    run(ui.as_weak());
    ui.run()
}
