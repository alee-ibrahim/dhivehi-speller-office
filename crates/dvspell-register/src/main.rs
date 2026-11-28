//! dvspell-register.exe: per-user registration of the Divehi speller in Word.
//!
//! Run per user (Active Setup's StubPath runs it once at each user's next
//! logon; it can also be run by hand):
//!
//!   dvspell-register.exe            register (default)
//!   dvspell-register.exe --remove   unregister, and clear Word's "disabled
//!                                   add-in" entries that name our speller
//!   dvspell-register.exe --status   print what is registered
//!
//! It writes `HKCU\Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override\dv-MV`
//! pointing at the files next to this exe:
//!   - our own DLL (`dvspell64.dll`, LEX64 = `dv-MV.lex`) when present;
//!   - otherwise Tino Didriksen's bridge (`office32.dll`/`office64.dll`,
//!     LEX = `speller.ini`), the fallback build.
//! `--remove` only deletes the key when it points into this folder, so it
//! never removes someone else's speller.
use std::ffi::c_void;
use std::path::{Path, PathBuf};

const LOCALE: &str = "dv-MV";
const OVERRIDE: &str = r"Software\Microsoft\Shared Tools\Proofing Tools\1.0\Override";
const DISABLED: &[&str] = &[r"Software\Microsoft\Office\16.0\Word\Resiliency\DisabledItems"];
const HKCU: isize = 0x8000_0001u32 as i32 as isize;
const HKLM: isize = 0x8000_0002u32 as i32 as isize;
const KEY_ALL: u32 = 0xF003F;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(k: isize, sub: *const u16, r: u32, class: *const u16, opt: u32, sam: u32, sa: *const c_void, out: *mut isize, disp: *mut u32) -> i32;
    fn RegOpenKeyExW(k: isize, sub: *const u16, opt: u32, sam: u32, out: *mut isize) -> i32;
    fn RegSetValueExW(k: isize, name: *const u16, r: u32, typ: u32, data: *const u8, len: u32) -> i32;
    fn RegQueryValueExW(k: isize, name: *const u16, r: *mut u32, typ: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegEnumValueW(k: isize, i: u32, name: *mut u16, nlen: *mut u32, r: *mut u32, typ: *mut u32, data: *mut u8, dlen: *mut u32) -> i32;
    fn RegDeleteValueW(k: isize, name: *const u16) -> i32;
    fn RegDeleteKeyW(k: isize, sub: *const u16) -> i32;
    fn RegDeleteTreeW(k: isize, sub: *const u16) -> i32;
    fn RegCloseKey(k: isize) -> i32;
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Key(isize);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
fn open(path: &str) -> Option<Key> {
    let mut h = 0;
    (unsafe { RegOpenKeyExW(HKCU, w(path).as_ptr(), 0, KEY_ALL, &mut h) } == 0).then_some(Key(h))
}
fn create(path: &str) -> Result<Key, i32> {
    let mut h = 0;
    let rv = unsafe { RegCreateKeyExW(HKCU, w(path).as_ptr(), 0, std::ptr::null(), 0, KEY_ALL, std::ptr::null(), &mut h, std::ptr::null_mut()) };
    if rv == 0 { Ok(Key(h)) } else { Err(rv) }
}
fn set_sz(k: &Key, name: &str, val: &str) -> i32 {
    let v = w(val);
    unsafe { RegSetValueExW(k.0, w(name).as_ptr(), 0, 1, v.as_ptr() as *const u8, (v.len() * 2) as u32) }
}
fn set_dword(k: &Key, name: &str, val: u32) -> i32 {
    unsafe { RegSetValueExW(k.0, w(name).as_ptr(), 0, 4, &val as *const u32 as *const u8, 4) }
}
fn get_dword(k: &Key, name: &str) -> Option<u32> {
    let mut v = 0u32;
    let mut len = 4u32;
    let mut typ = 0;
    (unsafe { RegQueryValueExW(k.0, w(name).as_ptr(), std::ptr::null_mut(), &mut typ, &mut v as *mut u32 as *mut u8, &mut len) } == 0).then_some(v)
}
fn get_sz(k: &Key, name: &str) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let mut typ = 0;
    if unsafe { RegQueryValueExW(k.0, w(name).as_ptr(), std::ptr::null_mut(), &mut typ, buf.as_mut_ptr() as *mut u8, &mut len) } != 0 {
        return None;
    }
    let n = (len as usize / 2).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string())
}

