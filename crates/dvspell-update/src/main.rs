//! dvspell-update.exe: installs, updates, rolls back and removes the Dhivehi speller.
//!
//! Layout (machine: `%ProgramFiles%\Dhivehi Speller`, user: `%LOCALAPPDATA%\Programs\Dhivehi Speller`):
//!
//! ```text
//!   <root>\<version>\         program files of one release (side by side: Word may keep
//!                             an older dvspell64.dll loaded, so a folder is never overwritten)
//!   <root>\data\<version>\    word data of one release; <root>\data\current names the one in use
//!   <root>\dv-MV.lex          organisation word list edited by admins (kept across updates)
//!   <root>\org-words.txt      copy of the central organisation list (policy OrgWordList)
//!   <root>\setup\             the MSI's own files (only with the MSI)
//!   <root>\update.log
//! ```
//!
//! Commands:
//!
//! ```text
//!   install   [--machine|--user] [--from <dir>]   install the release in <dir> (default: next to this exe)
//!   update    [--machine|--user]                  check for a newer signed release and install it
//!   rollback  [--machine|--user]                  switch back to the previous version
//!   uninstall [--machine|--user]                  remove everything (registrations, task, files)
//!   status    [--machine|--user]
//!   verify    <dir>                               check manifest.json(.minisig) + zip in <dir>; installs nothing
//! ```
//!
//! An update is installed only when `manifest.json.minisig` is a valid minisign (Ed25519)
//! signature of `manifest.json` by the key built into this program, the manifest is for a newer
//! version, and the zip and every file in it match the SHA-256 sums in the manifest. Running
//! Office programs are never touched: a new version goes into a new folder and the
//! registrations are pointed at it; Word picks it up the next time it starts.
#![windows_subsystem = "windows"]

mod win;
mod zip;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use win::{HKCU, HKEY, HKLM, HKU};

const PRODUCT: &str = "dhivehi-speller-office";
const REPO: &str = "alee-ibrahim/dhivehi-speller-office";
const DEFAULT_SOURCE: &str = "https://github.com/alee-ibrahim/dhivehi-speller-office/releases/latest/download";
/// Public half of the release signing key (minisign). The secret half is never in this repository.
const PUBLIC_KEY: &str = include_str!("../../../packaging/minisign.pub");

const APP_REQUIRED: [&str; 4] = ["dvspell64.dll", "dvspell_addin.dll", "dvspell-register.exe", "dvspell-update.exe"];
const DATA_REQUIRED: [&str; 4] = ["thaana-vocab.tsv.gz", "dv-speller.json.gz", "thikijehi-required.tsv", "dba-spelling.tsv"];
/// Files of the old flat installs (install.ps1 / install-user.ps1), removed once unused.
const LEGACY_FILES: [&str; 14] = [
    "dvspell64.dll", "dvspell_addin.dll", "dvspell_winspell.dll", "dvspell-register.exe", "install.ps1", "uninstall.ps1", "install-user.ps1",
    "uninstall-user.ps1", "browser-policy.ps1", "outlook-spell.ps1", "LICENSE", "NOTICE.md", "speller.ini", "trace.on",
];

/// The build of the program files this updater installs. Office on Windows on Arm runs as
/// Arm64EC, so the ARM64 build is Arm64EC (`arm64ec-pc-windows-msvc`); its DLLs load into Word
/// natively. The manifest's top-level `zip`/`files` are the x64 build (what updaters before
/// 0.2.0 read); other builds are sections named after them (`"arm64": {"zip", "files"}`).
const ARCH: &str = if cfg!(any(target_arch = "arm64ec", target_arch = "aarch64")) { "arm64" } else { "x64" };

const MAX_MANIFEST: usize = 1 << 20;
const MAX_ZIP: usize = 64 << 20;
const MAX_WORDLIST: usize = 8 << 20;

const ADDIN_CLSID: &str = "{5870369D-956F-4F74-AE69-41A1EA61F28A}";
const ADDIN_PROGID: &str = "DhivehiSpeller.Connect";
const ACTIVE_SETUP: &str = r"SOFTWARE\Microsoft\Active Setup\Installed Components\{64E3FEC7-9E73-412D-B3DA-C3746946D7FD}";
const OVERRIDE: &str = r"Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV";
const WORD_ADDIN: &str = r"Software\Microsoft\Office\Word\Addins\DhivehiSpeller.Connect";
const STATE_KEY: &str = r"SOFTWARE\Dhivehi Speller";
const POLICY_KEY: &str = r"SOFTWARE\Policies\Dhivehi Speller";

// ---------------------------------------------------------------- log

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn open_log(root: &Path) {
    let _ = std::fs::create_dir_all(root);
    let p = root.join("update.log");
    if std::fs::metadata(&p).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&p, root.join("update.log.1"));
    }
    if let Ok(mut l) = LOG.lock() {
        *l = std::fs::OpenOptions::new().create(true).append(true).open(p).ok();
    }
}
fn log(msg: &str) {
    println!("{msg}");
    if let Ok(mut l) = LOG.lock() {
        if let Some(f) = l.as_mut() {
            let _ = writeln!(f, "{} [{}] {msg}", now_utc(), std::process::id());
        }
    }
}
macro_rules! log {
    ($($t:tt)*) => { log(&format!($($t)*)) };
}
fn now_utc() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

// ---------------------------------------------------------------- scope, state, policy

