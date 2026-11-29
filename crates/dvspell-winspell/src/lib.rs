//! dvspell_winspell.dll: a Windows Spell Checking API provider for Divehi
//! (dv-MV), so apps that use the Windows spellchecker (Edge, WebView2 apps,
//! Notepad, XAML/RichEdit controls with spell checking on) check Thaana with
//! the same engine as the Word speller.
//!
//! Implements ISpellCheckProviderFactory, ISpellCheckProvider and
//! IComprehensiveSpellCheckProvider (spellcheckprovider.h), with the
//! IEnumSpellingError / ISpellingError / IEnumString objects they return. The
//! interfaces are declared here by hand; their IIDs and method order follow the
//! public Windows SDK metadata (see SOURCES.md). Registered under
//! `SOFTWARE\Microsoft\Spelling\Spellers\DhivehiSpeller` (value CLSID).
//!
//! Every entry point is guarded with catch_unwind and answers with an error
//! HRESULT instead of unwinding; the engine is shared and thread-safe, so the
//! class is registered ThreadingModel Both.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

type HRESULT = i32;
const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_INVALIDARG: HRESULT = 0x8007_0057u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000Eu32 as i32;
const E_UNEXPECTED: HRESULT = 0x8000_FFFFu32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = 0x8004_0111u32 as i32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GUID(u32, u16, u16, [u8; 8]);
const fn guid(v: u128) -> GUID {
    GUID((v >> 96) as u32, (v >> 80) as u16, (v >> 64) as u16, (v as u64).to_be_bytes())
}
const IID_IUNKNOWN: GUID = guid(0x00000000_0000_0000_c000_000000000046);
const IID_ICLASSFACTORY: GUID = guid(0x00000001_0000_0000_c000_000000000046);
const IID_IENUMSTRING: GUID = guid(0x00000101_0000_0000_c000_000000000046);
const IID_ISPELLCHECKPROVIDERFACTORY: GUID = guid(0x9f671e11_77d6_4c92_aefb_615215e3a4be);
const IID_ISPELLCHECKPROVIDER: GUID = guid(0x73e976e0_8ed4_4eb1_80d7_1be0a16b0c38);
const IID_ICOMPREHENSIVESPELLCHECKPROVIDER: GUID = guid(0x0c58f8de_8e94_479e_9717_70c42c4ad2c3);
const IID_ISPELLINGERROR: GUID = guid(0xb7c82d61_fbe8_4b47_9b27_6c0d2e0de0a3);
const IID_IENUMSPELLINGERROR: GUID = guid(0x803e3bd4_2828_4410_8290_418d1d73c762);
/// CLSID of the provider factory.
pub const CLSID: GUID = guid(0x1293f93d_24aa_416c_aa0f_061234751878);

const CORRECTIVE_ACTION_GET_SUGGESTIONS: i32 = 1;
const WORDLIST_TYPE_IGNORE: i32 = 0;
const WORDLIST_TYPE_ADD: i32 = 1;
const LANG: &str = "dv-MV";
const MAX_TEXT: usize = 1 << 20;

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemAlloc(n: usize) -> *mut c_void;
}