// The companion COM add-in (addin/DhivehiSpellerAddin.cs) re-enables checking on
// Thaana text marked "Do not check spelling". Registered per user, no regasm.
const ADDIN_DLL: &str = "DhivehiSpellerAddin.dll";
const ADDIN_CLSID: &str = "{5870369D-956F-4F74-AE69-41A1EA61F28A}";
const ADDIN_PROGID: &str = "DhivehiSpeller.Connect";
const ADDIN_ASSEMBLY: &str = "DhivehiSpellerAddin, Version=1.0.0.0, Culture=neutral, PublicKeyToken=null";
const WORD_ADDINS: &str = r"Software\Microsoft\Office\Word\Addins";

fn register_addin(dir: &Path) -> i32 {
    let dll = dir.join(ADDIN_DLL);
    if !dll.exists() {
        return 0;
    }
    let codebase = format!("file:///{}", dll.to_string_lossy().replace('\\', "/"));
    let clsid = format!(r"Software\Classes\CLSID\{ADDIN_CLSID}");
    let mut rv = 0;
    // A machine install (install.ps1) registers the class in HKLM: COM ignores
    // per-user classes in elevated processes, so HKLM is the reliable place.
    // A per-user install has no HKLM entry and registers the class in HKCU.
    let machine = {
        let mut h = 0;
        let sub = w(&format!(r"{clsid}\InprocServer32"));
        let k = (unsafe { RegOpenKeyExW(HKLM, sub.as_ptr(), 0, 0x20019, &mut h) } == 0).then_some(Key(h));
        k.and_then(|k| get_sz(&k, "CodeBase")).is_some_and(|c| c.eq_ignore_ascii_case(&codebase))
    };
    if !machine {
        for sub in ["InprocServer32", r"InprocServer32\1.0.0.0"] {
            let k = match create(&format!(r"{clsid}\{sub}")) {
                Ok(k) => k,
                Err(e) => return e,
            };
            if sub == "InprocServer32" {
                rv |= set_sz(&k, "", "mscoree.dll");
                rv |= set_sz(&k, "ThreadingModel", "Both");
            }
            rv |= set_sz(&k, "Class", ADDIN_PROGID);
            rv |= set_sz(&k, "Assembly", ADDIN_ASSEMBLY);
            rv |= set_sz(&k, "RuntimeVersion", "v4.0.30319");
            rv |= set_sz(&k, "CodeBase", &codebase);
        }
        for (key, val) in [
            (format!(r"{clsid}\ProgId"), ADDIN_PROGID),
            (format!(r"Software\Classes\{ADDIN_PROGID}"), ADDIN_PROGID),
            (format!(r"Software\Classes\{ADDIN_PROGID}\CLSID"), ADDIN_CLSID),
        ] {
            match create(&key) {
                Ok(k) => rv |= set_sz(&k, "", val),
                Err(e) => return e,
            }
        }
    }
    match create(&format!(r"{WORD_ADDINS}\{ADDIN_PROGID}")) {
        Ok(k) => {
            rv |= set_sz(&k, "FriendlyName", "Dhivehi Speller");
            rv |= set_sz(&k, "Description", "Spell-checks Thaana text even where it is marked Do not check spelling");
            rv |= set_dword(&k, "LoadBehavior", 3);
        }
        Err(e) => return e,
    }
    println!("registered Word add-in {ADDIN_PROGID} -> {}", dll.display());
    rv
}

fn remove_addin(dir: &Path) {
    let clsid = format!(r"Software\Classes\CLSID\{ADDIN_CLSID}");
    let d = dir.to_string_lossy().to_lowercase();
    let class_ours = open(&format!(r"{clsid}\InprocServer32"))
        .and_then(|k| get_sz(&k, "CodeBase"))
        .map(|c| c.replace('/', "\\").to_lowercase().contains(&d));
    // No per-user class (machine install): the Word add-in key is ours when this folder holds the add-in.
    if class_ours == Some(false) || (class_ours.is_none() && !dir.join(ADDIN_DLL).exists()) {
        return;
    }
    for k in [format!(r"{WORD_ADDINS}\{ADDIN_PROGID}"), format!(r"Software\Classes\{ADDIN_PROGID}"), clsid] {
        if unsafe { RegDeleteTreeW(HKCU, w(&k).as_ptr()) } == 0 {
            unsafe { RegDeleteKeyW(HKCU, w(&k).as_ptr()) };
            println!("removed HKCU\\{k}");
        }
    }
}

fn here() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}
fn p(dir: &Path, f: &str) -> String {
    dir.join(f).to_string_lossy().into_owned()
}