#[derive(Clone, Copy, PartialEq, Debug)]
enum Scope {
    Machine,
    User,
}
impl Scope {
    fn root(self) -> PathBuf {
        match self {
            Scope::Machine => {
                let pf = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles")).unwrap_or_else(|| r"C:\Program Files".into());
                PathBuf::from(pf).join("Dhivehi Speller")
            }
            Scope::User => PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Dhivehi Speller"),
        }
    }
    fn hive(self) -> HKEY {
        if self == Scope::Machine { HKLM } else { HKCU }
    }
    fn flag(self) -> &'static str {
        if self == Scope::Machine { "--machine" } else { "--user" }
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
fn inside(path: &str, root: &Path) -> bool {
    let p = path.replace('/', "\\").to_lowercase();
    let r = lower(root);
    p == r || p.starts_with(&format!("{r}\\"))
}

#[derive(Default, Debug)]
struct State {
    release: Option<String>,
    app: Option<String>,
    prev_app: Option<String>,
    data: Option<String>,
    prev_data: Option<String>,
}
const STATE_VALUES: [&str; 6] = ["Release", "AppVersion", "PreviousAppVersion", "DataVersion", "PreviousDataVersion", "Root"];
impl State {
    fn load(scope: Scope) -> State {
        let Some(k) = win::open(scope.hive(), STATE_KEY) else { return State::default() };
        let v = |n: &str| k.sz(n).filter(|s| !s.is_empty());
        State { release: v("Release"), app: v("AppVersion"), prev_app: v("PreviousAppVersion"), data: v("DataVersion"), prev_data: v("PreviousDataVersion") }
    }
    fn save(&self, scope: Scope, root: &Path) -> Result<(), String> {
        let k = win::create(scope.hive(), STATE_KEY)?;
        for (n, v) in [("Release", &self.release), ("AppVersion", &self.app), ("PreviousAppVersion", &self.prev_app), ("DataVersion", &self.data), ("PreviousDataVersion", &self.prev_data)] {
            match v {
                Some(v) => k.set_sz(n, v)?,
                None => k.delete_value(n),
            }
        }
        k.set_sz("Root", &root.to_string_lossy())
    }
}

/// A policy value (HKLM wins; per-user installs also read HKCU policies).
fn policy_sz(scope: Scope, name: &str) -> Option<String> {
    let read = |h| win::open(h, POLICY_KEY).and_then(|k| k.sz(name)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    read(HKLM).or_else(|| if scope == Scope::User { read(HKCU) } else { None })
}
fn policy_dword(scope: Scope, name: &str) -> Option<u32> {
    let read = |h| win::open(h, POLICY_KEY).and_then(|k| k.dword(name));
    read(HKLM).or_else(|| if scope == Scope::User { read(HKCU) } else { None })
}

// ---------------------------------------------------------------- versions, manifest, signature

fn parse_ver(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.split('.').map(|p| if !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()) { p.parse::<u32>().ok() } else { None });
    let v = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(v)
}

struct Manifest {
    version: String,
    zip_name: String,
    zip_size: usize,
    zip_sha256: String,
    /// (name, sha256): `file` or `data/file`
    files: Vec<(String, String)>,
}

fn plain_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 100 && !n.starts_with('.') && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
fn valid_file_name(n: &str) -> bool {
    match n.strip_prefix("data/") {
        Some(rest) => plain_name(rest),
        None => plain_name(n),
    }
}
fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    parse_manifest_for(bytes, ARCH)
}

fn parse_manifest_for(bytes: &[u8], arch: &str) -> Result<Manifest, String> {
    let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("manifest is not JSON: {e}"))?;
    if v["product"].as_str() != Some(PRODUCT) {
        return Err("manifest is for another product".into());
    }
    let version = v["version"].as_str().filter(|s| parse_ver(s).is_some()).ok_or("manifest version is not N.N.N")?.to_string();
    let b = if arch == "x64" { &v } else { &v[arch] };
    if !b.is_object() {
        return Err(format!("release {version} has no {arch} build"));
    }
    let zip = &b["zip"];
    let zip_name = zip["name"].as_str().filter(|n| plain_name(n)).ok_or("bad zip name in manifest")?.to_string();
    let zip_size = zip["size"].as_u64().filter(|&n| n > 0 && n as usize <= MAX_ZIP).ok_or("bad zip size in manifest")? as usize;
    let zip_sha256 = zip["sha256"].as_str().filter(|s| is_hex64(s)).ok_or("bad zip sha256 in manifest")?.to_string();
    let mut files = Vec::new();
    for (name, sha) in b["files"].as_object().ok_or("manifest has no files")? {
        let sha = sha.as_str().filter(|s| is_hex64(s)).ok_or_else(|| format!("bad sha256 for {name}"))?;
        if !valid_file_name(name) {
            return Err(format!("bad file name in manifest: {name}"));
        }
        files.push((name.clone(), sha.to_string()));
    }
    for r in APP_REQUIRED.iter().map(|s| s.to_string()).chain(DATA_REQUIRED.iter().map(|s| format!("data/{s}"))) {
        if !files.iter().any(|(n, _)| *n == r) {
            return Err(format!("manifest lacks {r}"));
        }
    }
    Ok(Manifest { version, zip_name, zip_size, zip_sha256, files })
}

/// Checks a minisign signature of `manifest` against the built-in public key.
fn verify_signature(manifest: &[u8], sig: &[u8]) -> Result<(), String> {
    let pk = minisign_verify::PublicKey::decode(PUBLIC_KEY.trim()).map_err(|e| format!("built-in public key unusable: {e}"))?;
    let sig = std::str::from_utf8(sig).map_err(|_| "signature is not text".to_string())?;
    let sig = minisign_verify::Signature::decode(sig).map_err(|e| format!("signature unreadable: {e}"))?;
    pk.verify(manifest, &sig, false).map_err(|e| format!("signature INVALID: {e}"))
}

