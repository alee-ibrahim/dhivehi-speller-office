//! dvspell64.dll: an in-process Office speller (CSAPI v3) for Divehi.
//!
//! Word loads the DLL named in
//! `HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV`
//! (values DLL64 / LEX64) and calls its `Speller*` exports. Every declaration
//! here comes from public, licence-clean material; see SOURCES.md:
//!   - StyleCop's MS-PL `SpellChecker.cs` (SpellerInit, SetOptions, OpenLex,
//!     CloseLex, Check, AddUdr, DelUdr, ClearUdr, BuiltinUdr, Terminate; the
//!     PROOFPARAMS / PROOFLEXIN / PROOFLEXOUT / WSIB / WSRB /
//!     SPELLERSUGGESTION layouts and the PTEC / command / status codes);
//!   - for the exports StyleCop does not declare (SpellerVersion,
//!     SpellerSetDllName, SpellerGetOptions, SpellerAddChangeUdr,
//!     SpellerGetSizeUdr, SpellerGetListUdr): only their names, and what Word
//!     was observed to pass to *this* DLL (trace mode, below).
//!
//! Safety rules: no panic crosses the FFI boundary (every export runs inside
//! `catch_unwind` and answers "no error" on failure); every pointer from the
//! caller is null-checked and lengths are clamped; the engine is immutable
//! after load and its caches are behind locks, so calls may come from any
//! thread.
//!
//! Trace mode: a file `trace.on` next to the DLL makes every call (with raw
//! arguments) go to `%LOCALAPPDATA%\DhivehiSpeller\dvspell-office.log`.

#![allow(clippy::missing_safety_doc)]

use dvspell::Engine;
use std::ffi::c_void;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

type Ptec = u32;
const PTEC_OK: Ptec = 0;
const PTEC_MODULE_ERROR: Ptec = 2;
const MINOR_INVALID_ID: Ptec = 0x81;
const fn ptec(major: Ptec, minor: Ptec) -> Ptec {
    major | (minor << 16)
}

// SpellerCommand
const SCMD_VERIFY_BUFFER: u32 = 2;
const SCMD_SUGGEST: u32 = 3;
const SCMD_SUGGEST_MORE: u32 = 4;
const SCMD_VERIFY_BUFFER_AUTO_REPLACE: u32 = 10;
// SpellerStatus
const SSTAT_NO_ERRORS: u32 = 0;
const SSTAT_UNKNOWN_INPUT_WORD: u32 = 1;
const SSTAT_NO_MORE_SUGGESTIONS: u32 = 8;
// ProofLexType
const LXT_MAIN: u32 = 4;
const LXT_EXCLUDE: u32 = 3;

#[repr(C)]
pub struct ProofParams {
    pub version_api: u32,
}
#[repr(C)]
pub struct ProofLexIn {
    pub pwsz_lex: *const u16,
    pub f_create: i32,
    pub lxt: u32,
    pub lid_expected: u16,
}
#[repr(C)]
pub struct ProofLexOut {
    pub pwsz_copyright: *mut u16,
    pub lex: *mut c_void,
    pub cch_copyright: u32,
    pub version: u32,
    pub f_readonly: i32,
    pub lid: u16,
}
#[repr(C)]
pub struct Wsib {
    pub pwsz: *const u16,
    pub prglex: *const *mut c_void,
    pub cch: usize,
    pub clex: usize,
    pub sstate: u32,
    pub ich_start: u32,
    pub cch_use: usize,
}
#[repr(C)]
pub struct SpellerSuggestion {
    pub pwsz: *mut u16,
    pub ich_sugg: u32,
    pub cch_sugg: u32,
    pub rating: u32,
}
#[repr(C)]
pub struct Wsrb {
    pub pwsz: *mut u16,
    pub prgsugg: *mut SpellerSuggestion,
    pub ich_error: u32,
    pub cch_error: u32,
    pub ich_process: u32,
    pub cch_process: u32,
    pub sstat: u32,
    pub csz: u32,
    pub csz_alloc: u32,
    pub cch_mac: u32,
    pub cch_alloc: u32,
}

// ---------------------------------------------------------------- state

/// Longest buffer we look at (UTF-16 units); Word sends sentences/paragraphs.
const MAX_CCH: usize = 1 << 20;
const COPYRIGHT: &str = "Dhivehi speller (dvspell) - data: dhivehi-rules, MIT";

