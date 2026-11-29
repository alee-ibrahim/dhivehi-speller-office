//! dvspell_addin.dll: a native Word COM add-in (IDTExtensibility2) that makes
//! Thaana text checkable. No dependencies: the few COM interfaces involved are
//! declared here by hand (IUnknown, IDispatch, IClassFactory, connection points,
//! IDTExtensibility2), and Word is driven through late-bound IDispatch calls.
//!
//! Word never asks a speller about text marked "Do not check spelling", and
//! hides all squiggles in a document saved with "Hide spelling errors". On every
//! document Word opens or creates (ApplicationEvents4 via a connection point),
//! this add-in:
//!   - clears "Do not check spelling" on Thaana text (U+0780-U+07BF, plus the
//!     punctuation, digits and spaces between Thaana words) and tags it Divehi
//!     (LCID 1125); Latin and other foreign-letter text keeps its setting;
//!   - turns "Hide spelling errors in this document" back off.
//! The document's saved state is kept (no "save changes?" prompt; nothing is
//! written unless the user saves), no tracked change is created (Track Changes
//! is paused and restored), read-only and protected documents are skipped
//! (Protected View documents raise no open event), and every entry point is
//! guarded: no panic or COM error ever reaches Word.
//!
//! Trace mode: a `trace.on` file next to the DLL (its content may name the log
//! folder) logs to `addin.log`.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::c_void;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

// ---------------------------------------------------------------- COM basics

type HRESULT = i32;
const S_OK: HRESULT = 0;
const S_FALSE: HRESULT = 1;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_POINTER: HRESULT = 0x8000_4003u32 as i32;
const E_NOTIMPL: HRESULT = 0x8000_4001u32 as i32;
const E_UNEXPECTED: HRESULT = 0x8000_FFFFu32 as i32;
const CLASS_E_NOAGGREGATION: HRESULT = 0x8004_0110u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: HRESULT = 0x8004_0111u32 as i32;
const DISP_E_MEMBERNOTFOUND: HRESULT = 0x8002_0003u32 as i32;
const DISP_E_UNKNOWNNAME: HRESULT = 0x8002_0006u32 as i32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GUID(u32, u16, u16, [u8; 8]);
const fn guid(v: u128) -> GUID {
    GUID((v >> 96) as u32, (v >> 80) as u16, (v >> 64) as u16, (v as u64).to_be_bytes())
}
const IID_IUNKNOWN: GUID = guid(0x00000000_0000_0000_c000_000000000046);
const IID_IDISPATCH: GUID = guid(0x00020400_0000_0000_c000_000000000046);
const IID_ICLASSFACTORY: GUID = guid(0x00000001_0000_0000_c000_000000000046);
const IID_ICONNECTIONPOINTCONTAINER: GUID = guid(0xb196b284_bab4_101a_b69c_00aa00341d07);
const IID_IDTEXTENSIBILITY2: GUID = guid(0xb65ad801_abaf_11d0_bb8b_00a0c90f2744);
/// Word ApplicationEvents4 (a dispinterface).
const IID_APPEVENTS4: GUID = guid(0x00020a01_0000_0000_c000_000000000046);
const GUID_NULL: GUID = GUID(0, 0, 0, [0; 8]);
/// CLSID of the add-in class; ProgId `DhivehiSpeller.Connect`.
pub const CLSID: GUID = guid(0x5870369d_956f_4f74_ae69_41a1ea61f28a);

/// VARIANT (x64: 24 bytes: vt, 3 reserved words, 16-byte value).
#[repr(C)]
struct VARIANT {
    vt: u16,
    r: [u16; 3],
    val: [u64; 2],
}
const VT_EMPTY: u16 = 0;
const VT_I2: u16 = 2;
const VT_I4: u16 = 3;
const VT_BSTR: u16 = 8;
const VT_DISPATCH: u16 = 9;
const VT_BOOL: u16 = 11;
const VT_UI4: u16 = 19;
const VT_INT: u16 = 22;

#[repr(C)]
struct DISPPARAMS {
    rgvarg: *mut VARIANT,
    rgdispidNamedArgs: *mut i32,
    cArgs: u32,
    cNamedArgs: u32,
}
const DISPATCH_METHOD: u16 = 1;
const DISPATCH_PROPERTYGET: u16 = 2;
const DISPATCH_PROPERTYPUT: u16 = 4;
const DISPID_PROPERTYPUT: i32 = -3;

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysAllocStringLen(s: *const u16, len: u32) -> *mut u16;
    fn SysStringLen(s: *const u16) -> u32;
    fn VariantClear(v: *mut VARIANT) -> HRESULT;
}

#[repr(C)]
struct IUnknownVtbl {
    QueryInterface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    AddRef: unsafe extern "system" fn(*mut c_void) -> u32,
    Release: unsafe extern "system" fn(*mut c_void) -> u32,
}
#[repr(C)]
struct IDispatchVtbl {
    base: IUnknownVtbl,
    GetTypeInfoCount: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    GetTypeInfo: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT,
    GetIDsOfNames: unsafe extern "system" fn(*mut c_void, *const GUID, *const *const u16, u32, u32, *mut i32) -> HRESULT,
    Invoke: unsafe extern "system" fn(*mut c_void, i32, *const GUID, u32, u16, *mut DISPPARAMS, *mut VARIANT, *mut c_void, *mut u32) -> HRESULT,
}
#[repr(C)]
struct IConnectionPointContainerVtbl {
    base: IUnknownVtbl,
    EnumConnectionPoints: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    FindConnectionPoint: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}