/// Checks the zip against the manifest; returns its files.
fn check_zip(m: &Manifest, zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if zip.len() != m.zip_size {
        return Err(format!("zip size {} does not match the manifest ({})", zip.len(), m.zip_size));
    }
    if win::sha256_hex(zip) != m.zip_sha256 {
        return Err("zip SHA-256 does not match the manifest".into());
    }
    let entries = zip::entries(zip, 4 * MAX_ZIP)?;
    for (name, data) in &entries {
        let Some((_, sha)) = m.files.iter().find(|(n, _)| n == name) else { return Err(format!("zip holds {name}, which the manifest does not list")) };
        if win::sha256_hex(data) != *sha {
            return Err(format!("{name}: SHA-256 does not match the manifest"));
        }
    }
    for (n, _) in &m.files {
        if entries.iter().filter(|(e, _)| e == n).count() != 1 {
            return Err(format!("zip lacks {n} (or holds it twice)"));
        }
    }
    Ok(entries)
}

// ---------------------------------------------------------------- files

fn files_match(dir: &Path, files: &[(&str, &[u8])]) -> bool {
    files.iter().all(|(n, b)| std::fs::read(dir.join(n)).is_ok_and(|x| x == *b))
}

/// Writes `files` into `parent\name` through a temporary folder; reuses an identical existing folder.
fn write_folder(parent: &Path, name: &str, files: &[(&str, &[u8])]) -> Result<PathBuf, String> {
    let dst = parent.join(name);
    if dst.is_dir() {
        if files_match(&dst, files) {
            return Ok(dst);
        }
        std::fs::remove_dir_all(&dst).map_err(|e| format!("{} exists with other files and cannot be replaced: {e}", dst.display()))?;
    }
    let tmp = parent.join(format!(".tmp-{name}"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
    for (n, b) in files {
        std::fs::write(tmp.join(n), b).map_err(|e| format!("cannot write {n}: {e}"))?;
    }
    if !files_match(&tmp, files) {
        return Err(format!("written files in {} do not read back identically", tmp.display()));
    }
    std::fs::rename(&tmp, &dst).map_err(|e| format!("cannot rename {} to {}: {e}", tmp.display(), dst.display()))?;
    Ok(dst)
}

fn write_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    if !win::replace_file(&tmp, path) {
        return Err(format!("cannot replace {}", path.display()));
    }
    Ok(())
}

/// Removes a folder; when that fails (a DLL still loaded), marks what is left for deletion at
/// restart (machine scope, as administrator) and reports false.
fn remove_tree(p: &Path, at_reboot: bool) -> bool {
    if std::fs::remove_dir_all(p).is_ok() || !p.exists() {
        return true;
    }
    if at_reboot {
        fn mark(p: &Path) {
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(p) {
                    for e in rd.flatten() {
                        mark(&e.path());
                    }
                }
            }
            win::delete_at_reboot(p);
        }
        mark(p);
    }
    false
}

fn decode_text(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned()
}

/// Reads `name` from an update source: an https:// base URL, or a folder (local or UNC).
fn fetch(source: &str, name: &str, max: usize) -> Result<Vec<u8>, String> {
    if source.starts_with("https://") {
        win::https_get(&format!("{}/{name}", source.trim_end_matches('/')), max)
    } else if source.contains("://") {
        Err(format!("unsupported update source {source} (https:// or a folder)"))
    } else {
        let p = Path::new(source).join(name);
        let b = std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        if b.len() > max { Err(format!("{} is too large", p.display())) } else { Ok(b) }
    }
}

// ---------------------------------------------------------------- registration

fn as_version(v: &str) -> String {
    // Active Setup compares this per user; the leading 1 keeps it above the 0,x,0,0 of the old scripts.
    let (a, b, c) = parse_ver(v).unwrap_or((0, 0, 0));
    format!("1,{a},{b},{c}")
}

/// The per-user registration inside one loaded user hive (`prefix` = `S-1-5-21-…\`), for a
/// machine install. A speller registered from elsewhere (the user's own install) is left alone.
fn register_hive(prefix: &str, root: &Path, app: &Path) -> Result<(), String> {
    let key = format!("{prefix}{OVERRIDE}");
    if let Some(cur) = win::open(HKU, &key).and_then(|k| k.sz("DLL64")) {
        if !inside(&cur, root) {
            return Ok(());
        }
    }
    let k = win::create(HKU, &key)?;
    k.set_sz("DLL64", &app.join("dvspell64.dll").to_string_lossy())?;
    k.set_sz("LEX64", &root.join("dv-MV.lex").to_string_lossy())?;
    k.delete_value("DLL");
    k.delete_value("LEX");
    // A per-user class of the add-in (old script install) would win over the machine class.
    let uc = format!(r"{prefix}Software\Classes\CLSID\{ADDIN_CLSID}");
    if win::open(HKU, &format!(r"{uc}\InprocServer32")).and_then(|k| k.sz("")).is_some_and(|p| inside(&p, root)) {
        win::delete_tree(HKU, &uc);
        win::delete_tree(HKU, &format!(r"{prefix}Software\Classes\{ADDIN_PROGID}"));
    }
    let a =win::create(HKU, &format!("{prefix}{WORD_ADDIN}"))?;
    a.set_sz("FriendlyName", "Dhivehi Speller")?;
    a.set_sz("Description", "Spell-checks Thaana text even where it is marked Do not check spelling")?;
    if a.dword("LoadBehavior").is_none() {
        a.set_dword("LoadBehavior", 3)?;
    }
    Ok(())
}

fn unregister_hive(h: HKEY, prefix: &str, root: &Path) {
    let key = format!("{prefix}{OVERRIDE}");
    let ours = win::open(h, &key).and_then(|k| k.sz("DLL64").or_else(|| k.sz("DLL"))).is_some_and(|p| inside(&p, root));
    if ours {
        win::delete_tree(h, &key);
    }
    // Per-user COM class of the add-in: only when it points into this install.
    let clsid = format!(r"{prefix}Software\Classes\CLSID\{ADDIN_CLSID}");
    let class = win::open(h, &format!(r"{clsid}\InprocServer32")).and_then(|k| k.sz(""));
    let class_ours = class.as_deref().is_some_and(|p| inside(p, root));
    if class_ours {
        win::delete_tree(h, &clsid);
        win::delete_tree(h, &format!(r"{prefix}Software\Classes\{ADDIN_PROGID}"));
    }
    // The Word add-in key, unless the user has a class of their own elsewhere (their own install).
    if class.is_none() || class_ours {
        win::delete_tree(h, &format!("{prefix}{WORD_ADDIN}"));
    }
    win::delete_tree(h, &format!("{prefix}{ACTIVE_SETUP}"));
}

