//! Hand-declared Win32 calls (no dependencies): registry, HTTPS (WinHTTP, the
//! system TLS and proxy settings), SHA-256 (CNG), delete-at-reboot, a named mutex.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------- registry

pub type HKEY = isize;
pub const HKCU: HKEY = 0x8000_0001u32 as i32 as isize;
pub const HKLM: HKEY = 0x8000_0002u32 as i32 as isize;
pub const HKU: HKEY = 0x8000_0003u32 as i32 as isize;
const KEY_READ: u32 = 0x20019;
const KEY_ALL: u32 = 0xF003F;
const KEY_WOW64_64KEY: u32 = 0x100;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(k: isize, sub: *const u16, r: u32, class: *const u16, opt: u32, sam: u32, sa: *const c_void, out: *mut isize, disp: *mut u32) -> i32;
    fn RegOpenKeyExW(k: isize, sub: *const u16, opt: u32, sam: u32, out: *mut isize) -> i32;
    fn RegSetValueExW(k: isize, name: *const u16, r: u32, typ: u32, data: *const u8, len: u32) -> i32;
    fn RegQueryValueExW(k: isize, name: *const u16, r: *mut u32, typ: *mut u32, data: *mut u8, len: *mut u32) -> i32;
    fn RegDeleteValueW(k: isize, name: *const u16) -> i32;
    fn RegDeleteTreeW(k: isize, sub: *const u16) -> i32;
    fn RegDeleteKeyExW(k: isize, sub: *const u16, sam: u32, r: u32) -> i32;
    fn RegEnumKeyExW(k: isize, i: u32, name: *mut u16, nlen: *mut u32, r: *mut u32, class: *mut u16, clen: *mut u32, ft: *mut u64) -> i32;
    fn RegCloseKey(k: isize) -> i32;
}

pub struct Key(isize);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

pub fn open(root: HKEY, path: &str) -> Option<Key> {
    let mut h = 0;
    (unsafe { RegOpenKeyExW(root, w(path).as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut h) } == 0).then_some(Key(h))
}
pub fn open_rw(root: HKEY, path: &str) -> Option<Key> {
    let mut h = 0;
    (unsafe { RegOpenKeyExW(root, w(path).as_ptr(), 0, KEY_ALL | KEY_WOW64_64KEY, &mut h) } == 0).then_some(Key(h))
}
pub fn create(root: HKEY, path: &str) -> Result<Key, String> {
    let mut h = 0;
    let rv = unsafe { RegCreateKeyExW(root, w(path).as_ptr(), 0, std::ptr::null(), 0, KEY_ALL | KEY_WOW64_64KEY, std::ptr::null(), &mut h, std::ptr::null_mut()) };
    if rv == 0 { Ok(Key(h)) } else { Err(format!("cannot create registry key {path}: error {rv}")) }
}
impl Key {
    pub fn set_sz(&self, name: &str, val: &str) -> Result<(), String> {
        let v = w(val);
        let rv = unsafe { RegSetValueExW(self.0, w(name).as_ptr(), 0, 1, v.as_ptr() as *const u8, (v.len() * 2) as u32) };
        if rv == 0 { Ok(()) } else { Err(format!("cannot set registry value {name}: error {rv}")) }
    }
    pub fn set_dword(&self, name: &str, val: u32) -> Result<(), String> {
        let rv = unsafe { RegSetValueExW(self.0, w(name).as_ptr(), 0, 4, &val as *const u32 as *const u8, 4) };
        if rv == 0 { Ok(()) } else { Err(format!("cannot set registry value {name}: error {rv}")) }
    }
    pub fn sz(&self, name: &str) -> Option<String> {
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let mut typ = 0;
        if unsafe { RegQueryValueExW(self.0, w(name).as_ptr(), std::ptr::null_mut(), &mut typ, buf.as_mut_ptr() as *mut u8, &mut len) } != 0 || !(typ == 1 || typ == 2) {
            return None;
        }
        let n = (len as usize / 2).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..n]).trim_end_matches('\0').to_string())
    }
    pub fn dword(&self, name: &str) -> Option<u32> {
        let mut v = 0u32;
        let mut len = 4u32;
        let mut typ = 0;
        (unsafe { RegQueryValueExW(self.0, w(name).as_ptr(), std::ptr::null_mut(), &mut typ, &mut v as *mut u32 as *mut u8, &mut len) } == 0 && typ == 4).then_some(v)
    }
    pub fn delete_value(&self, name: &str) {
        unsafe { RegDeleteValueW(self.0, w(name).as_ptr()) };
    }
}
/// Deletes `path` and everything under it; true when it existed.
pub fn delete_tree(root: HKEY, path: &str) -> bool {
    if open(root, path).is_none() {
        return false;
    }
    unsafe {
        RegDeleteTreeW(root, w(path).as_ptr());
        RegDeleteKeyExW(root, w(path).as_ptr(), KEY_WOW64_64KEY, 0);
    }
    true
}
/// Deletes `path` when it has no subkeys and no values left.
pub fn delete_if_empty(root: HKEY, path: &str) {
    if open(root, path).is_some() && subkeys(root, path).is_empty() {
        // RegDeleteKeyEx refuses a key with subkeys; values are checked by the caller's design
        // (only used on keys this program owns or on Microsoft's empty "Override" parent).
        unsafe { RegDeleteKeyExW(root, w(path).as_ptr(), KEY_WOW64_64KEY, 0) };
    }
}
pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let Some(k) = open(root, path) else { return Vec::new() };
    let mut out = Vec::new();
    for i in 0.. {
        let mut name = vec![0u16; 512];
        let mut n = name.len() as u32;
        let rv = unsafe { RegEnumKeyExW(k.0, i, name.as_mut_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        if rv != 0 {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..n as usize]));
    }
    out
}

