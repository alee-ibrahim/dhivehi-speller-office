//! Test harness for the Windows Spell Checking API provider.
//!
//! `run`: what an app does: ISpellCheckerFactory (the Windows spell checker),
//! IsSupported("dv-MV"), CreateSpellChecker, Check, ComprehensiveCheck, Suggest.
//! `direct`: loads dvspell_winspell.dll itself and drives
//! ISpellCheckProviderFactory / ISpellCheckProvider without any registration.
use std::ffi::c_void;
use std::ptr::null_mut;

type HRESULT = i32;
#[repr(C)]
#[derive(Clone, Copy)]
struct GUID(u32, u16, u16, [u8; 8]);
const fn guid(v: u128) -> GUID {
    GUID((v >> 96) as u32, (v >> 80) as u16, (v >> 64) as u16, (v as u64).to_be_bytes())
}
const CLSID_SPELLCHECKERFACTORY: GUID = guid(0x7ab36653_1796_484b_bdfa_e74f1db7c1dc);
const IID_ISPELLCHECKERFACTORY: GUID = guid(0x8e018a9d_2415_4677_bf08_794ea61f94bb);
const IID_ISPELLCHECKPROVIDERFACTORY: GUID = guid(0x9f671e11_77d6_4c92_aefb_615215e3a4be);
const IID_ICOMPREHENSIVESPELLCHECKPROVIDER: GUID = guid(0x0c58f8de_8e94_479e_9717_70c42c4ad2c3);
const IID_ICLASSFACTORY: GUID = guid(0x00000001_0000_0000_c000_000000000046);
const CLSID_PROVIDER: GUID = guid(0x1293f93d_24aa_416c_aa0f_061234751878);

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(r: *mut c_void, model: u32) -> HRESULT;
    fn CoCreateInstance(clsid: *const GUID, outer: *mut c_void, ctx: u32, iid: *const GUID, out: *mut *mut c_void) -> HRESULT;
    fn CoTaskMemFree(p: *mut c_void);
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(p: *const u16) -> *mut c_void;
    fn GetProcAddress(h: *mut c_void, n: *const u8) -> *mut c_void;
}

unsafe fn slot(obj: *mut c_void, i: usize) -> *const c_void {
    unsafe { *(*(obj as *const *const *const c_void)).add(i) }
}
unsafe fn release(obj: *mut c_void) {
    let f: unsafe extern "system" fn(*mut c_void) -> u32 = unsafe { std::mem::transmute(slot(obj, 2)) };
    unsafe { f(obj) };
}
fn wz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn take_str(p: *mut u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
    unsafe { CoTaskMemFree(p as *mut c_void) };
    s
}
/// Drain an IEnumString.
unsafe fn strings(e: *mut c_void) -> Vec<String> {
    let mut out = Vec::new();
    if e.is_null() {
        return out;
    }
    let next: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16, *mut u32) -> HRESULT = unsafe { std::mem::transmute(slot(e, 3)) };
    loop {
        let mut p = null_mut();
        let mut n = 0u32;
        if unsafe { next(e, 1, &mut p, &mut n) } != 0 || n == 0 {
            break;
        }
        out.push(unsafe { take_str(p) });
    }
    unsafe { release(e) };
    out
}
/// Drain an IEnumSpellingError into (start, length, action).
unsafe fn errors(e: *mut c_void) -> Vec<(u32, u32, i32)> {
    let mut out = Vec::new();
    if e.is_null() {
        return out;
    }
    let next: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT = unsafe { std::mem::transmute(slot(e, 3)) };
    loop {
        let mut err = null_mut();
        if unsafe { next(e, &mut err) } != 0 || err.is_null() {
            break;
        }
        let (mut s, mut l, mut a) = (0u32, 0u32, 0i32);
        unsafe {
            let fs: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT = std::mem::transmute(slot(err, 3));
            let fl: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT = std::mem::transmute(slot(err, 4));
            let fa: unsafe extern "system" fn(*mut c_void, *mut i32) -> HRESULT = std::mem::transmute(slot(err, 5));
            fs(err, &mut s);
            fl(err, &mut l);
            fa(err, &mut a);
            release(err);
        }
        out.push((s, l, a));
    }
    unsafe { release(e) };
    out
}
fn show(text: &[u16], errs: &[(u32, u32, i32)]) -> String {
    errs.iter().map(|&(s, l, a)| format!("[{s}+{l} '{}' action={a}]", String::from_utf16_lossy(&text[s as usize..(s + l) as usize]))).collect::<Vec<_>>().join(" ")
}
const DEFAULT_TEXT: &str = "ތިޔަ މިކސން ވާހަކަ، ބަނުންވަނީ ރަމަޒާން އަހަރުވެސް ދިވެހިރާއްޖެ";