fn loaded_user_hives() -> Vec<String> {
    win::subkeys(HKU, "").into_iter().filter(|s| s.starts_with("S-1-5-21-") && !s.ends_with("_Classes")).collect()
}

fn run(exe: &Path, args: &[&str]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new(exe).args(args).creation_flags(0x0800_0000).output().map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        log!("  {l}");
    }
    if out.status.success() { Ok(()) } else { Err(format!("{} {} failed ({})", exe.display(), args.join(" "), out.status)) }
}
fn system32(exe: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32").join(exe)
}

/// Points Word (speller + add-in) and the update task at `app`.
fn register(scope: Scope, root: &Path, app: &Path) -> Result<(), String> {
    match scope {
        Scope::Machine => {
            let clsid = format!(r"SOFTWARE\Classes\CLSID\{ADDIN_CLSID}");
            let k = win::create(HKLM, &format!(r"{clsid}\InprocServer32"))?;
            k.set_sz("", &app.join("dvspell_addin.dll").to_string_lossy())?;
            k.set_sz("ThreadingModel", "Apartment")?;
            win::create(HKLM, &format!(r"{clsid}\ProgId"))?.set_sz("", ADDIN_PROGID)?;
            win::create(HKLM, &format!(r"SOFTWARE\Classes\{ADDIN_PROGID}"))?.set_sz("", ADDIN_PROGID)?;
            win::create(HKLM, &format!(r"SOFTWARE\Classes\{ADDIN_PROGID}\CLSID"))?.set_sz("", ADDIN_CLSID)?;
            // Active Setup: every user who logs on later runs dvspell-register.exe once per version.
            let a = win::create(HKLM, ACTIVE_SETUP)?;
            a.set_sz("", "Dhivehi Speller")?;
            a.set_sz("ComponentID", "DhivehiSpeller")?;
            a.set_sz("Version", &as_version(&app.file_name().unwrap_or_default().to_string_lossy()))?;
            a.set_sz("StubPath", &format!("\"{}\"", app.join("dvspell-register.exe").display()))?;
            a.set_dword("IsInstalled", 1)?;
            // Users logged on now: straight away (Word picks it up at its next start).
            for sid in loaded_user_hives() {
                if let Err(e) = register_hive(&format!("{sid}\\"), root, app) {
                    log!("warning: {sid}: {e}");
                }
            }
        }
        Scope::User => run(&app.join("dvspell-register.exe"), &[])?,
    }
    create_task(scope, root, app)
}

fn task_name(scope: Scope) -> String {
    match scope {
        Scope::Machine => "Dhivehi Speller Update".into(),
        Scope::User => {
            let u: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
            format!("Dhivehi Speller Update ({u})")
        }
    }
}
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Daily update task with a random delay of up to 4 hours (missed runs start when the PC is on),
/// as SYSTEM for a machine install and as the user (no stored password) for a per-user install.
fn create_task(scope: Scope, root: &Path, app: &Path) -> Result<(), String> {
    let principal = match scope {
        Scope::Machine => "<UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel>".to_string(),
        Scope::User => {
            let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
            format!("<UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>", xml_escape(&user))
        }
    };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Installs signed updates and word lists of the Dhivehi speller for Office.</Description></RegistrationInfo>
  <Triggers>
    <CalendarTrigger><StartBoundary>2026-01-01T10:00:00</StartBoundary><RandomDelay>PT4H</RandomDelay><ScheduleByDay><DaysInterval>1</DaysInterval></ScheduleByDay></CalendarTrigger>
  </Triggers>
  <Principals><Principal id="Author">{principal}</Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{}"</Command><Arguments>update {}</Arguments></Exec></Actions>
</Task>
"#,
        xml_escape(&app.join("dvspell-update.exe").to_string_lossy()),
        scope.flag()
    );
    let file = root.join(".task.xml");
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&file, bytes).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    let r = run(&system32("schtasks.exe"), &["/Create", "/TN", &task_name(scope), "/XML", &file.to_string_lossy(), "/F"]);
    let _ = std::fs::remove_file(&file);
    r
}

// ---------------------------------------------------------------- install / update

/// The organisation word list: copies the file or URL named by policy OrgWordList to
/// `<root>\org-words.txt`, which the speller reads when Word starts. No policy = no list.
fn sync_org_words(scope: Scope, root: &Path) {
    let dst = root.join("org-words.txt");
    let Some(src) = policy_sz(scope, "OrgWordList") else {
        if dst.exists() && std::fs::remove_file(&dst).is_ok() {
            log!("organisation word list: policy removed, local copy deleted");
        }
        return;
    };
    let got = if src.starts_with("https://") {
        win::https_get(&src, MAX_WORDLIST)
    } else if src.contains("://") {
        Err("OrgWordList must be an https:// URL or a file path".into())
    } else {
        std::fs::read(&src).map_err(|e| e.to_string()).and_then(|b| if b.len() > MAX_WORDLIST { Err("too large".into()) } else { Ok(b) })
    };
    match got {
        Ok(b) => {
            let text = decode_text(&b);
            let words: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
            let body = format!("# copied from {src} by dvspell-update; edit the original, not this file\n{}\n", words.join("\n"));
            if std::fs::read_to_string(&dst).is_ok_and(|old| old == body) {
                return;
            }
            match write_text_atomic(&dst, &body) {
                Ok(()) => log!("organisation word list: {} words from {src}", words.len()),
                Err(e) => log!("organisation word list: {e}"),
            }
        }
        Err(e) => log!("organisation word list: cannot read {src} ({e}); keeping the last copy"),
    }
}