#[repr(C)]
struct IConnectionPointVtbl {
    base: IUnknownVtbl,
    GetConnectionInterface: unsafe extern "system" fn(*mut c_void, *mut GUID) -> HRESULT,
    GetConnectionPointContainer: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    Advise: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut u32) -> HRESULT,
    Unadvise: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
}
#[repr(C)]
struct IClassFactoryVtbl {
    base: IUnknownVtbl,
    CreateInstance: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    LockServer: unsafe extern "system" fn(*mut c_void, i32) -> HRESULT,
}
#[repr(C)]
struct IDTExtensibility2Vtbl {
    disp: IDispatchVtbl,
    OnConnection: unsafe extern "system" fn(*mut c_void, *mut c_void, i32, *mut c_void, *mut *mut c_void) -> HRESULT,
    OnDisconnection: unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> HRESULT,
    OnAddInsUpdate: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    OnStartupComplete: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
    OnBeginShutdown: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

/// An owned COM interface pointer (released on drop).
struct Com(*mut c_void);
impl Com {
    /// Take a borrowed pointer (AddRef).
    unsafe fn borrowed(p: *mut c_void) -> Option<Com> {
        if p.is_null() {
            return None;
        }
        unsafe { (vt::<IUnknownVtbl>(p).AddRef)(p) };
        Some(Com(p))
    }
    fn query(&self, iid: &GUID) -> Option<Com> {
        let mut out = null_mut();
        let hr = unsafe { (vt::<IUnknownVtbl>(self.0).QueryInterface)(self.0, iid, &mut out) };
        (hr >= 0 && !out.is_null()).then_some(Com(out))
    }
}
impl Clone for Com {
    fn clone(&self) -> Com {
        unsafe { (vt::<IUnknownVtbl>(self.0).AddRef)(self.0) };
        Com(self.0)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { (vt::<IUnknownVtbl>(self.0).Release)(self.0) };
    }
}
unsafe fn vt<'a, T>(p: *mut c_void) -> &'a T {
    unsafe { &**(p as *const *const T) }
}

// ---------------------------------------------------------------- trace

fn module_dir() -> Option<std::path::PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleExW(flags: u32, addr: *const c_void, h: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(h: *mut c_void, buf: *mut u16, n: u32) -> u32;
    }
    let mut h = null_mut();
    if unsafe { GetModuleHandleExW(0x4 | 0x2, module_dir as *const c_void, &mut h) } == 0 {
        return None;
    }
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(|p| p.to_path_buf())
}
fn log_file() -> Option<&'static std::sync::Mutex<std::fs::File>> {
    static F: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
    F.get_or_init(|| {
        let spec = std::fs::read_to_string(module_dir()?.join("trace.on")).ok()?;
        let dir = match spec.trim() {
            "" => std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DhivehiSpeller"),
            p => std::path::PathBuf::from(p),
        };
        let _ = std::fs::create_dir_all(&dir);
        std::fs::OpenOptions::new().create(true).append(true).open(dir.join("addin.log")).ok().map(std::sync::Mutex::new)
    })
    .as_ref()
}
fn log(msg: impl FnOnce() -> String) {
    if let Some(f) = log_file() {
        if let Ok(mut f) = f.lock() {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let _ = writeln!(f, "{t:.3} {}", msg());
        }
    }
}

// ---------------------------------------------------------------- late binding