/// A NUL-terminated copy in CoTaskMem (the caller frees it).
fn co_str(s: &[u16]) -> *mut u16 {
    let p = unsafe { CoTaskMemAlloc((s.len() + 1) * 2) } as *mut u16;
    if !p.is_null() {
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len());
            *p.add(s.len()) = 0;
        }
    }
    p
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
/// The UTF-16 text behind a PCWSTR (bounded).
unsafe fn read_str(p: *const u16) -> Option<Vec<u16>> {
    if p.is_null() {
        return None;
    }
    let mut n = 0;
    while n < MAX_TEXT && unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    Some(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
}
fn is_ours(tag: &[u16]) -> bool {
    let t = String::from_utf16_lossy(tag).to_ascii_lowercase();
    t == "dv-mv" || t == "dv"
}

/// Trace mode: a `trace.on` file next to the DLL holding a folder path (the
/// folder must be writable from the app-container host) logs calls to
/// `winspell.log` there.
fn log(msg: impl FnOnce() -> String) {
    static F: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    let f = F.get_or_init(|| {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleExW(flags: u32, addr: *const c_void, h: *mut *mut c_void) -> i32;
            fn GetModuleFileNameW(h: *mut c_void, buf: *mut u16, n: u32) -> u32;
        }
        let mut h = null_mut();
        if unsafe { GetModuleHandleExW(0x4 | 0x2, engine as *const c_void, &mut h) } == 0 {
            return None;
        }
        let mut buf = [0u16; 1024];
        let n = unsafe { GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        let dll = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        let spec = std::fs::read_to_string(dll.parent()?.join("trace.on")).ok()?;
        let dir = std::path::PathBuf::from(spec.trim());
        std::fs::OpenOptions::new().create(true).append(true).open(dir.join("winspell.log")).ok().map(std::sync::Mutex::new)
    });
    if let Some(f) = f {
        if let Ok(mut f) = f.lock() {
            use std::io::Write;
            let exe = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
            let _ = writeln!(f, "{} pid {} {}: {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0), std::process::id(), exe, msg());
        }
    }
}

fn engine() -> &'static dvspell::Engine {
    static E: OnceLock<dvspell::Engine> = OnceLock::new();
    E.get_or_init(dvspell::Engine::new)
}

// ---------------------------------------------------------------- COM plumbing

#[repr(C)]
struct IUnknownVtbl {
    QueryInterface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    AddRef: unsafe extern "system" fn(*mut c_void) -> u32,
    Release: unsafe extern "system" fn(*mut c_void) -> u32,
}

/// A COM object with one or two interfaces: vtable pointers first, then the
/// reference count and the data. Methods of the second interface receive a
/// pointer to `vt2` and step back one pointer to reach the object.
#[repr(C)]
struct Obj<D> {
    vt1: *const c_void,
    vt2: *const c_void,
    refs: AtomicU32,
    iids1: &'static [GUID],
    iids2: &'static [GUID],
    data: D,
}
unsafe impl<D> Sync for Obj<D> {}

fn new_obj<D>(vt1: *const c_void, iids1: &'static [GUID], vt2: *const c_void, iids2: &'static [GUID], data: D) -> *mut Obj<D> {
    LIVE.fetch_add(1, Ordering::AcqRel);
    Box::into_raw(Box::new(Obj { vt1, vt2, refs: AtomicU32::new(1), iids1, iids2, data }))
}
static LIVE: AtomicUsize = AtomicUsize::new(0);

unsafe fn from1<'a, D>(this: *mut c_void) -> &'a Obj<D> {
    unsafe { &*(this as *const Obj<D>) }
}
unsafe fn from2<'a, D>(this: *mut c_void) -> &'a Obj<D> {
    unsafe { &*((this as *const *const c_void).sub(1) as *const Obj<D>) }
}
unsafe fn qi<D>(o: &Obj<D>, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    let want = unsafe { *iid };
    let base = o as *const Obj<D> as *mut c_void;
    let p = if want == IID_IUNKNOWN || o.iids1.contains(&want) {
        base
    } else if o.iids2.contains(&want) {
        &o.vt2 as *const *const c_void as *mut c_void
    } else {
        unsafe { *out = null_mut() };
        return E_NOINTERFACE;
    };
    o.refs.fetch_add(1, Ordering::AcqRel);
    unsafe { *out = p };
    S_OK
}
unsafe fn release<D>(o: &Obj<D>) -> u32 {
    let n = o.refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(unsafe { Box::from_raw(o as *const Obj<D> as *mut Obj<D>) });
        LIVE.fetch_sub(1, Ordering::AcqRel);
    }
    n
}
macro_rules! unknown1 {
    ($d:ty, $qi:ident, $ar:ident, $rel:ident) => {
        unsafe extern "system" fn $qi(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
            unsafe { qi(from1::<$d>(this), iid, out) }
        }
        unsafe extern "system" fn $ar(this: *mut c_void) -> u32 {
            unsafe { from1::<$d>(this) }.refs.fetch_add(1, Ordering::AcqRel) + 1
        }
        unsafe extern "system" fn $rel(this: *mut c_void) -> u32 {
            unsafe { release(from1::<$d>(this)) }
        }
    };
}
macro_rules! unknown2 {
    ($d:ty, $qi:ident, $ar:ident, $rel:ident) => {
        unsafe extern "system" fn $qi(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
            unsafe { qi(from2::<$d>(this), iid, out) }
        }
        unsafe extern "system" fn $ar(this: *mut c_void) -> u32 {
            unsafe { from2::<$d>(this) }.refs.fetch_add(1, Ordering::AcqRel) + 1
        }
        unsafe extern "system" fn $rel(this: *mut c_void) -> u32 {
            unsafe { release(from2::<$d>(this)) }
        }
    };
}
fn guard(f: impl FnOnce() -> HRESULT) -> HRESULT {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(E_UNEXPECTED)
}