/// `v3`, `v8`…: version folders of the old script installs (pilots), side by side in the root.
fn is_legacy_dir(name: &str) -> bool {
    name.len() > 1 && name.starts_with('v') && name[1..].bytes().all(|b| b.is_ascii_digit())
}
/// The old per-user install folder (install-user.ps1), without the space.
fn old_user_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Programs").join("DhivehiSpeller"))
}

fn ensure_lex(scope: Scope, root: &Path) {
    let lex = root.join("dv-MV.lex");
    if lex.exists() {
        return;
    }
    // Take over the word list of an old script install when it holds any words.
    let mut dirs: Vec<PathBuf> = vec![root.to_path_buf()];
    if scope == Scope::User {
        dirs.extend(old_user_dir());
    }
    let mut candidates = Vec::new();
    for d in &dirs {
        candidates.push(d.join("dv-MV.lex"));
        let mut vs: Vec<(u32, PathBuf)> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                (is_legacy_dir(&n) && e.path().is_dir()).then(|| (n[1..].parse().unwrap_or(0), e.path().join("dv-MV.lex")))
            })
            .collect();
        vs.sort();
        candidates.extend(vs.into_iter().rev().map(|(_, p)| p));
    }
    for c in candidates {
        let Ok(b) = std::fs::read(&c) else { continue };
        if decode_text(&b).lines().any(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')) && std::fs::write(&lex, &b).is_ok() {
            log!("organisation word list taken over from {}", c.display());
            return;
        }
    }
    let _ = std::fs::write(&lex, "# Organisation word list for the Dhivehi speller: one word per line.\r\n# This file is kept when the speller updates.\r\n");
}

/// Registrations of the old script installs that the new layout does not rewrite: the opt-in
/// Windows spell checker provider and the old new-Outlook logon value. Removed only when they
/// point into this install root or the old per-user folder.
fn remove_legacy_registrations(scope: Scope, root: &Path) {
    const WS_CLSID: &str = r"Software\Classes\CLSID\{1293F93D-24AA-416C-AA0F-061234751878}";
    const WS_SPELLER: &str = r"Software\Microsoft\Spelling\Spellers\DhivehiSpeller";
    let mut roots = vec![root.to_path_buf()];
    if scope == Scope::User {
        roots.extend(old_user_dir());
    }
    let ours = |p: &str| roots.iter().any(|r| inside(p, r));
    let mut hives: Vec<(HKEY, String)> = vec![(scope.hive(), String::new())];
    if scope == Scope::Machine {
        hives.extend(loaded_user_hives().into_iter().map(|s| (HKU, format!("{s}\\"))));
    }
    for (h, prefix) in hives {
        let c = format!("{prefix}{WS_CLSID}");
        if win::open(h, &format!(r"{c}\InprocServer32")).and_then(|k| k.sz("")).is_some_and(|p| ours(&p)) {
            win::delete_tree(h, &c);
            win::delete_tree(h, &format!("{prefix}{WS_SPELLER}"));
            log!("removed old Windows spell checker registration ({prefix}{WS_CLSID})");
        }
        if let Some(k) = win::open_rw(h, &format!(r"{prefix}Software\Microsoft\Windows\CurrentVersion\Run")) {
            if k.sz("DhivehiSpellerOutlook").is_some() {
                k.delete_value("DhivehiSpellerOutlook");
                log!("removed old Run value DhivehiSpellerOutlook ({prefix})");
            }
        }
    }
}

/// Installs a checked release (from `check_zip`) under `root`.
fn apply(scope: Scope, root: &Path, m: &Manifest, entries: &[(String, Vec<u8>)]) -> Result<(), String> {
    let mut st = State::load(scope);
    let newer = match st.release.as_deref().and_then(parse_ver) {
        Some(cur) => parse_ver(&m.version) > Some(cur),
        None => true,
    };
    let current_app = st.app.as_ref().map(|a| root.join(a)).filter(|a| a.join("dvspell64.dll").is_file());
    if !newer {
        if let Some(app) = &current_app {
            log!("{} is installed; {} is not newer. Checking the registrations.", st.release.as_deref().unwrap_or("?"), m.version);
            register(scope, root, app)?;
            cleanup(scope, root, &st);
            return Ok(());
        }
    }
    std::fs::create_dir_all(root.join("data")).map_err(|e| format!("cannot create {}: {e}", root.display()))?;
    let app: Vec<(&str, &[u8])> = entries.iter().filter(|(n, _)| !n.starts_with("data/")).map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    let data: Vec<(&str, &[u8])> = entries.iter().filter_map(|(n, b)| n.strip_prefix("data/").map(|n| (n, b.as_slice()))).collect();

    // Program files: unchanged programs (a data-only release) keep the folder in use.
    let same_app = current_app.as_ref().is_some_and(|a| files_match(a, &app));
    if same_app {
        log!("{}: program files unchanged, data-only update", m.version);
    } else {
        let dir = write_folder(root, &m.version, &app)?;
        log!("{}: program files in {}", m.version, dir.display());
    }
    let ddir = write_folder(&root.join("data"), &m.version, &data)?;
    ensure_lex(scope, root);
    let new_app = if same_app { current_app.clone().unwrap() } else { root.join(&m.version) };
    register(scope, root, &new_app)?;
    write_text_atomic(&root.join("data").join("current"), &m.version)?;
    log!("{}: word data in {}", m.version, ddir.display());
    if !same_app {
        if st.app.as_deref() != Some(m.version.as_str()) {
            st.prev_app = st.app.take();
        }
        st.app = Some(m.version.clone());
    }
    if st.data.as_deref() != Some(m.version.as_str()) {
        st.prev_data = st.data.take();
    }
    st.data = Some(m.version.clone());
    st.release = Some(m.version.clone());
    st.save(scope, root)?;
    log!("{} active ({} install). Word uses it from its next start; running Office programs were not touched.", m.version, if scope == Scope::Machine { "machine" } else { "per-user" });
    cleanup(scope, root, &st);
    Ok(())
}