/// A VARIANT cleared on drop.
struct Var(VARIANT);
impl Drop for Var {
    fn drop(&mut self) {
        unsafe { VariantClear(&mut self.0) };
    }
}
impl Var {
    fn empty() -> Var {
        Var(VARIANT { vt: VT_EMPTY, r: [0; 3], val: [0; 2] })
    }
    fn i4(v: i32) -> Var {
        Var(VARIANT { vt: VT_I4, r: [0; 3], val: [v as u32 as u64, 0] })
    }
    fn boolean(v: bool) -> Var {
        Var(VARIANT { vt: VT_BOOL, r: [0; 3], val: [if v { 0xFFFF } else { 0 }, 0] })
    }
    fn string(s: &str) -> Var {
        let w: Vec<u16> = s.encode_utf16().collect();
        let b = unsafe { SysAllocStringLen(w.as_ptr(), w.len() as u32) };
        Var(VARIANT { vt: VT_BSTR, r: [0; 3], val: [b as u64, 0] })
    }
    /// Takes ownership of one reference.
    fn dispatch(d: Com) -> Var {
        let p = d.0;
        std::mem::forget(d);
        Var(VARIANT { vt: VT_DISPATCH, r: [0; 3], val: [p as u64, 0] })
    }
    fn as_i32(&self) -> Option<i32> {
        let lo = self.0.val[0];
        match self.0.vt {
            VT_I4 | VT_INT | VT_UI4 => Some(lo as u32 as i32),
            VT_I2 => Some(lo as u16 as i16 as i32),
            VT_BOOL => Some(lo as u16 as i16 as i32),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        self.as_i32().map(|v| v != 0)
    }
    fn as_wide(&self) -> Option<Vec<u16>> {
        if self.0.vt != VT_BSTR {
            return None;
        }
        let p = self.0.val[0] as *const u16;
        if p.is_null() {
            return Some(Vec::new());
        }
        let n = unsafe { SysStringLen(p) } as usize;
        Some(unsafe { std::slice::from_raw_parts(p, n) }.to_vec())
    }
    fn as_disp(&self) -> Option<Com> {
        if self.0.vt != VT_DISPATCH {
            return None;
        }
        unsafe { Com::borrowed(self.0.val[0] as *mut c_void) }
    }
}

fn dispid(d: &Com, name: &str) -> Option<i32> {
    let w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let p = w.as_ptr();
    let mut id = 0;
    let hr = unsafe { (vt::<IDispatchVtbl>(d.0).GetIDsOfNames)(d.0, &GUID_NULL, &p, 1, 0x0409, &mut id) };
    (hr >= 0).then_some(id)
}

/// Call `name` with `args` (natural order).
fn invoke(d: &Com, name: &str, flags: u16, args: Vec<Var>) -> Option<Var> {
    let id = dispid(d, name)?;
    // DISPPARAMS wants the arguments in reverse order.
    let mut raw: Vec<VARIANT> = args.iter().rev().map(|a| VARIANT { vt: a.0.vt, r: a.0.r, val: a.0.val }).collect();
    let mut named = DISPID_PROPERTYPUT;
    let put = flags == DISPATCH_PROPERTYPUT;
    let mut params = DISPPARAMS {
        rgvarg: if raw.is_empty() { null_mut() } else { raw.as_mut_ptr() },
        rgdispidNamedArgs: if put { &mut named } else { null_mut() },
        cArgs: raw.len() as u32,
        cNamedArgs: u32::from(put),
    };
    let mut res = Var::empty();
    let hr = unsafe { (vt::<IDispatchVtbl>(d.0).Invoke)(d.0, id, &GUID_NULL, 0x0409, flags, &mut params, if put { null_mut() } else { &mut res.0 }, null_mut(), null_mut()) };
    drop(raw); // bitwise copies: the owners in `args` clear them
    drop(args);
    (hr >= 0).then_some(res)
}
fn get(d: &Com, name: &str) -> Option<Var> {
    invoke(d, name, DISPATCH_PROPERTYGET, Vec::new())
}
fn get_args(d: &Com, name: &str, args: Vec<Var>) -> Option<Var> {
    invoke(d, name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
}
fn put(d: &Com, name: &str, v: Var) -> bool {
    invoke(d, name, DISPATCH_PROPERTYPUT, vec![v]).is_some()
}
fn call(d: &Com, name: &str, args: Vec<Var>) -> Option<Var> {
    invoke(d, name, DISPATCH_METHOD, args)
}
fn get_disp(d: &Com, name: &str) -> Option<Com> {
    get(d, name)?.as_disp()
}
fn get_i32(d: &Com, name: &str) -> Option<i32> {
    get(d, name)?.as_i32()
}
fn get_bool(d: &Com, name: &str) -> Option<bool> {
    get(d, name)?.as_bool()
}
fn get_text(d: &Com, name: &str) -> Vec<u16> {
    get(d, name).and_then(|v| v.as_wide()).unwrap_or_default()
}

// ---------------------------------------------------------------- the fix

const DIVEHI: i32 = 1125;
const WD_TRUE: i32 = -1;
const WD_NO_PROTECTION: i32 = -1;
const CR: u16 = 13;

fn is_thaana(c: u16) -> bool {
    (0x0780..=0x07BF).contains(&c)
}
fn is_latin(c: u16) -> bool {
    (65..=90).contains(&c) || (97..=122).contains(&c)
}
fn is_foreign_letter(c: u16) -> bool {
    !is_thaana(c) && char::from_u32(c as u32).is_some_and(char::is_alphabetic)
}

fn sub_range(r: &Com, a: i32, b: i32) -> Option<Com> {
    let s = get_disp(r, "Duplicate")?;
    call(&s, "SetRange", vec![Var::i4(a), Var::i4(b)])?;
    Some(s)
}
fn enable(r: &Com) -> bool {
    put(r, "NoProofing", Var::boolean(false)) && put(r, "LanguageIDOther", Var::i4(DIVEHI))
}

/// Maximal stretches of non-Thaana text (not crossing a paragraph mark) that contain a foreign letter.
fn foreign_stretches(t: &[u16]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if is_thaana(t[i]) || t[i] == CR {
            i += 1;
            continue;
        }
        let a = i;
        let mut letter = false;
        while i < t.len() && !is_thaana(t[i]) && t[i] != CR {
            letter |= is_foreign_letter(t[i]);
            i += 1;
        }
        if letter {
            out.push((a, i));
        }
    }
    out
}

/// One range with some "Do not check spelling" text: re-enable its Thaana.
fn fix_range(r: &Com, all_marked: bool) -> usize {
    let text = get_text(r, "Text");
    if !text.iter().any(|&c| is_thaana(c)) {
        return 0;
    }
    if !text.iter().any(|&c| is_latin(c)) {
        return usize::from(enable(r));
    }
    let (Some(start), Some(end)) = (get_i32(r, "Start"), get_i32(r, "End")) else { return 0 };
    if text.len() as i32 != end - start {
        return 0; // fields or hidden text: offsets unreliable, leave it
    }
    if all_marked {
        if !enable(r) {
            return 0;
        }
        for (a, b) in foreign_stretches(&text) {
            if let Some(s) = sub_range(r, start + a as i32, start + b as i32) {
                put(&s, "NoProofing", Var::boolean(true));
            }
        }
        return 1;
    }
    let mut n = 0;
    let mut k = 0;
    while k < text.len() {
        if !is_thaana(text[k]) {
            k += 1;
            continue;
        }
        let (a, mut last) = (k, k);
        while k < text.len() && !is_latin(text[k]) && text[k] != CR {
            if is_thaana(text[k]) {
                last = k;
            }
            k += 1;
        }
        if let Some(s) = sub_range(r, start + a as i32, start + last as i32 + 1) {
            n += usize::from(enable(&s));
        }
    }
    n
}

/// Arabic letters (a quotation), not the Arabic comma, semicolon and question mark Dhivehi uses.
fn is_arabic_letter(c: u16) -> bool {
    (0x0621..=0x064A).contains(&c) || (0x066E..=0x06D3).contains(&c) || (0xFB50..=0xFDFB).contains(&c) || (0xFE70..=0xFEFC).contains(&c)
}

/// One story (main text, a header, a text box …): "Do not check spelling"
/// first, then Thaana tagged with another complex-script language.
fn fix_story(story: &Com) -> usize {
    fix_story_noproof(story) + fix_story_language(story)
}

/// Thaana tagged with another complex-script language (Arabic, English …) is
/// never sent to the Divehi speller: tag it Divehi. The complex-script
/// language only matters for Thaana and Arabic script, so the whole story is
/// re-tagged in one step unless it quotes Arabic, which keeps its own tag.
fn fix_story_language(story: &Com) -> usize {
    if get_i32(story, "LanguageIDOther") == Some(DIVEHI) {
        return 0;
    }
    let text = get_text(story, "Text");
    if !text.iter().any(|&c| is_thaana(c)) {
        return 0;
    }
    if !text.iter().any(|&c| is_arabic_letter(c)) {
        return usize::from(put(story, "LanguageIDOther", Var::i4(DIVEHI)));
    }
    let mut n = 0;
    let Some(paras) = get_disp(story, "Paragraphs") else { return 0 };
    let mut p = get_disp(&paras, "First");
    let mut steps = 0;
    while let Some(para) = p {
        steps += 1;
        if steps > 200_000 {
            break;
        }
        if let Some(pr) = get_disp(&para, "Range") {
            n += retag_paragraph(&pr);
        }
        p = call(&para, "Next", Vec::new()).and_then(|v| v.as_disp());
    }
    n
}

/// Tag one paragraph's Thaana Divehi (whole paragraph unless it quotes Arabic).
fn retag_paragraph(pr: &Com) -> usize {
    if get_i32(pr, "LanguageIDOther") == Some(DIVEHI) {
        return 0;
    }
    let t = get_text(pr, "Text");
    if !t.iter().any(|&c| is_thaana(c)) || t.iter().any(|&c| is_arabic_letter(c)) {
        return 0;
    }
    usize::from(put(pr, "LanguageIDOther", Var::i4(DIVEHI)))
}

/// The paragraph being typed in: new text inherits "Do not check spelling" or
/// a non-Divehi language from its surroundings, so make it checkable too.
fn fix_paragraph(pr: &Com) -> usize {
    let t = get_text(pr, "Text");
    if !t.iter().any(|&c| is_thaana(c)) {
        return 0;
    }
    let np = get_i32(pr, "NoProofing").unwrap_or(0);
    let mut n = if np != 0 { fix_range(pr, np == WD_TRUE) } else { 0 };
    n += retag_paragraph(pr);
    n
}

fn fix_story_noproof(story: &Com) -> usize {
    let np = get_i32(story, "NoProofing").unwrap_or(0);
    if np == 0 {
        return 0;
    }
    if np == WD_TRUE {
        return fix_range(story, true);
    }
    // Partly marked: enable the whole story at once, then put the mark back on
    // the foreign-letter stretches that had it (cheap when foreign text is sparse).
    let text = get_text(story, "Text");
    if !text.iter().any(|&c| is_thaana(c)) {
        return 0;
    }
    if let (Some(s0), Some(e0)) = (get_i32(story, "Start"), get_i32(story, "End")) {
        if text.len() as i32 == e0 - s0 {
            let stretches = foreign_stretches(&text);
            if stretches.len() <= 2000 {
                let marked: Vec<(usize, usize)> = stretches
                    .into_iter()
                    .filter(|&(a, b)| sub_range(story, s0 + a as i32, s0 + b as i32).and_then(|s| get_i32(&s, "NoProofing")).unwrap_or(0) != 0)
                    .collect();
                if !enable(story) {
                    return 0;
                }
                for (a, b) in marked {
                    if let Some(s) = sub_range(story, s0 + a as i32, s0 + b as i32) {
                        put(&s, "NoProofing", Var::boolean(true));
                    }
                }
                return 1;
            }
        }
    }
    // Fallback: paragraph by paragraph.
    let mut n = 0;
    let Some(paras) = get_disp(story, "Paragraphs") else { return 0 };
    let mut p = get_disp(&paras, "First");
    let mut steps = 0;
    while let Some(para) = p {
        steps += 1;
        if steps > 200_000 {
            break;
        }
        if let Some(pr) = get_disp(&para, "Range") {
            let pnp = get_i32(&pr, "NoProofing").unwrap_or(0);
            if pnp != 0 {
                n += fix_range(&pr, pnp == WD_TRUE);
            }
        }
        p = call(&para, "Next", Vec::new()).and_then(|v| v.as_disp());
    }
    n
}

thread_local! {
    static APP: RefCell<Option<Com>> = const { RefCell::new(None) };
    static DONE: RefCell<HashSet<Vec<u16>>> = RefCell::new(HashSet::new());
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// The selection moved (typing or clicking) since the last paragraph check.
    static PENDING: Cell<bool> = const { Cell::new(false) };
    static LAST_MOVE: Cell<Option<Instant>> = const { Cell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
}
fn app() -> Option<Com> {
    APP.with(|a| a.borrow().clone())
}

// ---------------------------------------------------------------- typing

#[link(name = "user32")]
unsafe extern "system" {
    fn SetTimer(hwnd: *mut c_void, id: usize, ms: u32, proc_: Option<unsafe extern "system" fn(*mut c_void, u32, usize, u32)>) -> usize;
    fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
}
/// How often the timer looks, and how long typing must pause before a check.
const TICK_MS: u32 = 500;
const QUIET_MS: u128 = 700;

/// Runs on Word's UI thread (timer messages go through Word's message loop).
unsafe extern "system" fn on_tick(_: *mut c_void, _: u32, _: usize, _: u32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !PENDING.with(Cell::get) || BUSY.with(Cell::get) {
            return;
        }
        if LAST_MOVE.with(Cell::get).is_some_and(|t| t.elapsed().as_millis() < QUIET_MS) {
            return; // still typing: wait for a pause
        }
        PENDING.with(|p| p.set(false));
        BUSY.with(|b| b.set(true));
        let _ = catch_unwind(AssertUnwindSafe(fix_current_paragraph));
        BUSY.with(|b| b.set(false));
    }));
}

