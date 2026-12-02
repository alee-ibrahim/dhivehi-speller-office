//! C ABI over `dvspell::Engine` for the macOS spell server (Swift).
//!
//! Text crosses as UTF-16 (what NSString holds), offsets and lengths are in
//! UTF-16 units, so they map straight onto NSRange. No panic crosses the FFI.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

fn engine() -> &'static dvspell::Engine {
    static E: OnceLock<dvspell::Engine> = OnceLock::new();
    E.get_or_init(dvspell::Engine::new)
}

unsafe fn slice<'a>(p: *const u16, n: usize) -> &'a [u16] {
    if p.is_null() || n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(p, n) } }
}

/// Build the dictionary now (~0.3 s), so the first check is fast.
#[unsafe(no_mangle)]
pub extern "C" fn dvs_init() {
    let _ = catch_unwind(|| {
        engine();
    });
}

/// Load a word list (UTF-8/UTF-16, one word per line) as accepted words. Returns the count.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dvs_load_words(path: *const u8, path_len: usize) -> usize {
    let p = unsafe { std::slice::from_raw_parts(path, if path.is_null() { 0 } else { path_len }) };
    let Ok(s) = std::str::from_utf8(p) else { return 0 };
    catch_unwind(|| engine().load_user_file(std::path::Path::new(s))).unwrap_or(0)
}

/// Accept (`learn` = true) or stop accepting a word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dvs_learn(word: *const u16, len: usize, learn: bool) {
    let w = unsafe { slice(word, len) };
    let _ = catch_unwind(|| if learn { engine().add_user_word(w) } else { engine().remove_user_word(w) });
}

/// Writes up to `max` issues of `text` as (start, len) pairs into `out`
/// (2 * max u32). Returns the total number of issues (may exceed `max`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dvs_issues(text: *const u16, len: usize, out: *mut u32, max: usize) -> usize {
    let t = unsafe { slice(text, len) };
    catch_unwind(AssertUnwindSafe(|| {
        let v = engine().paragraph_issues(t);
        if !out.is_null() {
            for (k, i) in v.iter().take(max).enumerate() {
                unsafe {
                    *out.add(2 * k) = i.start as u32;
                    *out.add(2 * k + 1) = i.len as u32;
                }
            }
        }
        v.len()
    }))
    .unwrap_or(0)
}

/// Suggestions for one word, best first, joined by '\n', as UTF-16 into `buf`
/// (`cap` units). Returns the number of units written (0 = none).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dvs_suggest(word: *const u16, len: usize, buf: *mut u16, cap: usize) -> usize {
    let w = unsafe { slice(word, len) };
    catch_unwind(AssertUnwindSafe(|| {
        let e = engine();
        let issues = e.paragraph_issues(w);
        let sugg: Vec<Vec<u16>> = match issues.first() {
            Some(i) if !i.suggestions.is_empty() => i.suggestions.clone(),
            _ => e.dv.suggest(dvspell::trim_punct(w), dvspell::issues::MAX_SUGGESTIONS),
        };
        let mut joined: Vec<u16> = Vec::new();
        for (k, s) in sugg.iter().enumerate() {
            if k > 0 {
                joined.push(b'\n' as u16);
            }
            joined.extend_from_slice(s);
        }
        if buf.is_null() || joined.len() > cap {
            return 0;
        }
        unsafe { std::ptr::copy_nonoverlapping(joined.as_ptr(), buf, joined.len()) };
        joined.len()
    }))
    .unwrap_or(0)
}