/// Deletes versions other than the active and the previous one, and old flat-install files,
/// where nothing has them open; anything in use is left for the next run.
fn cleanup(scope: Scope, root: &Path, st: &State) {
    remove_legacy_registrations(scope, root);
    let keep = |dir: &Path, a: &Option<String>, b: &Option<String>| {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let is_root = dir == root;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // Old script installs' v3…v8 folders: nothing points at them once registered here.
            let versioned = parse_ver(&name).is_some() || name.starts_with(".tmp-") || (is_root && is_legacy_dir(&name));
            if !versioned || !e.path().is_dir() || a.as_deref() == Some(name.as_str()) || b.as_deref() == Some(name.as_str()) {
                continue;
            }
            if std::fs::remove_dir_all(e.path()).is_ok() {
                log!("removed old {}", e.path().display());
            } else {
                log!("kept {} (in use; removed on a later run)", e.path().display());
            }
        }
    };
    keep(root, &st.app, &st.prev_app);
    keep(&root.join("data"), &st.data, &st.prev_data);
    // Old flat install in the same root (install.ps1): its files, once no longer loaded.
    for f in LEGACY_FILES {
        let p = root.join(f);
        if p.is_file() && std::fs::remove_file(&p).is_ok() {
            log!("removed old {}", p.display());
        }
    }
    let _ = std::fs::remove_dir_all(root.join("backend"));
    // Old per-user flat install (install-user.ps1), once Word no longer points at it.
    if scope == Scope::User {
        if let Some(old) = old_user_dir() {
            let used = win::open(HKCU, OVERRIDE).and_then(|k| k.sz("DLL64")).is_some_and(|p| inside(&p, &old));
            if old.is_dir() && !used {
                unregister_hive(HKCU, "", &old);
                if std::fs::remove_dir_all(&old).is_ok() {
                    log!("removed old per-user install {}", old.display());
                } else {
                    let left: Vec<String> = std::fs::read_dir(&old).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                    log!("old per-user install {} partly in use, kept for a later run: {}", old.display(), left.join(", "));
                }
            }
        }
    }
}

fn install_from(scope: Scope, root: &Path, dir: &Path) -> Result<(), String> {
    let mbytes = std::fs::read(dir.join("manifest.json")).map_err(|e| format!("no manifest.json in {}: {e}", dir.display()))?;
    match std::fs::read(dir.join("manifest.json.minisig")) {
        Ok(sig) => {
            verify_signature(&mbytes, &sig)?;
            log!("manifest signature OK");
        }
        // The MSI carries no signature; its own integrity (Authenticode) covers the payload.
        Err(_) => log!("no manifest.json.minisig in {}: installing on the strength of the installer package", dir.display()),
    }
    let m = parse_manifest(&mbytes)?;
    let zip = std::fs::read(dir.join(&m.zip_name)).map_err(|e| format!("cannot read {}: {e}", m.zip_name))?;
    let entries = check_zip(&m, &zip)?;
    apply(scope, root, &m, &entries)
}

/// Exit codes: 0 done or nothing to do, 1 error, 3 release rejected (signature or checksum).
fn update(scope: Scope, root: &Path) -> Result<(), (i32, String)> {
    let st = State::load(scope);
    if st.app.is_none() {
        return Err((1, format!("not installed ({scope:?} scope)")));
    }
    sync_org_words(scope, root);
    if policy_dword(scope, "AutoUpdate") == Some(0) {
        log!("updates are off (policy AutoUpdate = 0)");
        return Ok(());
    }
    let source = policy_sz(scope, "UpdateSource").unwrap_or_else(|| DEFAULT_SOURCE.to_string());
    let e1 = |e: String| (1, e);
    let mbytes = fetch(&source, "manifest.json", MAX_MANIFEST).map_err(e1)?;
    let sig = fetch(&source, "manifest.json.minisig", 64 * 1024).map_err(e1)?;
    verify_signature(&mbytes, &sig).map_err(|e| (3, format!("REJECTED {source}: {e}")))?;
    let m = parse_manifest(&mbytes).map_err(|e| (3, format!("REJECTED: {e}")))?;
    log!("{source}: manifest {} signature verified", m.version);
    let cur = st.release.as_deref().and_then(parse_ver);
    if cur.is_some() && parse_ver(&m.version) <= cur {
        log!("up to date ({}; latest {})", st.release.as_deref().unwrap_or("?"), m.version);
        // Old versions that were in use on an earlier run may be free now.
        cleanup(scope, root, &st);
        return Ok(());
    }
    log!("update {} -> {} from {source}", st.release.as_deref().unwrap_or("?"), m.version);
    // Fetch the zip of exactly this release (not "latest", which may move meanwhile).
    let zip = if source == DEFAULT_SOURCE {
        win::https_get(&format!("https://github.com/{REPO}/releases/download/v{}/{}", m.version, m.zip_name), MAX_ZIP)
    } else {
        fetch(&source, &m.zip_name, MAX_ZIP)
    }
    .map_err(e1)?;
    let entries = check_zip(&m, &zip).map_err(|e| (3, format!("REJECTED {}: {e}", m.zip_name)))?;
    apply(scope, root, &m, &entries).map_err(e1)
}