fn engine() -> &'static Engine {
    static E: OnceLock<Engine> = OnceLock::new();
    E.get_or_init(|| {
        let root = install_root();
        // A data release installed by the updater (root\data\current names the folder) replaces
        // the built-in word data; anything missing or invalid falls back to the built-in data.
        let data = root.as_ref().and_then(|r| current_data_dir(r));
        let dv = data.as_ref().and_then(|d| dvspell::speller_from_dir(d));
        trace(|| format!("data: {}", match (&data, &dv) {
            (Some(d), Some(_)) => format!("{}", d.display()),
            (Some(d), None) => format!("{} invalid, built-in used", d.display()),
            _ => "built-in".into(),
        }));
        let e = match dv {
            Some(s) => Engine::with_speller(Box::leak(Box::new(s))),
            None => Engine::new(),
        };
        if let Some(d) = &data {
            e.load_word_file(&d.join(dvspell::EXTRA_WORDS), true);
        }
        // The organisation word list the updater copies from the admin's central location.
        if let Some(r) = &root {
            e.load_word_file(&r.join("org-words.txt"), true);
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            e.load_user_file(&std::path::Path::new(&appdata).join("DhivehiSpeller").join("user.txt"));
        }
        e
    })
}

static NEXT_ID: AtomicUsize = AtomicUsize::new(0x5D1);
static LIVE: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static OPTIONS: AtomicU32 = AtomicU32::new(0);
/// Opaque lexicon handles: addresses of these statics, so they are real, unique pointers.
static LEX_MAIN: u8 = 0;
static LEX_UDR: [u8; 8] = [0; 8];

fn lex_main() -> *mut c_void {
    &LEX_MAIN as *const u8 as *mut c_void
}
fn lex_udr(lxt: u32) -> *mut c_void {
    (&LEX_UDR[(lxt as usize).min(7)]) as *const u8 as *mut c_void
}

// ---------------------------------------------------------------- trace

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, addr: *const c_void, h: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(h: *mut c_void, buf: *mut u16, n: u32) -> u32;
    fn VirtualQuery(addr: *const c_void, info: *mut MemInfo, len: usize) -> usize;
    fn GetCurrentThreadId() -> u32;
}
#[repr(C)]
struct MemInfo {
    base: *mut c_void,
    alloc_base: *mut c_void,
    alloc_protect: u32,
    partition: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    typ: u32,
}

fn module_dir() -> Option<std::path::PathBuf> {
    let mut h = std::ptr::null_mut();
    // FROM_ADDRESS | UNCHANGED_REFCOUNT
    if unsafe { GetModuleHandleExW(0x4 | 0x2, module_dir as *const c_void, &mut h) } == 0 {
        return None;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let p = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
    p.parent().map(|d| d.to_path_buf())
}

/// The install root of a versioned install (`<root>\<version>\dvspell64.dll`, laid out by
/// dvspell-update.exe): the folder above ours, when it holds `data\current`. None for a flat install.
fn install_root() -> Option<std::path::PathBuf> {
    let dir = module_dir()?;
    let name = dir.file_name()?.to_string_lossy().into_owned();
    if !name.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let root = dir.parent()?.to_path_buf();
    root.join("data").join("current").is_file().then_some(root)
}
/// `root\data\<name>` where `root\data\current` holds `<name>` (a plain folder name).
fn current_data_dir(root: &std::path::Path) -> Option<std::path::PathBuf> {
    let name = std::fs::read_to_string(root.join("data").join("current")).ok()?;
    let name = name.trim();
    let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) && name != "." && name != "..";
    let d = root.join("data").join(name);
    (plain && d.is_dir()).then_some(d)
}

fn trace_file() -> Option<&'static Mutex<std::fs::File>> {
    static T: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();
    T.get_or_init(|| {
        let dir = module_dir()?;
        // trace.on may name the log folder; default %LOCALAPPDATA%\DhivehiSpeller.
        let spec = std::fs::read_to_string(dir.join("trace.on")).ok()?;
        let d = match spec.trim() {
            "" => std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DhivehiSpeller"),
            p => std::path::PathBuf::from(p),
        };
        let _ = std::fs::create_dir_all(&d);
        let f = std::fs::OpenOptions::new().create(true).append(true).open(d.join("dvspell-office.log")).ok()?;
        Some(Mutex::new(f))
    })
    .as_ref()
}
fn tracing() -> bool {
    trace_file().is_some()
}
fn trace(msg: impl FnOnce() -> String) {
    if let Some(f) = trace_file() {
        if let Ok(mut f) = f.lock() {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let _ = writeln!(f, "{t:.4} t{} {}", unsafe { GetCurrentThreadId() }, msg());
        }
    }
}

