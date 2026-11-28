//! dv-speller.exe: the Dhivehi backend for Tino Didriksen's office speller
//! bridge (office32.dll / office64.dll). The bridge starts `backend\<ENGINE>`
//! from speller.ini and talks to it over stdin/stdout, one UTF-8 line per
//! request, using the hfst-ospell-office protocol (hfst-ospell `office.cc`,
//! Apache-2.0):
//!
//!   startup  -> `@@ hfst-ospell-office is alive`
//!   `<N> <text>` -> `*` correct | `#` wrong, no suggestions | `&\tS1\tS2…`
//!   `$$x n`  -> option (acknowledged with an `@@` line)
//!
//! Extra words never flagged: `%APPDATA%\DhivehiSpeller\user.txt` and
//! `ignore.txt` next to this exe (one word per line). A `trace.on` file next
//! to the exe logs every request to `%LOCALAPPDATA%\DhivehiSpeller\dv-speller.log`.
use std::io::{BufRead, Write};

fn main() {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
    // trace.on may name the log folder; default %LOCALAPPDATA%\DhivehiSpeller.
    let mut log = std::fs::read_to_string(exe_dir.join("trace.on")).ok().and_then(|spec| {
        let d = match spec.trim() {
            "" => std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DhivehiSpeller"),
            p => std::path::PathBuf::from(p),
        };
        let _ = std::fs::create_dir_all(&d);
        std::fs::OpenOptions::new().create(true).append(true).open(d.join("dv-speller.log")).ok()
    });
    let engine = dvspell::Engine::new();
    engine.load_user_file(&exe_dir.join("ignore.txt"));
    if let Some(appdata) = std::env::var_os("APPDATA") {
        engine.load_user_file(&std::path::Path::new(&appdata).join("DhivehiSpeller").join("user.txt"));
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let send = |out: &mut std::io::StdoutLock, s: &str| -> bool { out.write_all(s.as_bytes()).is_ok() && out.write_all(b"\n").is_ok() && out.flush().is_ok() };
    if !send(&mut out, "@@ hfst-ospell-office is alive") {
        return;
    }
    let stdin = std::io::stdin();
    let mut inp = stdin.lock();
    let mut buf = Vec::with_capacity(256);
    loop {
        buf.clear();
        match inp.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let t = std::time::Instant::now();
        // A bad request must never take the backend down.
        let reply = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.answer(&line))).unwrap_or_else(|_| Some("#".into()));
        if let Some(r) = reply {
            if let Some(l) = log.as_mut() {
                let _ = writeln!(l, "{:>7.1}us {} -> {}", t.elapsed().as_secs_f64() * 1e6, line.trim_end(), r);
            }
            if !send(&mut out, &r) {
                break;
            }
        }
    }
}