fn rollback(scope: Scope, root: &Path) -> Result<(), String> {
    let mut st = State::load(scope);
    let prev = st.prev_app.clone().filter(|p| root.join(p).join("dvspell64.dll").is_file());
    let prev_data = st.prev_data.clone().filter(|p| root.join("data").join(p).is_dir());
    if prev.is_none() && prev_data.is_none() {
        return Err("no previous version to go back to".into());
    }
    if let Some(p) = prev {
        register(scope, root, &root.join(&p))?;
        st.prev_app = st.app.replace(p.clone());
        log!("program files: back to {p}");
    }
    if let Some(d) = prev_data {
        write_text_atomic(&root.join("data").join("current"), &d)?;
        st.prev_data = st.data.replace(d.clone());
        log!("word data: back to {d}");
    }
    // Release stays: the same release is not installed again; the next newer one is.
    st.save(scope, root)?;
    log!("rolled back; Word uses it from its next start");
    Ok(())
}

fn uninstall(scope: Scope, root: &Path) -> Result<(), String> {
    let st = State::load(scope);
    match scope {
        Scope::Machine => {
            let clsid = format!(r"SOFTWARE\Classes\CLSID\{ADDIN_CLSID}");
            if win::open(HKLM, &format!(r"{clsid}\InprocServer32")).and_then(|k| k.sz("")).is_some_and(|p| inside(&p, root)) {
                win::delete_tree(HKLM, &clsid);
                win::delete_tree(HKLM, &format!(r"SOFTWARE\Classes\{ADDIN_PROGID}"));
            }
            win::delete_tree(HKLM, ACTIVE_SETUP);
            let loaded = loaded_user_hives();
            for sid in &loaded {
                unregister_hive(HKU, &format!("{sid}\\"), root);
            }
            // Profiles not logged on: load their hive for a moment (reg.exe enables the privileges).
            let plist = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
            for sid in win::subkeys(HKLM, plist).into_iter().filter(|s| s.starts_with("S-1-5-21-") && !loaded.contains(s)) {
                let Some(path) = win::open(HKLM, &format!(r"{plist}\{sid}")).and_then(|k| k.sz("ProfileImagePath")) else { continue };
                let path = path.replace("%SystemDrive%", &std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
                let hive = Path::new(&path).join("NTUSER.DAT");
                if !hive.is_file() {
                    continue;
                }
                let tmp = format!("dvspell_{}", sid.replace('-', "_"));
                if run(&system32("reg.exe"), &["load", &format!(r"HKU\{tmp}"), &hive.to_string_lossy()]).is_ok() {
                    unregister_hive(HKU, &format!("{tmp}\\"), root);
                    let _ = run(&system32("reg.exe"), &["unload", &format!(r"HKU\{tmp}")]);
                }
            }
        }
        Scope::User => {
            if let Some(app) = st.app.as_ref().map(|a| root.join(a).join("dvspell-register.exe")).filter(|p| p.is_file()) {
                let _ = run(&app, &["--remove"]);
            }
            unregister_hive(HKCU, "", root);
        }
    }
    let _ = run(&system32("schtasks.exe"), &["/Delete", "/TN", &task_name(scope), "/F"]);
    if let Some(k) = win::open_rw(scope.hive(), STATE_KEY) {
        for v in STATE_VALUES {
            k.delete_value(v);
        }
    }
    win::delete_if_empty(scope.hive(), STATE_KEY);
    log!("registrations removed");
    if let Ok(mut l) = LOG.lock() {
        *l = None;
    }
    // Files: everything but the MSI's own folder (Windows Installer removes that itself).
    let mut left = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().eq_ignore_ascii_case("setup") {
                continue;
            }
            let p = e.path();
            let gone = if p.is_dir() {
                remove_tree(&p, scope == Scope::Machine)
            } else if std::fs::remove_file(&p).is_ok() {
                true
            } else {
                if scope == Scope::Machine {
                    win::delete_at_reboot(&p);
                }
                false
            };
            if !gone {
                left.push(p);
            }
        }
    }
    let _ = std::fs::remove_dir(root);
    if left.is_empty() {
        println!("removed {}", root.display());
    } else if scope == Scope::Machine {
        win::delete_at_reboot(root);
        println!("in use (Word open): removed at the next restart: {}", left.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
    } else {
        // No admin rights for delete-at-restart: remove the folder at the next logon.
        if let Ok(k) = win::create(HKCU, r"Software\Microsoft\Windows\CurrentVersion\RunOnce") {
            let _ = k.set_sz("DhivehiSpellerCleanup", &format!("\"{}\" /c rd /s /q \"{}\"", system32("cmd.exe").display(), root.display()));
        }
        println!("in use (Word open): removed at the next logon: {}", root.display());
    }
    Ok(())
}

fn status(scope: Scope, root: &Path) {
    let st = State::load(scope);
    println!("scope        {scope:?}");
    println!("root         {}", root.display());
    println!("release      {}", st.release.as_deref().unwrap_or("-"));
    println!("program      {} (previous {})", st.app.as_deref().unwrap_or("-"), st.prev_app.as_deref().unwrap_or("-"));
    println!("data         {} (previous {})", st.data.as_deref().unwrap_or("-"), st.prev_data.as_deref().unwrap_or("-"));
    println!("source       {}", policy_sz(scope, "UpdateSource").unwrap_or_else(|| DEFAULT_SOURCE.into()));
    println!("auto-update  {}", if policy_dword(scope, "AutoUpdate") == Some(0) { "off (policy)" } else { "on" });
    println!("org list     {}", policy_sz(scope, "OrgWordList").unwrap_or_else(|| "-".into()));
    println!("task         {}", task_name(scope));
    println!("updater      {} ({ARCH})", env!("CARGO_PKG_VERSION"));
}

// ---------------------------------------------------------------- main

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