// ---------------------------------------------------------------- IEnumString

struct Strings {
    items: Vec<Vec<u16>>,
    pos: AtomicUsize,
}
#[repr(C)]
struct IEnumStringVtbl {
    base: IUnknownVtbl,
    Next: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16, *mut u32) -> HRESULT,
    Skip: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    Reset: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Clone: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}
unknown1!(Strings, es_qi, es_addref, es_release);
unsafe extern "system" fn es_next(this: *mut c_void, celt: u32, out: *mut *mut u16, fetched: *mut u32) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        let o = unsafe { from1::<Strings>(this) };
        let mut n = 0u32;
        while n < celt {
            let i = o.data.pos.load(Ordering::Acquire);
            let Some(s) = o.data.items.get(i) else { break };
            let p = co_str(s);
            if p.is_null() {
                return E_OUTOFMEMORY;
            }
            unsafe { *out.add(n as usize) = p };
            o.data.pos.store(i + 1, Ordering::Release);
            n += 1;
        }
        if !fetched.is_null() {
            unsafe { *fetched = n };
        }
        if n == celt { S_OK } else { S_FALSE }
    })
}
unsafe extern "system" fn es_skip(this: *mut c_void, n: u32) -> HRESULT {
    let o = unsafe { from1::<Strings>(this) };
    let i = o.data.pos.load(Ordering::Acquire) + n as usize;
    o.data.pos.store(i.min(o.data.items.len()), Ordering::Release);
    if i <= o.data.items.len() { S_OK } else { S_FALSE }
}
unsafe extern "system" fn es_reset(this: *mut c_void) -> HRESULT {
    unsafe { from1::<Strings>(this) }.data.pos.store(0, Ordering::Release);
    S_OK
}
unsafe extern "system" fn es_clone(this: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let o = unsafe { from1::<Strings>(this) };
    unsafe { *out = enum_strings(o.data.items.clone(), o.data.pos.load(Ordering::Acquire)) };
    S_OK
}
static ENUMSTRING_VTBL: IEnumStringVtbl = IEnumStringVtbl {
    base: IUnknownVtbl { QueryInterface: es_qi, AddRef: es_addref, Release: es_release },
    Next: es_next,
    Skip: es_skip,
    Reset: es_reset,
    Clone: es_clone,
};
static ENUMSTRING_IIDS: [GUID; 1] = [IID_IENUMSTRING];
fn enum_strings(items: Vec<Vec<u16>>, pos: usize) -> *mut c_void {
    new_obj(&ENUMSTRING_VTBL as *const _ as *const c_void, &ENUMSTRING_IIDS, null_mut(), &[], Strings { items, pos: AtomicUsize::new(pos) }) as *mut c_void
}