// ---------------------------------------------------------------- SHA-256 (CNG)

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(h: *mut *mut c_void, alg: *const u16, imp: *const u16, flags: u32) -> i32;
    fn BCryptHash(h: *mut c_void, secret: *const u8, slen: u32, input: *const u8, ilen: u32, out: *mut u8, olen: u32) -> i32;
    fn BCryptCloseAlgorithmProvider(h: *mut c_void, flags: u32) -> i32;
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    unsafe {
        let mut h = std::ptr::null_mut();
        if BCryptOpenAlgorithmProvider(&mut h, w("SHA256").as_ptr(), std::ptr::null(), 0) != 0 {
            return String::new();
        }
        let rv = BCryptHash(h, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32);
        BCryptCloseAlgorithmProvider(h, 0);
        if rv != 0 {
            return String::new();
        }
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- HTTPS (WinHTTP)

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> *mut c_void;
    fn WinHttpConnect(s: *mut c_void, host: *const u16, port: u16, r: u32) -> *mut c_void;
    fn WinHttpOpenRequest(c: *mut c_void, verb: *const u16, path: *const u16, ver: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> *mut c_void;
    fn WinHttpSendRequest(r: *mut c_void, hdrs: *const u16, hlen: u32, opt: *const c_void, olen: u32, total: u32, ctx: usize) -> i32;
    fn WinHttpReceiveResponse(r: *mut c_void, res: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(r: *mut c_void, level: u32, name: *const u16, buf: *mut c_void, len: *mut u32, index: *mut u32) -> i32;
    fn WinHttpReadData(r: *mut c_void, buf: *mut c_void, n: u32, read: *mut u32) -> i32;
    fn WinHttpSetTimeouts(h: *mut c_void, resolve: i32, connect: i32, send: i32, recv: i32) -> i32;
    fn WinHttpSetOption(h: *mut c_void, opt: u32, buf: *const c_void, len: u32) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn CreateMutexW(sa: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
    fn AttachConsole(pid: u32) -> i32;
}

struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// GET an https:// URL (redirects followed, system proxy) into memory, at most `max` bytes.
pub fn https_get(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| format!("not an https URL: {url}"))?;
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| format!("bad port in {url}"))?),
        None => (hostport, 443),
    };
    let err = |what: &str| format!("{what} failed for {url} (error {})", unsafe { GetLastError() });
    unsafe {
        // WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY (Windows 8.1+)
        let s = H(WinHttpOpen(w(concat!("dvspell-update/", env!("CARGO_PKG_VERSION"))).as_ptr(), 4, std::ptr::null(), std::ptr::null(), 0));
        if s.0.is_null() {
            return Err(err("WinHttpOpen"));
        }
        WinHttpSetTimeouts(s.0, 30_000, 30_000, 60_000, 120_000);
        // WINHTTP_OPTION_SECURE_PROTOCOLS: TLS 1.2 and 1.3 (1.2 only where 1.3 is unknown).
        let tls: u32 = 0x800 | 0x2000;
        if WinHttpSetOption(s.0, 84, &tls as *const u32 as *const c_void, 4) == 0 {
            let tls12: u32 = 0x800;
            WinHttpSetOption(s.0, 84, &tls12 as *const u32 as *const c_void, 4);
        }
        let c = H(WinHttpConnect(s.0, w(host).as_ptr(), port, 0));
        if c.0.is_null() {
            return Err(err("connect"));
        }
        // WINHTTP_FLAG_SECURE
        let r = H(WinHttpOpenRequest(c.0, w("GET").as_ptr(), w(path).as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0x0080_0000));
        if r.0.is_null() {
            return Err(err("open request"));
        }
        if WinHttpSendRequest(r.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 {
            return Err(err("send"));
        }
        if WinHttpReceiveResponse(r.0, std::ptr::null_mut()) == 0 {
            return Err(err("receive"));
        }
        let mut status = 0u32;
        let mut len = 4u32;
        // WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER
        WinHttpQueryHeaders(r.0, 19 | 0x2000_0000, std::ptr::null(), &mut status as *mut u32 as *mut c_void, &mut len, std::ptr::null_mut());
        if status != 200 {
            return Err(format!("HTTP {status} for {url}"));
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(r.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n) == 0 {
                return Err(err("read"));
            }
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max {
                return Err(format!("{url} is larger than {max} bytes"));
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- files, mutex, console

/// Marks a file or (empty) folder for deletion at the next restart (administrators only).
pub fn delete_at_reboot(p: &std::path::Path) -> bool {
    // MOVEFILE_DELAY_UNTIL_REBOOT
    unsafe { MoveFileExW(w(&p.to_string_lossy()).as_ptr(), std::ptr::null(), 4) != 0 }
}
/// Atomically replaces `to` with `from` (same volume).
pub fn replace_file(from: &std::path::Path, to: &std::path::Path) -> bool {
    // MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH
    unsafe { MoveFileExW(w(&from.to_string_lossy()).as_ptr(), w(&to.to_string_lossy()).as_ptr(), 0x1 | 0x8) != 0 }
}
/// A named mutex held for the life of the process; false when another process holds it.
pub fn single_instance(name: &str) -> bool {
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 1, w(name).as_ptr());
        !h.is_null() && GetLastError() != 183 // ERROR_ALREADY_EXISTS
    }
}
/// Writes to the console of the parent (cmd, PowerShell) when there is one: the exe is
/// a windowless (GUI-subsystem) program, so that the scheduled task never shows a window.
pub fn attach_parent_console() {
    unsafe { AttachConsole(u32::MAX) };
}