/// New text inherits its formatting from the text around it, so it can be
/// "Do not check spelling" or tagged Arabic/English even when the document
/// was fixed on open. After each pause in typing, make the paragraph under
/// the cursor checkable (a few property reads when nothing needs doing).
fn fix_current_paragraph() {
    let Some(app) = app() else { return };
    if get_disp(&app, "Documents").and_then(|d| get_i32(&d, "Count")).unwrap_or(0) == 0 {
        return;
    }
    let Some(doc) = get_disp(&app, "ActiveDocument") else { return }; // fails in Protected View
    if get_bool(&doc, "ReadOnly").unwrap_or(true) || get_i32(&doc, "ProtectionType").unwrap_or(0) != WD_NO_PROTECTION {
        return;
    }
    let Some(pr) = get_disp(&app, "Selection")
        .and_then(|s| get_disp(&s, "Paragraphs"))
        .and_then(|p| get_args(&p, "Item", vec![Var::i4(1)]))
        .and_then(|v| v.as_disp())
        .and_then(|p| get_disp(&p, "Range"))
    else {
        return;
    };
    if get_i32(&pr, "NoProofing") == Some(0) && get_i32(&pr, "LanguageIDOther") == Some(DIVEHI) {
        return;
    }
    let t0 = Instant::now();
    let saved = get_bool(&doc, "Saved").unwrap_or(false);
    let track = get_bool(&doc, "TrackRevisions").unwrap_or(false);
    if track {
        put(&doc, "TrackRevisions", Var::boolean(false));
    }
    let undo = get_disp(&app, "UndoRecord");
    if let Some(u) = &undo {
        call(u, "StartCustomRecord", vec![Var::string("Dhivehi proofing")]);
    }
    let n = fix_paragraph(&pr);
    if let Some(u) = &undo {
        call(u, "EndCustomRecord", Vec::new());
    }
    if track {
        put(&doc, "TrackRevisions", Var::boolean(true));
    }
    if saved && n > 0 {
        put(&doc, "Saved", Var::boolean(true));
    }
    if n > 0 {
        log(|| format!("typing: {n} range(s) fixed in the current paragraph, {} ms", t0.elapsed().as_millis()));
    }
}