// ---------------------------------------------------------------- ISpellingError / IEnumSpellingError

struct SpellErr {
    start: u32,
    len: u32,
}
#[repr(C)]
struct ISpellingErrorVtbl {
    base: IUnknownVtbl,
    StartIndex: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    Length: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    CorrectiveAction: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT,
    Replacement: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
}
unknown1!(SpellErr, se_qi, se_addref, se_release);
unsafe extern "system" fn se_start(this: *mut c_void, v: *mut u32) -> HRESULT {
    if v.is_null() {
        return E_POINTER;
    }
    unsafe { *v = from1::<SpellErr>(this).data.start };
    S_OK
}
unsafe extern "system" fn se_len(this: *mut c_void, v: *mut u32) -> HRESULT {
    if v.is_null() {
        return E_POINTER;
    }
    unsafe { *v = from1::<SpellErr>(this).data.len };
    S_OK
}
unsafe extern "system" fn se_action(_: *mut c_void, v: *mut i32) -> HRESULT {
    if v.is_null() {
        return E_POINTER;
    }
    unsafe { *v = CORRECTIVE_ACTION_GET_SUGGESTIONS };
    S_OK
}
unsafe extern "system" fn se_replacement(_: *mut c_void, v: *mut *mut u16) -> HRESULT {
    if v.is_null() {
        return E_POINTER;
    }
    let p = co_str(&[]);
    unsafe { *v = p };
    if p.is_null() { E_OUTOFMEMORY } else { S_OK }
}
static SPELLERR_VTBL: ISpellingErrorVtbl = ISpellingErrorVtbl {
    base: IUnknownVtbl { QueryInterface: se_qi, AddRef: se_addref, Release: se_release },
    StartIndex: se_start,
    Length: se_len,
    CorrectiveAction: se_action,
    Replacement: se_replacement,
};
static SPELLERR_IIDS: [GUID; 1] = [IID_ISPELLINGERROR];

struct ErrList {
    items: Vec<(u32, u32)>,
    pos: AtomicUsize,
}
#[repr(C)]
struct IEnumSpellingErrorVtbl {
    base: IUnknownVtbl,
    Next: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}
unknown1!(ErrList, el_qi, el_addref, el_release);
unsafe extern "system" fn el_next(this: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        let o = unsafe { from1::<ErrList>(this) };
        let i = o.data.pos.fetch_add(1, Ordering::AcqRel);
        match o.data.items.get(i) {
            Some(&(start, len)) => {
                unsafe { *out = new_obj(&SPELLERR_VTBL as *const _ as *const c_void, &SPELLERR_IIDS, null_mut(), &[], SpellErr { start, len }) as *mut c_void };
                S_OK
            }
            None => {
                unsafe { *out = null_mut() };
                S_FALSE
            }
        }
    })
}
static ERRLIST_VTBL: IEnumSpellingErrorVtbl = IEnumSpellingErrorVtbl { base: IUnknownVtbl { QueryInterface: el_qi, AddRef: el_addref, Release: el_release }, Next: el_next };
static ERRLIST_IIDS: [GUID; 1] = [IID_IENUMSPELLINGERROR];

/// The spelling errors in `text`: (start, length) in UTF-16 units, sorted.
///
/// Thaana words are checked by the engine. Words in other scripts are not ours
/// to judge, but accepting them is wrong too: Chromium-based browsers (Edge,
/// Chrome) with several spellcheck languages mark a word only when EVERY
/// language reports the exact same (start, length), so a Divehi speller that
/// accepts English words hides every English typo. Instead each foreign word
/// is reported (no suggestions) and the other language's speller decides. As
/// the match is on exact spans and other spellers split words differently
/// ("e-mial" -> "mial", "dont't" and "foo.barr" whole), every plausible span is
/// reported: each combination of a word-run start and a word-run end inside
/// the token. Spans the other speller does not report are simply dropped.
///
/// Not reported (accepted, as before): tokens with Thaana letters (mixed
/// tokens such as an acronym with a Thaana suffix are left alone, as the
/// engine does), tokens with Arabic letters (quotations), and tokens with
/// digits, `@` or `://` (numbers, codes, addresses).
fn check_text(text: &[u16]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = engine().paragraph_issues(text).iter().map(|i| (i.start as u32, i.len as u32)).collect();
    out.extend(foreign_spans(text));
    out.sort_unstable();
    out.dedup();
    out
}

