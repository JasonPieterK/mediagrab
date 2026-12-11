//! Chime, toast, shutdown and CSV export. Port of parts of `extras.py`.
//! The desktop shortcut is made by the installer.
use std::io::Write;
use std::path::Path;

type Notes = &'static [(u32, u32)];
/// name, done, error, click. Notes are (Hz, ms) for `Beep`.
pub const PACKS: &[(&str, Notes, Notes, Notes)] = &[
    ("soft", &[(880, 90), (1175, 90), (1568, 160)], FAIL, &[(1500, 8)]),
    ("arcade", &[(523, 70), (659, 70), (784, 70), (1047, 180)], &[(220, 90), (165, 90), (110, 180)], &[(1047, 10)]),
    ("bell", &[(1319, 300), (988, 380)], &[(523, 250), (440, 350)], &[(1760, 10)]),
    ("silent", &[], FAIL, &[]),
    ("retro", &[(440, 60), (440, 60), (880, 160)], &[(150, 120), (100, 200)], &[(660, 12)]),
    ("wood", &[(392, 50), (330, 50), (262, 120)], &[(196, 100), (147, 160)], &[(300, 15)]),
];
const FAIL: Notes = &[(330, 200), (247, 260)];

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn Beep(freq: u32, ms: u32) -> i32;
}

/// Play a chime in a thread. Does nothing outside Windows.
pub fn play_chime(name: &str, ok: bool) {
    let p = PACKS.iter().find(|c| c.0 == name).unwrap_or(&PACKS[0]);
    play(if ok { p.1 } else { p.2 });
}

/// Short click for primary buttons. Does nothing for "silent".
pub fn play_click(name: &str) {
    play(PACKS.iter().find(|c| c.0 == name).map_or(&[], |p| p.3));
}

fn play(notes: Notes) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        for &(f, ms) in notes {
            // SAFETY: Beep takes two plain integers.
            unsafe { Beep(f, ms) };
        }
    });
    #[cfg(not(windows))]
    let _ = notes;
}

/// PowerShell single quote escape. PowerShell reads the curly quotes as quotes too, so double those.
pub fn ps_quote(s: &str) -> String {
    let mut o = String::from("'");
    for c in s.chars() {
        o.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            o.push(c);
        }
    }
    o.push('\'');
    o
}

/// Show a balloon notification. Does nothing outside Windows.
pub fn toast(message: &str) {
    #[cfg(windows)]
    {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$n=New-Object System.Windows.Forms.NotifyIcon;\
             $n.Icon=[System.Drawing.SystemIcons]::Information;$n.Visible=$true;\
             $n.ShowBalloonTip(5000,'Grab media',{},[System.Windows.Forms.ToolTipIcon]::None);Start-Sleep 6;$n.Dispose()",
            ps_quote(message)
        );
        let _ = hidden("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = message;
}

/// Windows file picker for a list of links. Blocks until closed. None if cancelled or not Windows.
pub fn pick_txt() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.OpenFileDialog;             $d.Filter='Text files|*.txt|All files|*.*';if($d.ShowDialog() -eq 'OK'){$d.FileName}";
        let out = hidden("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!p.is_empty()).then(|| p.into())
    }
    #[cfg(not(windows))]
    None
}

/// Windows folder picker. Blocks until closed. None if cancelled or not Windows.
pub fn pick_folder() -> Option<String> {
    #[cfg(windows)]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.FolderBrowserDialog;if($d.ShowDialog() -eq 'OK'){$d.SelectedPath}";
        let out = hidden("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!p.is_empty()).then_some(p)
    }
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
fn hidden(prog: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(prog);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Shut down in `seconds`.
pub fn schedule_shutdown(seconds: u32) {
    #[cfg(windows)]
    let _ = hidden("shutdown")
        .args(["/s", "/t", &seconds.to_string()])
        .status();
    #[cfg(not(windows))]
    let _ = seconds;
}

/// Cancel a planned shutdown.
pub fn cancel_shutdown() {
    #[cfg(windows)]
    let _ = hidden("shutdown").arg("/a").status();
}

fn field(s: &str) -> String {
    // A leading = + - @ makes a spreadsheet run the cell as a formula.
    let s = &if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.into()
    }
}

/// Write history as CSV with UTF-8 BOM.
pub fn export_csv(history: &[crate::store::Entry], path: &Path) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(b"\xEF\xBB\xBFdate,format,title,size_bytes,url,file\r\n")?;
    for h in history {
        let size = h.size.to_string();
        let cols = [&h.date, &h.fmt, &h.title, &size, &h.url, &h.path];
        let line: Vec<_> = cols.iter().map(|c| field(c)).collect();
        write!(f, "{}\r\n", line.join(","))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_has_bom_and_quotes() {
        let p = std::env::temp_dir().join(format!("mg_{}.csv", std::process::id()));
        let r = crate::store::Entry {
            date: "d".into(),
            fmt: "mp3".into(),
            title: "a,\"b\"".into(),
            size: 5,
            url: "u".into(),
            path: "p".into(),
            ..Default::default()
        };
        export_csv(&[r], &p).unwrap();
        let t = std::fs::read(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert!(t.starts_with(b"\xEF\xBB\xBFdate,format"));
        assert!(String::from_utf8_lossy(&t).contains("d,mp3,\"a,\"\"b\"\"\",5,u,p\r\n"));
    }

    #[test]
    fn quote() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(ps_quote("x\u{2019};a"), "'x\u{2019}\u{2019};a'");
    }

    #[test]
    fn csv_formula_cells() {
        assert_eq!(field("=1+1"), "'=1+1");
        assert_eq!(field("-5,x"), "\"'-5,x\"");
        assert_eq!(field("plain"), "plain");
    }
}