fn main() {
    win::attach_parent_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let value = |f: &str| args.iter().position(|a| a.eq_ignore_ascii_case(f)).and_then(|i| args.get(i + 1)).cloned();
    if cmd == "verify" {
        let dir = PathBuf::from(args.get(1).cloned().unwrap_or_else(|| ".".into()));
        let r = (|| {
            let mbytes = std::fs::read(dir.join("manifest.json")).map_err(|e| e.to_string())?;
            let sig = std::fs::read(dir.join("manifest.json.minisig")).map_err(|e| e.to_string())?;
            verify_signature(&mbytes, &sig)?;
            let m = parse_manifest(&mbytes)?;
            let zip = std::fs::read(dir.join(&m.zip_name)).map_err(|e| e.to_string())?;
            check_zip(&m, &zip)?;
            Ok::<_, String>(m.version)
        })();
        match r {
            Ok(v) => println!("OK: {v} is signed by the release key and complete"),
            Err(e) => {
                println!("REJECTED: {e}");
                std::process::exit(3);
            }
        }
        return;
    }
    let scope = if has("--machine") {
        Scope::Machine
    } else if has("--user") {
        Scope::User
    } else {
        // Where this exe lives decides: under Program Files = machine, else per user.
        let me = exe_dir();
        if inside(&me.to_string_lossy(), &Scope::Machine.root()) { Scope::Machine } else { Scope::User }
    };
    let root = scope.root();
    if !matches!(cmd, "install" | "update" | "rollback" | "uninstall" | "status") {
        println!("usage: dvspell-update install|update|rollback|uninstall|status [--machine|--user] [--from <dir>]\n       dvspell-update verify <dir>");
        std::process::exit(2);
    }
    if cmd == "status" {
        status(scope, &root);
        return;
    }
    let mutex = if scope == Scope::Machine { r"Global\DhivehiSpellerUpdate" } else { r"Local\DhivehiSpellerUpdate" };
    if !win::single_instance(mutex) {
        println!("another dvspell-update is running");
        std::process::exit(if cmd == "update" { 0 } else { 1 });
    }
    open_log(&root);
    log!("dvspell-update {} {cmd} ({scope:?}, {ARCH})", env!("CARGO_PKG_VERSION"));
    let r = match cmd {
        "install" => {
            let from = value("--from").map(PathBuf::from).unwrap_or_else(exe_dir);
            install_from(scope, &root, &from).map_err(|e| (if e.contains("INVALID") || e.contains("SHA-256") { 3 } else { 1 }, e))
        }
        "update" => update(scope, &root),
        "rollback" => rollback(scope, &root).map_err(|e| (1, e)),
        _ => uninstall(scope, &root).map_err(|e| (1, e)),
    };
    if let Err((code, e)) = r {
        log!("ERROR: {e}");
        std::process::exit(code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_ver("1.2.3"), Some((1, 2, 3)));
        assert!(parse_ver("1.2.10") > parse_ver("1.2.9"));
        for bad in ["1.2", "1.2.3.4", "v1.2.3", "1.2.x", "", "1..2"] {
            assert_eq!(parse_ver(bad), None, "{bad}");
        }
        assert_eq!(as_version("0.9.1"), "1,0,9,1");
        assert!(is_legacy_dir("v8") && is_legacy_dir("v10"));
        assert!(!is_legacy_dir("v") && !is_legacy_dir("data") && !is_legacy_dir("v8x") && !is_legacy_dir("0.1.0"));
    }

    #[test]
    fn file_names() {
        assert!(valid_file_name("dvspell64.dll") && valid_file_name("data/extra-words.txt"));
        for bad in ["../x.dll", "data/../x", "a/b", "C:x", ".hidden", "data/", "x\\y"] {
            assert!(!valid_file_name(bad), "{bad}");
        }
    }

    #[test]
    fn signature_rejected() {
        assert!(PUBLIC_KEY.lines().count() >= 2);
        assert!(verify_signature(b"{}", b"not a signature").is_err());
    }

    #[test]
    fn manifest_per_arch() {
        let h = |c: char| c.to_string().repeat(64);
        let mut files = serde_json::Map::new();
        for n in APP_REQUIRED.iter().map(|s| s.to_string()).chain(DATA_REQUIRED.iter().map(|s| format!("data/{s}"))) {
            files.insert(n, h('a').into());
        }
        let mut arm_files = files.clone();
        arm_files.insert("dvspell64.dll".into(), h('b').into());
        let m = serde_json::json!({
            "product": PRODUCT, "version": "0.2.0",
            "zip": { "name": "dhivehi-speller-office-0.2.0.zip", "size": 10, "sha256": h('c') },
            "files": files,
            "arm64": { "zip": { "name": "dhivehi-speller-office-0.2.0-arm64.zip", "size": 11, "sha256": h('d') }, "files": arm_files },
        });
        let b = serde_json::to_vec(&m).unwrap();
        let x = parse_manifest_for(&b, "x64").unwrap();
        assert_eq!((x.zip_name.as_str(), x.zip_size), ("dhivehi-speller-office-0.2.0.zip", 10));
        let a = parse_manifest_for(&b, "arm64").unwrap();
        assert_eq!((a.zip_name.as_str(), a.zip_size), ("dhivehi-speller-office-0.2.0-arm64.zip", 11));
        assert!(a.files.iter().any(|(n, s)| n == "dvspell64.dll" && *s == h('b')));
        // A release without an ARM64 build: x64 still parses, ARM64 says so.
        let mut old = m.clone();
        old.as_object_mut().unwrap().remove("arm64");
        let b = serde_json::to_vec(&old).unwrap();
        assert!(parse_manifest_for(&b, "x64").is_ok());
        assert!(matches!(parse_manifest_for(&b, "arm64"), Err(e) if e.contains("no arm64 build")));
    }

    #[test]
    fn paths() {
        let root = Path::new(r"C:\Program Files\Dhivehi Speller");
        assert!(inside(r"c:\program files\dhivehi speller\1.0.0\dvspell64.dll", root));
        assert!(!inside(r"C:\Program Files\Dhivehi Speller2\x.dll", root));
    }
}