/// A word character of a non-Thaana word: a letter or `_` (digits make the token skipped).
fn word_unit(c: u16) -> bool {
    c == b'_' as u16 || (!(0xD800..=0xDFFF).contains(&c) && char::from_u32(c as u32).is_some_and(char::is_alphabetic))
}

/// The spans to report for words outside Thaana; see `check_text`.
fn foreign_spans(text: &[u16]) -> Vec<(u32, u32)> {
    const MAX_RUNS: usize = 12;
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if dvspell::issues::js_space(text[i]) {
            i += 1;
            continue;
        }
        let ts = i;
        while i < text.len() && !dvspell::issues::js_space(text[i]) {
            i += 1;
        }
        let tok = &text[ts..i];
        let skip = tok.iter().any(|&c| {
            dvspell::thaana::is_thaana(c)
                || (0x0600..=0x06FF).contains(&c) && c != 0x060C && c != 0x061B && c != 0x061F // Arabic letters/digits, not Divehi's ، ؛ ؟
                || (0xFB50..=0xFDFF).contains(&c)
                || (0xFE70..=0xFEFF).contains(&c) && c != 0xFEFF
                || (b'0' as u16..=b'9' as u16).contains(&c)
                || c == b'@' as u16
        }) || tok.windows(3).any(|w| w == [b':' as u16, b'/' as u16, b'/' as u16]);
        if skip {
            continue;
        }
        // Word runs in the token.
        let mut runs = Vec::new();
        let mut j = 0;
        while j < tok.len() {
            if word_unit(tok[j]) {
                let s = j;
                while j < tok.len() && word_unit(tok[j]) {
                    j += 1;
                }
                runs.push((s, j));
            } else {
                j += 1;
            }
        }
        let span = |s: usize, e: usize| ((ts + s) as u32, (e - s) as u32);
        if runs.len() > MAX_RUNS {
            // A long chain (a path, a list): each run, and the whole.
            out.extend(runs.iter().map(|&(s, e)| span(s, e)));
            out.push(span(runs[0].0, runs[runs.len() - 1].1));
            continue;
        }
        // A run end may also take a following '.' (an abbreviation).
        let mut ends = Vec::new();
        for &(_, e) in &runs {
            ends.push(e);
            if tok.get(e) == Some(&(b'.' as u16)) {
                ends.push(e + 1);
            }
        }
        for &(s, _) in &runs {
            out.extend(ends.iter().filter(|&&e| e > s).map(|&e| span(s, e)));
        }
    }
    out
}
unsafe fn check_into(text: *const u16, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let Some(t) = (unsafe { read_str(text) }) else { return E_POINTER };
    let items = check_text(&t);
    unsafe { *out = new_obj(&ERRLIST_VTBL as *const _ as *const c_void, &ERRLIST_IIDS, null_mut(), &[], ErrList { items, pos: AtomicUsize::new(0) }) as *mut c_void };
    S_OK
}

// ---------------------------------------------------------------- ISpellCheckProvider (+ IComprehensiveSpellCheckProvider)