/// Make one document's Thaana text checkable. Never fails.
fn fix_document(doc: &Com, why: &str, force: bool) -> usize {
    if BUSY.with(|b| b.replace(true)) {
        return 0; // an event raised from inside a fix
    }
    let r = catch_unwind(AssertUnwindSafe(|| fix_document_inner(doc, why, force))).unwrap_or_else(|_| {
        log(|| format!("{why}: panic caught"));
        0
    });
    BUSY.with(|b| b.set(false));
    r
}

fn fix_document_inner(doc: &Com, why: &str, force: bool) -> usize {
    let name = get_text(doc, "FullName");
    let shown_name = String::from_utf16_lossy(&name);
    let fresh = DONE.with(|d| d.borrow_mut().insert(name.clone()));
    if !fresh && !force {
        return 0;
    }
    if get_bool(doc, "ReadOnly").unwrap_or(true) || get_i32(doc, "ProtectionType").unwrap_or(0) != WD_NO_PROTECTION {
        log(|| format!("{why} skip (read-only/protected): {shown_name}"));
        return 0;
    }
    let t0 = Instant::now();
    let saved = get_bool(doc, "Saved").unwrap_or(false);
    let track = get_bool(doc, "TrackRevisions").unwrap_or(false);
    if track {
        put(doc, "TrackRevisions", Var::boolean(false));
    }
    let app = app();
    let undo = app.as_ref().and_then(|a| get_disp(a, "UndoRecord"));
    if let Some(u) = &undo {
        call(u, "StartCustomRecord", vec![Var::string("Dhivehi proofing")]);
    }
    let screen = app.as_ref().and_then(|a| get_bool(a, "ScreenUpdating")).unwrap_or(false);
    if let (true, Some(a)) = (screen, &app) {
        put(a, "ScreenUpdating", Var::boolean(false));
    }

    let mut changed = 0usize;
    let mut shown = false;
    if get_bool(doc, "ShowSpellingErrors") == Some(false) {
        shown = put(doc, "ShowSpellingErrors", Var::boolean(true));
    }
    if let Some(stories) = get_disp(doc, "StoryRanges") {
        for t in 1..=17 {
            let mut s = get_args(&stories, "Item", vec![Var::i4(t)]).and_then(|v| v.as_disp());
            let mut steps = 0;
            while let Some(story) = s {
                steps += 1;
                if steps > 10_000 {
                    break;
                }
                changed += fix_story(&story);
                s = get_disp(&story, "NextStoryRange");
            }
        }
    }

    if let Some(u) = &undo {
        call(u, "EndCustomRecord", Vec::new());
    }
    if let (true, Some(a)) = (screen, &app) {
        put(a, "ScreenUpdating", Var::boolean(true));
    }
    if track {
        put(doc, "TrackRevisions", Var::boolean(true));
    }
    if saved && (changed > 0 || shown) {
        put(doc, "Saved", Var::boolean(true));
    }
    log(|| format!("{why} {shown_name}: {changed} Thaana range(s) re-enabled, show-errors fixed={shown}, {} ms", t0.elapsed().as_millis()));
    changed
}