fn register(dir: &Path) -> i32 {
    let key = format!(r"{OVERRIDE}\{LOCALE}");
    let k = match create(&key) {
        Ok(k) => k,
        Err(rv) => {
            eprintln!("cannot create HKCU\\{key}: {rv}");
            return rv;
        }
    };
    let mut rv = 0;
    if dir.join("dvspell64.dll").exists() {
        rv |= set_sz(&k, "DLL64", &p(dir, "dvspell64.dll"));
        rv |= set_sz(&k, "LEX64", &p(dir, "dv-MV.lex"));
        // No 32-bit build: make sure a stale 32-bit entry does not point elsewhere.
        unsafe {
            RegDeleteValueW(k.0, w("DLL").as_ptr());
            RegDeleteValueW(k.0, w("LEX").as_ptr());
        }
    } else if dir.join("office64.dll").exists() {
        rv |= set_sz(&k, "DLL", &p(dir, "office32.dll"));
        rv |= set_sz(&k, "LEX", &p(dir, "speller.ini"));
        rv |= set_sz(&k, "DLL64", &p(dir, "office64.dll"));
        rv |= set_sz(&k, "LEX64", &p(dir, "speller.ini"));
    } else {
        eprintln!("neither dvspell64.dll nor office64.dll next to {}", dir.display());
        return 2;
    }
    println!("registered HKCU\\{key} -> {}", dir.display());
    rv | register_addin(dir)
}

fn ours(dir: &Path, k: &Key) -> bool {
    let d = dir.to_string_lossy().to_lowercase();
    ["DLL64", "DLL"].iter().any(|n| get_sz(k, n).is_some_and(|v| v.to_lowercase().starts_with(&d)))
}

fn remove(dir: &Path) -> i32 {
    remove_addin(dir);
    let key = format!(r"{OVERRIDE}\{LOCALE}");
    if let Some(k) = open(&key) {
        if ours(dir, &k) {
            drop(k);
            let rv = unsafe { RegDeleteKeyW(HKCU, w(&key).as_ptr()) };
            println!("removed HKCU\\{key} ({rv})");
            // Leave an empty Override parent in place only if it has other locales.
            unsafe { RegDeleteKeyW(HKCU, w(OVERRIDE).as_ptr()) };
        } else {
            println!("HKCU\\{key} points elsewhere; left alone");
        }
    }
    // Word's crash/slow-add-in list: drop entries that name our files.
    for dk in DISABLED {
        let Some(k) = open(dk) else { continue };
        let mut names = Vec::new();
        let mut i = 0;
        loop {
            let mut name = vec![0u16; 256];
            let mut nlen = name.len() as u32;
            let mut data = vec![0u8; 8192];
            let mut dlen = data.len() as u32;
            let mut typ = 0;
            let rv = unsafe { RegEnumValueW(k.0, i, name.as_mut_ptr(), &mut nlen, std::ptr::null_mut(), &mut typ, data.as_mut_ptr(), &mut dlen) };
            if rv != 0 {
                break;
            }
            let text = String::from_utf16_lossy(&data[..dlen as usize].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).to_lowercase();
            if text.contains("dvspell64.dll") || (text.contains("office64.dll") && text.contains("dv-mv")) {
                names.push(String::from_utf16_lossy(&name[..nlen as usize]));
            }
            i += 1;
        }
        for n in names {
            unsafe { RegDeleteValueW(k.0, w(&n).as_ptr()) };
            println!("removed Word DisabledItems entry {n}");
        }
    }
    0
}

fn status() -> i32 {
    let key = format!(r"{OVERRIDE}\{LOCALE}");
    match open(&key) {
        Some(k) => {
            for n in ["DLL", "LEX", "DLL64", "LEX64"] {
                println!("{n} = {}", get_sz(&k, n).unwrap_or_default());
            }
        }
        None => println!("HKCU\\{key}: not registered"),
    }
    if let Some(k) = open(&format!(r"{WORD_ADDINS}\{ADDIN_PROGID}")) {
        println!("Word add-in {ADDIN_PROGID}: LoadBehavior = {}", get_dword(&k, "LoadBehavior").unwrap_or(0));
    }
    0
}

fn main() {
    let dir = here();
    let arg = std::env::args().nth(1).unwrap_or_default();
    let rv = match arg.as_str() {
        "--remove" | "/remove" | "--uninstall" => remove(&dir),
        "--status" => status(),
        _ => register(&dir),
    };
    std::process::exit(rv);
}