struct Provider;
#[repr(C)]
struct ISpellCheckProviderVtbl {
    base: IUnknownVtbl,
    LanguageTag: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
    Check: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
    Suggest: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
    GetOptionValue: unsafe extern "system" fn(*mut c_void, *const u16, *mut u8) -> HRESULT,
    SetOptionValue: unsafe extern "system" fn(*mut c_void, *const u16, u8) -> HRESULT,
    OptionIds: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    Id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
    LocalizedName: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT,
    GetOptionDescription: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
    InitializeWordlist: unsafe extern "system" fn(*mut c_void, i32, *mut c_void) -> HRESULT,
}
#[repr(C)]
struct IComprehensiveVtbl {
    base: IUnknownVtbl,
    ComprehensiveCheck: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
}
unknown1!(Provider, pr_qi, pr_addref, pr_release);
unknown2!(Provider, pc_qi, pc_addref, pc_release);

fn out_str(out: *mut *mut u16, s: &str) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let p = co_str(&w(s));
    unsafe { *out = p };
    if p.is_null() { E_OUTOFMEMORY } else { S_OK }
}
unsafe extern "system" fn pr_tag(_: *mut c_void, out: *mut *mut u16) -> HRESULT {
    out_str(out, LANG)
}
unsafe extern "system" fn pr_check(_: *mut c_void, text: *const u16, out: *mut *mut c_void) -> HRESULT {
    guard(|| unsafe { check_into(text, out) })
}
unsafe extern "system" fn pc_check(_: *mut c_void, text: *const u16, out: *mut *mut c_void) -> HRESULT {
    guard(|| unsafe { check_into(text, out) })
}
unsafe extern "system" fn pr_suggest(_: *mut c_void, word: *const u16, out: *mut *mut c_void) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        let Some(t) = (unsafe { read_str(word) }) else { return E_POINTER };
        // The suggestions for the (first) issue in the text, whole text with the fix in place.
        let issues = engine().paragraph_issues(&t);
        let items: Vec<Vec<u16>> = issues
            .first()
            .map(|i| {
                i.suggestions
                    .iter()
                    .map(|s| {
                        let mut full = t[..i.start].to_vec();
                        full.extend_from_slice(s);
                        full.extend_from_slice(&t[i.start + i.len..]);
                        full
                    })
                    .collect()
            })
            .unwrap_or_default();
        unsafe { *out = enum_strings(items, 0) };
        S_OK
    })
}
unsafe extern "system" fn pr_get_option(_: *mut c_void, _: *const u16, _: *mut u8) -> HRESULT {
    E_INVALIDARG
}
unsafe extern "system" fn pr_set_option(_: *mut c_void, _: *const u16, _: u8) -> HRESULT {
    E_INVALIDARG
}
unsafe extern "system" fn pr_option_ids(_: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = enum_strings(Vec::new(), 0) };
    S_OK
}
unsafe extern "system" fn pr_id(_: *mut c_void, out: *mut *mut u16) -> HRESULT {
    out_str(out, "DhivehiSpeller")
}
unsafe extern "system" fn pr_name(_: *mut c_void, out: *mut *mut u16) -> HRESULT {
    out_str(out, "Dhivehi Speller")
}
unsafe extern "system" fn pr_option_desc(_: *mut c_void, _: *const u16, out: *mut *mut c_void) -> HRESULT {
    if !out.is_null() {
        unsafe { *out = null_mut() };
    }
    E_INVALIDARG
}
#[repr(C)]
struct IEnumStringCallVtbl {
    base: IUnknownVtbl,
    Next: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16, *mut u32) -> HRESULT,
}
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(p: *mut c_void);
}
/// The user's added and ignored words (from the Windows user dictionaries).
unsafe extern "system" fn pr_wordlist(_: *mut c_void, kind: i32, words: *mut c_void) -> HRESULT {
    guard(|| {
        if words.is_null() || !(kind == WORDLIST_TYPE_IGNORE || kind == WORDLIST_TYPE_ADD) {
            return S_OK;
        }
        let vt = unsafe { &**(words as *const *const IEnumStringCallVtbl) };
        for _ in 0..1_000_000 {
            let mut p: *mut u16 = null_mut();
            let mut got = 0u32;
            let hr = unsafe { (vt.Next)(words, 1, &mut p, &mut got) };
            if hr != S_OK || got == 0 || p.is_null() {
                break;
            }
            if let Some(s) = unsafe { read_str(p) } {
                engine().add_user_word(&s);
            }
            unsafe { CoTaskMemFree(p as *mut c_void) };
        }
        S_OK
    })
}
static PROVIDER_VTBL: ISpellCheckProviderVtbl = ISpellCheckProviderVtbl {
    base: IUnknownVtbl { QueryInterface: pr_qi, AddRef: pr_addref, Release: pr_release },
    LanguageTag: pr_tag,
    Check: pr_check,
    Suggest: pr_suggest,
    GetOptionValue: pr_get_option,
    SetOptionValue: pr_set_option,
    OptionIds: pr_option_ids,
    Id: pr_id,
    LocalizedName: pr_name,
    GetOptionDescription: pr_option_desc,
    InitializeWordlist: pr_wordlist,
};
static COMPREHENSIVE_VTBL: IComprehensiveVtbl = IComprehensiveVtbl { base: IUnknownVtbl { QueryInterface: pc_qi, AddRef: pc_addref, Release: pc_release }, ComprehensiveCheck: pc_check };
static PROVIDER_IIDS: [GUID; 1] = [IID_ISPELLCHECKPROVIDER];
static COMPREHENSIVE_IIDS: [GUID; 1] = [IID_ICOMPREHENSIVESPELLCHECKPROVIDER];