/// The i-th argument (natural order) of an IDispatch call, as an object.
unsafe fn arg_disp(params: *mut DISPPARAMS, i: usize) -> Option<Com> {
    if params.is_null() {
        return None;
    }
    let p = unsafe { &*params };
    let n = p.cArgs as usize;
    if i >= n || p.rgvarg.is_null() {
        return None;
    }
    let v = unsafe { &*p.rgvarg.add(n - 1 - i) };
    if v.vt != VT_DISPATCH {
        return None;
    }
    unsafe { Com::borrowed(v.val[0] as *mut c_void) }
}

// Word ApplicationEvents4 DISPIDs.
const EV_DOCUMENT_CHANGE: i32 = 3;
const EV_DOCUMENT_OPEN: i32 = 4;
const EV_DOCUMENT_BEFORE_CLOSE: i32 = 6;
const EV_NEW_DOCUMENT: i32 = 9;
const EV_WINDOW_SELECTION_CHANGE: i32 = 12;

unsafe fn on_event(id: i32, params: *mut DISPPARAMS) {
    match id {
        EV_DOCUMENT_OPEN | EV_NEW_DOCUMENT => {
            if let Some(doc) = unsafe { arg_disp(params, 0) } {
                fix_document(&doc, if id == EV_DOCUMENT_OPEN { "open" } else { "new" }, false);
            }
        }
        EV_DOCUMENT_CHANGE => {
            if let Some(app) = app() {
                let open_docs = get_disp(&app, "Documents").and_then(|d| get_i32(&d, "Count")).unwrap_or(0);
                if open_docs > 0 {
                    if let Some(doc) = get_disp(&app, "ActiveDocument") {
                        fix_document(&doc, "change", false);
                    }
                }
            }
        }
        EV_WINDOW_SELECTION_CHANGE => {
            // Only note it: the timer checks the paragraph after a pause in typing.
            PENDING.with(|p| p.set(true));
            LAST_MOVE.with(|t| t.set(Some(Instant::now())));
        }
        EV_DOCUMENT_BEFORE_CLOSE => {
            if let Some(doc) = unsafe { arg_disp(params, 0) } {
                let name = get_text(&doc, "FullName");
                DONE.with(|d| d.borrow_mut().remove(&name));
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- COM objects

/// A heap COM object: vtable pointer first, then a reference count and data.
#[repr(C)]
struct Obj<V: 'static, D> {
    vtbl: &'static V,
    refs: AtomicU32,
    iids: &'static [GUID],
    data: D,
}
fn new_obj<V: 'static, D>(vtbl: &'static V, iids: &'static [GUID], data: D) -> *mut c_void {
    Box::into_raw(Box::new(Obj { vtbl, refs: AtomicU32::new(1), iids, data })) as *mut c_void
}
unsafe extern "system" fn obj_qi<V: 'static, D>(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    let o = unsafe { &*(this as *const Obj<V, D>) };
    let want = unsafe { *iid };
    if want == IID_IUNKNOWN || o.iids.contains(&want) {
        o.refs.fetch_add(1, Ordering::AcqRel);
        unsafe { *out = this };
        S_OK
    } else {
        unsafe { *out = null_mut() };
        E_NOINTERFACE
    }
}
unsafe extern "system" fn obj_addref<V: 'static, D>(this: *mut c_void) -> u32 {
    unsafe { &*(this as *const Obj<V, D>) }.refs.fetch_add(1, Ordering::AcqRel) + 1
}
unsafe extern "system" fn obj_release<V: 'static, D>(this: *mut c_void) -> u32 {
    let n = unsafe { &*(this as *const Obj<V, D>) }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(unsafe { Box::from_raw(this as *mut Obj<V, D>) });
    }
    n
}
unsafe extern "system" fn no_typeinfo_count(_: *mut c_void, n: *mut u32) -> HRESULT {
    if !n.is_null() {
        unsafe { *n = 0 };
    }
    S_OK
}
unsafe extern "system" fn no_typeinfo(_: *mut c_void, _: u32, _: u32, out: *mut *mut c_void) -> HRESULT {
    if !out.is_null() {
        unsafe { *out = null_mut() };
    }
    E_NOTIMPL
}
unsafe extern "system" fn no_names(_: *mut c_void, _: *const GUID, _: *const *const u16, _: u32, _: u32, _: *mut i32) -> HRESULT {
    DISP_E_UNKNOWNNAME
}