/// True when `len` bytes at `p` are committed, writable memory.
fn writable(p: *const c_void, len: usize) -> bool {
    readable(p, len) && {
        let mut mi = MemInfo { base: std::ptr::null_mut(), alloc_base: std::ptr::null_mut(), alloc_protect: 0, partition: 0, region_size: 0, state: 0, protect: 0, typ: 0 };
        let ok = unsafe { VirtualQuery(p, &mut mi, std::mem::size_of::<MemInfo>()) } != 0;
        ok && mi.protect & (0x04 | 0x08 | 0x40 | 0x80) != 0
    }
}
/// True when `len` bytes at `p` are committed, readable memory.
fn readable(p: *const c_void, len: usize) -> bool {
    if p.is_null() || (p as usize) < 0x10000 {
        return false;
    }
    let mut mi = MemInfo { base: std::ptr::null_mut(), alloc_base: std::ptr::null_mut(), alloc_protect: 0, partition: 0, region_size: 0, state: 0, protect: 0, typ: 0 };
    if unsafe { VirtualQuery(p, &mut mi, std::mem::size_of::<MemInfo>()) } == 0 {
        return false;
    }
    const MEM_COMMIT: u32 = 0x1000;
    const NOACCESS: u32 = 0x01;
    const GUARD: u32 = 0x100;
    let end = mi.base as usize + mi.region_size;
    mi.state == MEM_COMMIT && mi.protect & (NOACCESS | GUARD) == 0 && mi.protect != 0 && (p as usize) + len <= end
}
fn hexdump(p: *const c_void, len: usize) -> String {
    if !readable(p, len) {
        return format!("{p:p}(unreadable)");
    }
    let b = unsafe { std::slice::from_raw_parts(p as *const u8, len) };
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join("")
}
/// A NUL-terminated UTF-16 string, at most `max` units, if readable.
unsafe fn wstr(p: *const u16, max: usize) -> Option<Vec<u16>> {
    if !readable(p as *const c_void, 2) {
        return None;
    }
    let mut v = Vec::new();
    for i in 0..max {
        let a = unsafe { p.add(i) } as usize;
        // Re-check at each page boundary only.
        if a & 0xFFF == 0 && !readable(a as *const c_void, 2) {
            break;
        }
        let c = unsafe { *p.add(i) };
        if c == 0 {
            break;
        }
        v.push(c);
    }
    Some(v)
}

/// Run an export body; a panic becomes `on_panic` (a "no error" answer).
fn guard(name: &str, on_panic: Ptec, f: impl FnOnce() -> Ptec) -> Ptec {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => {
            trace(|| format!("{name}: PANIC caught -> {on_panic:#x}"));
            on_panic
        }
    }
}

fn id_ok(id: usize) -> bool {
    LIVE.lock().map(|l| l.contains(&id)).unwrap_or(true)
}