// ---------------------------------------------------------------- ISpellCheckProviderFactory

struct Factory;
#[repr(C)]
struct IFactoryVtbl {
    base: IUnknownVtbl,
    SupportedLanguages: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    IsSupported: unsafe extern "system" fn(*mut c_void, *const u16, *mut i32) -> HRESULT,
    CreateSpellCheckProvider: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
}
unknown1!(Factory, fa_qi, fa_addref, fa_release);
unsafe extern "system" fn fa_langs(_: *mut c_void, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = enum_strings(vec![w(LANG), w("dv")], 0) };
    S_OK
}
unsafe extern "system" fn fa_supported(_: *mut c_void, tag: *const u16, out: *mut i32) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        let t = unsafe { read_str(tag) }.unwrap_or_default();
        let ok = is_ours(&t);
        log(|| format!("IsSupported({}) -> {ok}", String::from_utf16_lossy(&t)));
        unsafe { *out = i32::from(ok) };
        S_OK
    })
}
unsafe extern "system" fn fa_create(_: *mut c_void, tag: *const u16, out: *mut *mut c_void) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        unsafe { *out = null_mut() };
        let t = unsafe { read_str(tag) }.unwrap_or_default();
        log(|| format!("CreateSpellCheckProvider({})", String::from_utf16_lossy(&t)));
        if !is_ours(&t) {
            return E_INVALIDARG;
        }
        // Build the engine now (about half a second, once per process).
        let _ = engine();
        unsafe {
            *out = new_obj(
                &PROVIDER_VTBL as *const _ as *const c_void,
                &PROVIDER_IIDS,
                &COMPREHENSIVE_VTBL as *const _ as *const c_void,
                &COMPREHENSIVE_IIDS,
                Provider,
            ) as *mut c_void
        };
        S_OK
    })
}
static FACTORY_VTBL: IFactoryVtbl = IFactoryVtbl {
    base: IUnknownVtbl { QueryInterface: fa_qi, AddRef: fa_addref, Release: fa_release },
    SupportedLanguages: fa_langs,
    IsSupported: fa_supported,
    CreateSpellCheckProvider: fa_create,
};
static FACTORY_IIDS: [GUID; 1] = [IID_ISPELLCHECKPROVIDERFACTORY];

// ---------------------------------------------------------------- class factory and exports

struct ClassFactory;
#[repr(C)]
struct IClassFactoryVtbl {
    base: IUnknownVtbl,
    CreateInstance: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    LockServer: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}