/// The checker side, as apps see it.
/// `DVSPELL_LANG` picks another language (e.g. en-US) to compare word boundaries.
pub fn run(text: &str) {
    let text = if text.trim().is_empty() { DEFAULT_TEXT } else { text };
    let lang = std::env::var("DVSPELL_LANG").unwrap_or_else(|_| "dv-MV".into());
    unsafe {
        CoInitializeEx(null_mut(), 0x2);
        let mut f = null_mut();
        let hr = CoCreateInstance(&CLSID_SPELLCHECKERFACTORY, null_mut(), 1 | 4, &IID_ISPELLCHECKERFACTORY, &mut f);
        println!("SpellCheckerFactory: hr={hr:#x}");
        if hr < 0 {
            return;
        }
        let langs: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(f, 3));
        let mut e = null_mut();
        langs(f, &mut e);
        println!("supported languages: {}", strings(e).join(", "));
        let is_sup: unsafe extern "system" fn(*mut c_void, *const u16, *mut i32) -> HRESULT = std::mem::transmute(slot(f, 4));
        let mut ok = 0;
        let hr = is_sup(f, wz(&lang).as_ptr(), &mut ok);
        println!("IsSupported({lang}) hr={hr:#x} -> {ok}");
        if ok == 0 {
            release(f);
            return;
        }
        let create: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(f, 5));
        let mut sc = null_mut();
        let hr = create(f, wz(&lang).as_ptr(), &mut sc);
        println!("CreateSpellChecker hr={hr:#x}");
        if hr < 0 || sc.is_null() {
            release(f);
            return;
        }
        let id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> HRESULT = std::mem::transmute(slot(sc, 11));
        let mut p = null_mut();
        id(sc, &mut p);
        println!("speller id: {}", take_str(p));
        let t16: Vec<u16> = text.encode_utf16().collect();
        let tz = wz(text);
        let check: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(sc, 4));
        let mut e = null_mut();
        let t0 = std::time::Instant::now();
        let hr = check(sc, tz.as_ptr(), &mut e);
        let errs = errors(e);
        println!("Check hr={hr:#x} in {:.1} ms: {}", t0.elapsed().as_secs_f64() * 1000.0, show(&t16, &errs));
        let comp: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(sc, 16));
        let mut e = null_mut();
        let hr = comp(sc, tz.as_ptr(), &mut e);
        println!("ComprehensiveCheck hr={hr:#x}: {}", show(&t16, &errors(e)));
        let suggest: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(sc, 5));
        for &(s, l, _) in &errs {
            let word: String = String::from_utf16_lossy(&t16[s as usize..(s + l) as usize]);
            let mut e = null_mut();
            let hr = suggest(sc, wz(&word).as_ptr(), &mut e);
            println!("Suggest({word}) hr={hr:#x}: {}", strings(e).join(" / "));
        }
        release(sc);
        release(f);
    }
}

/// Our DLL without registration: class factory -> provider factory -> provider.
pub fn direct(dll: &str, text: &str) {
    let text = if text.trim().is_empty() { DEFAULT_TEXT } else { text };
    unsafe {
        CoInitializeEx(null_mut(), 0x2);
        let h = LoadLibraryW(wz(dll).as_ptr());
        assert!(!h.is_null(), "LoadLibrary failed");
        let gco: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT = std::mem::transmute(GetProcAddress(h, c"DllGetClassObject".as_ptr() as *const u8));
        let mut cf = null_mut();
        println!("DllGetClassObject hr={:#x}", gco(&CLSID_PROVIDER, &IID_ICLASSFACTORY, &mut cf));
        let ci: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(cf, 3));
        let mut f = null_mut();
        println!("CreateInstance hr={:#x}", ci(cf, null_mut(), &IID_ISPELLCHECKPROVIDERFACTORY, &mut f));
        let is_sup: unsafe extern "system" fn(*mut c_void, *const u16, *mut i32) -> HRESULT = std::mem::transmute(slot(f, 4));
        let (mut a, mut b) = (0, 0);
        is_sup(f, wz("dv-MV").as_ptr(), &mut a);
        is_sup(f, wz("en-US").as_ptr(), &mut b);
        println!("IsSupported dv-MV={a} en-US={b}");
        let create: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(f, 5));
        let mut pr = null_mut();
        println!("CreateSpellCheckProvider hr={:#x}", create(f, wz("dv-MV").as_ptr(), &mut pr));
        let t16: Vec<u16> = text.encode_utf16().collect();
        let tz = wz(text);
        let check: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(pr, 4));
        let mut e = null_mut();
        check(pr, tz.as_ptr(), &mut e);
        let errs = errors(e);
        println!("Check: {}", show(&t16, &errs));
        let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(pr, 0));
        let mut comp = null_mut();
        println!("QI IComprehensiveSpellCheckProvider hr={:#x}", qi(pr, &IID_ICOMPREHENSIVESPELLCHECKPROVIDER, &mut comp));
        let cc: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(comp, 3));
        let mut e = null_mut();
        cc(comp, tz.as_ptr(), &mut e);
        println!("ComprehensiveCheck: {}", show(&t16, &errors(e)));
        release(comp);
        let suggest: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT = std::mem::transmute(slot(pr, 5));
        for &(s, l, _) in &errs {
            let word = String::from_utf16_lossy(&t16[s as usize..(s + l) as usize]);
            let mut e = null_mut();
            suggest(pr, wz(&word).as_ptr(), &mut e);
            println!("Suggest({word}): {}", strings(e).join(" / "));
        }
        // Bad input must not crash.
        let mut e = null_mut();
        let hr_null = check(pr, std::ptr::null(), &mut e);
        let hr_nullout = check(pr, tz.as_ptr(), null_mut());
        println!("bad input: Check(null)={hr_null:#x} Check(out=null)={hr_nullout:#x} -> survived");
        release(pr);
        release(f);
        release(cf);
    }
}