// ---- the event sink

unsafe extern "system" fn sink_invoke(_: *mut c_void, id: i32, _: *const GUID, _: u32, _: u16, params: *mut DISPPARAMS, _: *mut VARIANT, _: *mut c_void, _: *mut u32) -> HRESULT {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe { on_event(id, params) }));
    S_OK
}
static SINK_VTBL: IDispatchVtbl = IDispatchVtbl {
    base: IUnknownVtbl { QueryInterface: obj_qi::<IDispatchVtbl, ()>, AddRef: obj_addref::<IDispatchVtbl, ()>, Release: obj_release::<IDispatchVtbl, ()> },
    GetTypeInfoCount: no_typeinfo_count,
    GetTypeInfo: no_typeinfo,
    GetIDsOfNames: no_names,
    Invoke: sink_invoke,
};
static SINK_IIDS: [GUID; 2] = [IID_IDISPATCH, IID_APPEVENTS4];

// ---- the test hook: COMAddIns("DhivehiSpeller.Connect").Object.FixDocument(doc)

unsafe extern "system" fn hook_names(_: *mut c_void, _: *const GUID, names: *const *const u16, n: u32, _: u32, ids: *mut i32) -> HRESULT {
    if names.is_null() || ids.is_null() || n == 0 {
        return E_POINTER;
    }
    let p = unsafe { *names };
    if p.is_null() {
        return E_POINTER;
    }
    let mut len = 0;
    while unsafe { *p.add(len) } != 0 && len < 64 {
        len += 1;
    }
    let name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) });
    if name.eq_ignore_ascii_case("FixDocument") {
        unsafe { *ids = 1 };
        S_OK
    } else {
        DISP_E_UNKNOWNNAME
    }
}
unsafe extern "system" fn hook_invoke(_: *mut c_void, id: i32, _: *const GUID, _: u32, _: u16, params: *mut DISPPARAMS, result: *mut VARIANT, _: *mut c_void, _: *mut u32) -> HRESULT {
    if id != 1 {
        return DISP_E_MEMBERNOTFOUND;
    }
    let n = catch_unwind(AssertUnwindSafe(|| unsafe { arg_disp(params, 0) }.map(|d| fix_document(&d, "manual", true)).unwrap_or(0))).unwrap_or(0);
    if !result.is_null() {
        unsafe { *result = VARIANT { vt: VT_I4, r: [0; 3], val: [n as u32 as u64, 0] } };
    }
    S_OK
}
static HOOK_VTBL: IDispatchVtbl = IDispatchVtbl {
    base: IUnknownVtbl { QueryInterface: obj_qi::<IDispatchVtbl, ()>, AddRef: obj_addref::<IDispatchVtbl, ()>, Release: obj_release::<IDispatchVtbl, ()> },
    GetTypeInfoCount: no_typeinfo_count,
    GetTypeInfo: no_typeinfo,
    GetIDsOfNames: hook_names,
    Invoke: hook_invoke,
};
static HOOK_IIDS: [GUID; 1] = [IID_IDISPATCH];

// ---- the add-in (IDTExtensibility2)

#[derive(Default)]
struct ConnectData {
    cp: Cell<Option<(*mut c_void, u32)>>,
}
type ConnectObj = Obj<IDTExtensibility2Vtbl, ConnectData>;