unknown1!(ClassFactory, cf_qi, cf_addref, cf_release);
unsafe extern "system" fn cf_create(_: *mut c_void, outer: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    guard(|| {
        if out.is_null() {
            return E_POINTER;
        }
        unsafe { *out = null_mut() };
        if !outer.is_null() {
            return CLASS_E_NOAGGREGATION;
        }
        let f = new_obj(&FACTORY_VTBL as *const _ as *const c_void, &FACTORY_IIDS, null_mut(), &[], Factory);
        let hr = unsafe { qi(&*f, iid, out) };
        unsafe { release(&*f) };
        hr
    })
}
unsafe extern "system" fn cf_lock(_: *mut c_void, lock: i32) -> HRESULT {
    if lock != 0 {
        LIVE.fetch_add(1, Ordering::AcqRel);
    } else {
        LIVE.fetch_sub(1, Ordering::AcqRel);
    }
    S_OK
}
static CLASSFACTORY_VTBL: IClassFactoryVtbl = IClassFactoryVtbl { base: IUnknownVtbl { QueryInterface: cf_qi, AddRef: cf_addref, Release: cf_release }, CreateInstance: cf_create, LockServer: cf_lock };
static CLASSFACTORY_IIDS: [GUID; 1] = [IID_ICLASSFACTORY];

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    guard(|| {
        if clsid.is_null() || iid.is_null() || out.is_null() {
            return E_POINTER;
        }
        unsafe { *out = null_mut() };
        log(|| "DllGetClassObject".into());
        if unsafe { *clsid } != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let f = new_obj(&CLASSFACTORY_VTBL as *const _ as *const c_void, &CLASSFACTORY_IIDS, null_mut(), &[], ClassFactory);
        let hr = unsafe { qi(&*f, iid, out) };
        unsafe { release(&*f) };
        hr
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    // The engine lives for the process; staying loaded avoids rebuilding it.
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn errors_and_tags() {
        assert!(is_ours(&w("dv-MV")) && is_ours(&w("DV-mv")) && !is_ours(&w("en-US")));
        let t = w("ތިޔަ މިކސން ވާހަކަ");
        assert_eq!(check_text(&t), vec![(5, 6)]);
    }
    fn spans(s: &str) -> Vec<(u32, u32)> {
        check_text(&w(s))
    }
    #[test]
    fn foreign_words_are_left_to_the_other_speller() {
        // Each word, without surrounding punctuation; the other speller decides.
        assert_eq!(spans("teh quick"), vec![(0, 3), (4, 5)]);
        assert_eq!(spans("(brwon), teh."), vec![(1, 5), (9, 3), (9, 4)]);
        // Inner punctuation: every combination of run starts and ends.
        assert_eq!(spans("e-mial"), vec![(0, 1), (0, 6), (2, 4)]);
        assert_eq!(spans("dont't"), vec![(0, 4), (0, 6), (5, 1)]);
        assert_eq!(spans("a_bcd"), vec![(0, 5)]);
        assert_eq!(spans("café"), vec![(0, 4)]);
        // Numbers, punctuation, codes and addresses: never reported.
        for s in ["123", "1,234", "3.14", "12abc", "abc12", "-- ... !?", "@user", "http://example.com", "، ؛ ؟"] {
            assert_eq!(spans(s), vec![], "{s}");
        }
        // Thaana as before; mixed Thaana/Latin tokens and Arabic quotations accepted.
        assert_eq!(spans("ތިޔަ މިކސން teh"), vec![(5, 6), (12, 3)]);
        assert_eq!(spans("UNDPއިން ހާ-teh ދިވެހިteh"), vec![]);
        assert_eq!(spans("بسم الله"), vec![]);
        // A long chain stays bounded.
        let long = (0..40).map(|_| "ab").collect::<Vec<_>>().join(".");
        assert_eq!(spans(&long).len(), 41);
    }
}