// ---------------------------------------------------------------- exports

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerInit(pid: *mut usize, params: *const ProofParams) -> Ptec {
    guard("SpellerInit", ptec(PTEC_MODULE_ERROR, 0), || {
        let api = if params.is_null() { 0 } else { unsafe { (*params).version_api } };
        if pid.is_null() {
            trace(|| format!("SpellerInit(null, api={api:#x})"));
            return ptec(PTEC_MODULE_ERROR, MINOR_INVALID_ID);
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut l) = LIVE.lock() {
            l.push(id);
        }
        unsafe { *pid = id };
        // Build the engine off the caller's thread; the first check waits for it.
        std::thread::spawn(|| {
            let t = std::time::Instant::now();
            let _ = catch_unwind(engine);
            trace(|| format!("engine ready in {:.0} ms", t.elapsed().as_secs_f64() * 1000.0));
        });
        trace(|| format!("SpellerInit(api={api:#x}) -> id {id:#x}"));
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerTerminate(id: usize, force: i32) -> Ptec {
    guard("SpellerTerminate", PTEC_OK, || {
        if let Ok(mut l) = LIVE.lock() {
            l.retain(|&x| x != id);
        }
        trace(|| format!("SpellerTerminate({id:#x}, force={force})"));
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerSetOptions(id: usize, opt: u32, val: usize) -> Ptec {
    guard("SpellerSetOptions", PTEC_OK, || {
        if opt == 0 {
            OPTIONS.store(val as u32, Ordering::Relaxed);
        }
        trace(|| format!("SpellerSetOptions({id:#x}, opt={opt:#x}, val={val:#x})"));
        PTEC_OK
    })
}

/// Not in StyleCop. Observed signature: logged raw; answers "no error".
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerGetOptions(a: usize, b: usize, c: usize, d: usize) -> Ptec {
    guard("SpellerGetOptions", PTEC_OK, || {
        trace(|| format!("SpellerGetOptions({a:#x}, {b:#x}, {c:#x}, {d:#x}) c->{}", hexdump(c as *const c_void, 8)));
        // Observed (Word 16.0.20625): (id, option 0, out pointer) right after
        // SpellerSetOptions(id, 0, value): hand back the value Word set.
        if b == 0 && writable(c as *const c_void, 4) {
            unsafe { *(c as *mut u32) = OPTIONS.load(Ordering::Relaxed) };
        }
        PTEC_OK
    })
}

/// Not in StyleCop. Logged raw (with the bytes behind the first argument).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerVersion(a: usize, b: usize, c: usize, d: usize) -> Ptec {
    guard("SpellerVersion", PTEC_OK, || {
        trace(|| format!("SpellerVersion({a:#x}, {b:#x}, {c:#x}, {d:#x}) a->{}", hexdump(a as *const c_void, 48)));
        PTEC_OK
    })
}

/// Not in StyleCop. Logged raw; the first argument is read as a UTF-16 name if it is one.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerSetDllName(a: usize, b: usize, c: usize, d: usize) -> Ptec {
    guard("SpellerSetDllName", PTEC_OK, || {
        if tracing() {
            let name = unsafe { wstr(a as *const u16, 520) }.map(|v| String::from_utf16_lossy(&v)).unwrap_or_default();
            trace(|| format!("SpellerSetDllName({a:#x} \"{name}\", {b:#x}, {c:#x}, {d:#x})"));
        }
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerOpenLex(id: usize, lin: *const ProofLexIn, lout: *mut ProofLexOut) -> Ptec {
    guard("SpellerOpenLex", PTEC_OK, || {
        if lin.is_null() || lout.is_null() {
            trace(|| format!("SpellerOpenLex({id:#x}, {lin:p}, {lout:p}) null"));
            return ptec(PTEC_MODULE_ERROR, 0);
        }
        let lin = unsafe { &*lin };
        let path = unsafe { wstr(lin.pwsz_lex, 1024) }.map(|v| String::from_utf16_lossy(&v)).unwrap_or_default();
        let lex = if lin.lxt == LXT_MAIN { lex_main() } else { lex_udr(lin.lxt) };
        // The main LEX file (the registry's LEX64) holds extra accepted words; a user
        // dictionary Word opens (CUSTOM.DIC, UTF-16) is loaded the same way.
        // lxt 3 is the exclusion list (words to always flag): not supported, so not loaded as accepted words.
        let n = if path.is_empty() || lin.lxt == LXT_EXCLUDE {
            0
        } else {
            engine().load_word_file(std::path::Path::new(&path), lin.lxt == LXT_MAIN)
        };
        let out = unsafe { &mut *lout };
        if !out.pwsz_copyright.is_null() && out.cch_copyright > 0 {
            let c: Vec<u16> = COPYRIGHT.encode_utf16().collect();
            let k = c.len().min(out.cch_copyright as usize - 1);
            unsafe {
                std::ptr::copy_nonoverlapping(c.as_ptr(), out.pwsz_copyright, k);
                *out.pwsz_copyright.add(k) = 0;
            }
            out.cch_copyright = k as u32;
        }
        out.lex = lex;
        out.version = 1;
        out.f_readonly = i32::from(lin.lxt == LXT_MAIN);
        out.lid = if lin.lid_expected != 0 { lin.lid_expected } else { 0x0465 };
        trace(|| format!("SpellerOpenLex({id:#x}, lex=\"{path}\" create={} lxt={} lid={:#x}) -> {lex:p}, {n} words", lin.f_create, lin.lxt, lin.lid_expected));
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerCloseLex(id: usize, lex: *mut c_void, force: i32) -> Ptec {
    guard("SpellerCloseLex", PTEC_OK, || {
        trace(|| format!("SpellerCloseLex({id:#x}, {lex:p}, force={force})"));
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerBuiltinUdr(id: usize, lxt: u32) -> *mut c_void {
    match catch_unwind(|| {
        let h = lex_udr(lxt);
        trace(|| format!("SpellerBuiltinUdr({id:#x}, lxt={lxt}) -> {h:p}"));
        h
    }) {
        Ok(h) => h,
        Err(_) => lex_udr(lxt),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerAddUdr(id: usize, lex: *mut c_void, add: *const u16) -> Ptec {
    guard("SpellerAddUdr", PTEC_OK, || {
        if let Some(w) = unsafe { wstr(add, 256) } {
            engine().add_user_word(&w);
            trace(|| format!("SpellerAddUdr({id:#x}, {lex:p}, \"{}\")", String::from_utf16_lossy(&w)));
        }
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerAddChangeUdr(id: usize, lex: *mut c_void, add: *const u16, change: *const u16) -> Ptec {
    guard("SpellerAddChangeUdr", PTEC_OK, || {
        if tracing() {
            let a = unsafe { wstr(add, 256) }.map(|v| String::from_utf16_lossy(&v)).unwrap_or_default();
            let c = unsafe { wstr(change, 256) }.map(|v| String::from_utf16_lossy(&v)).unwrap_or_default();
            trace(|| format!("SpellerAddChangeUdr({id:#x}, {lex:p}, \"{a}\" -> \"{c}\")"));
        }
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerDelUdr(id: usize, lex: *mut c_void, del: *const u16) -> Ptec {
    guard("SpellerDelUdr", PTEC_OK, || {
        if let Some(w) = unsafe { wstr(del, 256) } {
            engine().remove_user_word(&w);
            trace(|| format!("SpellerDelUdr({id:#x}, {lex:p}, \"{}\")", String::from_utf16_lossy(&w)));
        }
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerClearUdr(id: usize, lex: *mut c_void) -> Ptec {
    guard("SpellerClearUdr", PTEC_OK, || {
        engine().clear_user_words();
        trace(|| format!("SpellerClearUdr({id:#x}, {lex:p})"));
        PTEC_OK
    })
}

/// Not in StyleCop. Logged raw; answers "no error" without writing anything.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerGetSizeUdr(a: usize, b: usize, c: usize, d: usize) -> Ptec {
    guard("SpellerGetSizeUdr", PTEC_OK, || {
        trace(|| format!("SpellerGetSizeUdr({a:#x}, {b:#x}, {c:#x}, {d:#x}) c->{}", hexdump(c as *const c_void, 8)));
        PTEC_OK
    })
}

/// Not in StyleCop. Logged raw; answers "no error" without writing anything.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerGetListUdr(a: usize, b: usize, c: usize, d: usize) -> Ptec {
    guard("SpellerGetListUdr", PTEC_OK, || {
        trace(|| format!("SpellerGetListUdr({a:#x}, {b:#x}, {c:#x}, {d:#x}) d->{}", hexdump(d as *const c_void, 56)));
        PTEC_OK
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn SpellerCheck(id: usize, cmd: u32, sib: *const Wsib, srb: *mut Wsrb) -> Ptec {
    guard("SpellerCheck", PTEC_OK, || unsafe { check(id, cmd, sib, srb) })
}

unsafe fn check(id: usize, cmd: u32, sib: *const Wsib, srb: *mut Wsrb) -> Ptec {
    if sib.is_null() || srb.is_null() {
        trace(|| format!("SpellerCheck({id:#x}, cmd={cmd}) null sib/srb"));
        return ptec(PTEC_MODULE_ERROR, 0);
    }
    if !id_ok(id) {
        trace(|| format!("SpellerCheck: unknown id {id:#x} (answering anyway)"));
    }
    let sib = unsafe { &*sib };
    let srb = unsafe { &mut *srb };
    // Clamp everything the caller tells us.
    let cch = sib.cch.min(MAX_CCH);
    let start = (sib.ich_start as usize).min(cch);
    let end = start.saturating_add(sib.cch_use).min(cch);
    let text: &[u16] = if sib.pwsz.is_null() || cch == 0 { &[] } else { unsafe { std::slice::from_raw_parts(sib.pwsz, cch) } };
    srb.csz = 0;
    srb.cch_mac = 0;
    srb.ich_error = 0;
    srb.cch_error = 0;
    srb.ich_process = start as u32;
    srb.cch_process = (end - start) as u32;
    srb.sstat = SSTAT_NO_ERRORS;
    let t = std::time::Instant::now();
    match cmd {
        SCMD_VERIFY_BUFFER | SCMD_VERIFY_BUFFER_AUTO_REPLACE => {
            // Check the paragraph up to `end` (earlier words give context, e.g. a
            // title before a name) and report the first issue inside [start, end).
            let issues = engine().paragraph_issues(&text[..end]);
            if let Some(i) = issues.iter().find(|i| i.start >= start && i.start + i.len <= end) {
                srb.sstat = SSTAT_UNKNOWN_INPUT_WORD;
                srb.ich_error = i.start as u32;
                srb.cch_error = i.len as u32;
                srb.cch_process = (i.start + i.len - start) as u32;
            }
        }
        SCMD_SUGGEST => {
            let span = &text[start..end];
            let issues = engine().paragraph_issues(span);
            let mut sugg: Vec<Vec<u16>> = Vec::new();
            if let Some(i) = issues.first() {
                for s in i.suggestions.iter().take(dvspell::issues::MAX_SUGGESTIONS) {
                    let mut full = span[..i.start].to_vec();
                    full.extend_from_slice(s);
                    full.extend_from_slice(&span[i.start + i.len..]);
                    sugg.push(full);
                }
            }
            unsafe { fill_suggestions(srb, &sugg) };
        }
        SCMD_SUGGEST_MORE => {
            srb.sstat = SSTAT_NO_MORE_SUGGESTIONS;
        }
        _ => {}
    }
    trace(|| {
        let shown = String::from_utf16_lossy(&text[start..end.min(start + 200)]);
        format!(
            "SpellerCheck({id:#x}, cmd={cmd}, cch={} ich={} use={} clex={} sstate={:#x} \"{shown}\") -> sstat={} err=[{}+{}] proc=[{}+{}] csz={} cszAlloc={} cchAlloc={} {:.1}us",
            sib.cch,
            sib.ich_start,
            sib.cch_use,
            sib.clex,
            sib.sstate,
            srb.sstat,
            srb.ich_error,
            srb.cch_error,
            srb.ich_process,
            srb.cch_process,
            srb.csz,
            srb.csz_alloc,
            srb.cch_alloc,
            t.elapsed().as_secs_f64() * 1e6
        )
    });
    PTEC_OK
}

/// Write suggestions into the caller's buffers: NUL-separated strings in
/// `pwsz` (cchAlloc units, ending with an extra NUL) and one entry per string
/// in `prgsugg` (cszAlloc entries). Whatever does not fit is dropped.
unsafe fn fill_suggestions(srb: &mut Wsrb, sugg: &[Vec<u16>]) {
    let cap = srb.cch_alloc as usize;
    let slots = if srb.prgsugg.is_null() { usize::MAX } else { srb.csz_alloc as usize };
    let mut used = 0usize;
    let mut n = 0usize;
    if !srb.pwsz.is_null() && cap > 0 {
        for s in sugg {
            if n >= slots || used + s.len() + 2 > cap {
                break;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(s.as_ptr(), srb.pwsz.add(used), s.len());
                *srb.pwsz.add(used + s.len()) = 0;
                if !srb.prgsugg.is_null() {
                    let e = &mut *srb.prgsugg.add(n);
                    e.pwsz = srb.pwsz.add(used);
                    e.ich_sugg = used as u32;
                    e.cch_sugg = s.len() as u32;
                    e.rating = (255 - n * 10) as u32;
                }
            }
            used += s.len() + 1;
            n += 1;
        }
        unsafe { *srb.pwsz.add(used) = 0 };
    }
    srb.csz = n as u32;
    srb.cch_mac = (used + 1) as u32;
    srb.sstat = if n == 0 { SSTAT_NO_MORE_SUGGESTIONS } else { SSTAT_NO_ERRORS };
}