unsafe extern "system" fn connect_invoke(_: *mut c_void, _: i32, _: *const GUID, _: u32, _: u16, _: *mut DISPPARAMS, _: *mut VARIANT, _: *mut c_void, _: *mut u32) -> HRESULT {
    DISP_E_MEMBERNOTFOUND
}
unsafe extern "system" fn on_connection(this: *mut c_void, application: *mut c_void, _mode: i32, addin: *mut c_void, _custom: *mut *mut c_void) -> HRESULT {
    let r = catch_unwind(AssertUnwindSafe(|| -> Result<(), &'static str> {
        let app = unsafe { Com::borrowed(application) }.ok_or("no application")?;
        APP.with(|a| *a.borrow_mut() = Some(app.clone()));
        let cpc = app.query(&IID_ICONNECTIONPOINTCONTAINER).ok_or("no connection points")?;
        let mut cp = null_mut();
        if unsafe { (vt::<IConnectionPointContainerVtbl>(cpc.0).FindConnectionPoint)(cpc.0, &IID_APPEVENTS4, &mut cp) } < 0 || cp.is_null() {
            return Err("no ApplicationEvents4");
        }
        let sink = new_obj(&SINK_VTBL, &SINK_IIDS, ());
        let mut cookie = 0;
        let hr = unsafe { (vt::<IConnectionPointVtbl>(cp).Advise)(cp, sink, &mut cookie) };
        unsafe { obj_release::<IDispatchVtbl, ()>(sink) }; // the connection point holds its own reference
        if hr < 0 {
            unsafe { (vt::<IUnknownVtbl>(cp).Release)(cp) };
            return Err("Advise failed");
        }
        unsafe { &*(this as *const ConnectObj) }.data.cp.set(Some((cp, cookie)));
        let timer = unsafe { SetTimer(null_mut(), 0, TICK_MS, Some(on_tick)) };
        TIMER.with(|t| t.set(timer));
        if let Some(inst) = unsafe { Com::borrowed(addin) } {
            let hook = Com(new_obj(&HOOK_VTBL, &HOOK_IIDS, ()));
            put(&inst, "Object", Var::dispatch(hook));
        }
        Ok(())
    }));
    match r {
        Ok(Ok(())) => log(|| "connected".into()),
        Ok(Err(e)) => log(|| format!("connect failed: {e}")),
        Err(_) => log(|| "connect panicked".into()),
    }
    S_OK
}
unsafe extern "system" fn on_disconnection(this: *mut c_void, _mode: i32, _custom: *mut *mut c_void) -> HRESULT {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some((cp, cookie)) = unsafe { &*(this as *const ConnectObj) }.data.cp.take() {
            unsafe {
                (vt::<IConnectionPointVtbl>(cp).Unadvise)(cp, cookie);
                (vt::<IUnknownVtbl>(cp).Release)(cp);
            }
        }
        APP.with(|a| *a.borrow_mut() = None);
        DONE.with(|d| d.borrow_mut().clear());
        let timer = TIMER.with(|t| t.replace(0));
        if timer != 0 {
            unsafe { KillTimer(null_mut(), timer) };
        }
    }));
    S_OK
}
unsafe extern "system" fn on_nothing(_: *mut c_void, _: *mut *mut c_void) -> HRESULT {
    S_OK
}
unsafe extern "system" fn on_startup_complete(_: *mut c_void, _: *mut *mut c_void) -> HRESULT {
    // Documents opened before the add-in connected (double-click start).
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(app) = app() else { return };
        let Some(docs) = get_disp(&app, "Documents") else { return };
        let n = get_i32(&docs, "Count").unwrap_or(0);
        for i in 1..=n {
            if let Some(d) = get_args(&docs, "Item", vec![Var::i4(i)]).and_then(|v| v.as_disp()) {
                fix_document(&d, "startup", false);
            }
        }
    }));
    S_OK
}
static CONNECT_VTBL: IDTExtensibility2Vtbl = IDTExtensibility2Vtbl {
    disp: IDispatchVtbl {
        base: IUnknownVtbl {
            QueryInterface: obj_qi::<IDTExtensibility2Vtbl, ConnectData>,
            AddRef: obj_addref::<IDTExtensibility2Vtbl, ConnectData>,
            Release: obj_release::<IDTExtensibility2Vtbl, ConnectData>,
        },
        GetTypeInfoCount: no_typeinfo_count,
        GetTypeInfo: no_typeinfo,
        GetIDsOfNames: no_names,
        Invoke: connect_invoke,
    },
    OnConnection: on_connection,
    OnDisconnection: on_disconnection,
    OnAddInsUpdate: on_nothing,
    OnStartupComplete: on_startup_complete,
    OnBeginShutdown: on_nothing,
};
static CONNECT_IIDS: [GUID; 2] = [IID_IDISPATCH, IID_IDTEXTENSIBILITY2];

// ---- class factory and DLL exports

unsafe extern "system" fn factory_create(_: *mut c_void, outer: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    catch_unwind(|| {
        let obj = new_obj(&CONNECT_VTBL, &CONNECT_IIDS, ConnectData::default());
        let hr = unsafe { obj_qi::<IDTExtensibility2Vtbl, ConnectData>(obj, iid, out) };
        unsafe { obj_release::<IDTExtensibility2Vtbl, ConnectData>(obj) };
        hr
    })
    .unwrap_or(E_UNEXPECTED)
}
unsafe extern "system" fn factory_lock(_: *mut c_void, _: i32) -> HRESULT {
    S_OK
}
static FACTORY_VTBL: IClassFactoryVtbl = IClassFactoryVtbl {
    base: IUnknownVtbl { QueryInterface: obj_qi::<IClassFactoryVtbl, ()>, AddRef: obj_addref::<IClassFactoryVtbl, ()>, Release: obj_release::<IClassFactoryVtbl, ()> },
    CreateInstance: factory_create,
    LockServer: factory_lock,
};
static FACTORY_IIDS: [GUID; 1] = [IID_ICLASSFACTORY];

#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if unsafe { *clsid } != CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let f = new_obj(&FACTORY_VTBL, &FACTORY_IIDS, ());
    let hr = unsafe { obj_qi::<IClassFactoryVtbl, ()>(f, iid, out) };
    unsafe { obj_release::<IClassFactoryVtbl, ()>(f) };
    hr
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guid_layout() {
        let g = guid(0x00020400_0000_0000_c000_000000000046);
        assert_eq!((g.0, g.1, g.2), (0x00020400, 0, 0));
        assert_eq!(g.3, [0xc0, 0, 0, 0, 0, 0, 0, 0x46]);
        assert_eq!(std::mem::size_of::<VARIANT>(), 24);
    }
    #[test]
    fn stretches() {
        let t: Vec<u16> = "ދިވެހި abc, 12 ބަސް\rEnglish".encode_utf16().collect();
        assert_eq!(foreign_stretches(&t).len(), 2);
    }
}
