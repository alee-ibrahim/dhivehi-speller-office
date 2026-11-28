//! Thaana letters, the Dhivehi phonetic keyboard, and an edit distance tuned
//! for how Dhivehi is mistyped. A line-for-line port of the TypeScript
//! original. Words are UTF-16 code units
//! (`[u16]`), exactly as JavaScript sees them, so indexes and slices match.

use std::sync::OnceLock;

pub type Ch = u16;

pub const SUKUN: Ch = 0x07B0;

#[inline]
pub fn is_cons(c: Ch) -> bool {
    (0x0780..=0x07A5).contains(&c) || c == 0x07B1
}
/// A vowel sign (fili), not the sukun.
#[inline]
pub fn is_fili(c: Ch) -> bool {
    (0x07A6..=0x07AF).contains(&c)
}
#[inline]
pub fn is_mark(c: Ch) -> bool {
    is_fili(c) || c == SUKUN
}
/// Inside the Thaana run class `[ހ-ޱ]` (U+0780..U+07B1).
#[inline]
pub fn is_thaana(c: Ch) -> bool {
    (0x0780..=0x07B1).contains(&c)
}

/// UTF-16 of a string literal.
pub fn u(s: &str) -> Vec<Ch> {
    s.encode_utf16().collect()
}

/// The consonants of a word, in order: the key of the suggestion index.
pub fn skeleton(w: &[Ch]) -> Vec<Ch> {
    w.iter().copied().filter(|&c| is_cons(c)).collect()
}
pub fn skeleton_len(w: &[Ch]) -> usize {
    w.iter().filter(|&&c| is_cons(c)).count()
}

/// QWERTY key -> [unshifted, shifted] on the Divehi Phonetic keyboard.
const KEYBOARD: &[(u8, &str, &str)] = &[
    (b'q', "ް", "ޤ"),
    (b'w', "އ", "ޢ"),
    (b'e', "ެ", "ޭ"),
    (b'r', "ރ", "ޜ"),
    (b't', "ތ", "ޓ"),
    (b'y', "ޔ", "ޠ"),
    (b'u', "ު", "ޫ"),
    (b'i', "ި", "ީ"),
    (b'o', "ޮ", "ޯ"),
    (b'p', "ޕ", ""),
    (b'a', "ަ", "ާ"),
    (b's', "ސ", "ށ"),
    (b'd', "ދ", "ޑ"),
    (b'f', "ފ", ""),
    (b'g', "ގ", "ޣ"),
    (b'h', "ހ", "ޙ"),
    (b'j', "ޖ", "ޛ"),
    (b'k', "ކ", "ޚ"),
    (b'l', "ލ", "ޅ"),
    (b'z', "ޒ", "ޡ"),
    (b'x', "", "ޘ"),
    (b'c', "ޗ", "ޝ"),
    (b'v', "ވ", "ޥ"),
    (b'b', "ބ", "ޞ"),
    (b'n', "ނ", "ޏ"),
    (b'm', "މ", "ޟ"),
];
const ROWS: [&[u8]; 3] = [b"qwertyuiop", b"asdfghjkl", b"zxcvbnm"];

fn neighbour_keys(k: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let Some(r) = ROWS.iter().position(|row| row.contains(&k)) else { return out };
    let i = ROWS[r].iter().position(|&x| x == k).unwrap() as isize;
    for (dr, dis) in [(0isize, [-1isize, 1]), (-1, [0, 1]), (1, [-1, 0])] {
        let rr = r as isize + dr;
        if !(0..3).contains(&rr) {
            continue;
        }
        let row = ROWS[rr as usize];
        for d in dis {
            let j = i + d;
            if j >= 0 && (j as usize) < row.len() {
                out.push(row[j as usize]);
            }
        }
    }
    out
}

/// Letters Dhivehi writers confuse by sound or by the dotted-letter rules.
const SOUND_ALIKE: &[&str] = &["ސށޞޘޝ", "ހޙޚ", "ތޓޠޘ", "ދޑޛޟޡ", "ޒޛޟޡޜ", "ގޤޣ", "އޢ", "ވޥ", "ނޏޱ", "ލޅ"];

const N: usize = 0x50; // table covers U+0780..U+07CF

struct Tables {
    key_of: [u8; N],     // 0 = none
    sound: [i8; N],      // -1 = none
    shift: [[bool; N]; N],
    adj: [[bool; N]; N],
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut key_of = [0u8; N];
        for &(k, a, b) in KEYBOARD {
            for s in [a, b] {
                if let Some(c) = s.encode_utf16().next() {
                    key_of[(c - 0x0780) as usize] = k;
                }
            }
        }
        let mut sound = [-1i8; N];
        for (g, s) in SOUND_ALIKE.iter().enumerate() {
            for c in s.encode_utf16() {
                sound[(c - 0x0780) as usize] = g as i8;
            }
        }
        let mut shift = [[false; N]; N];
        let mut adj = [[false; N]; N];
        for a in 0..N {
            for b in 0..N {
                let (ka, kb) = (key_of[a], key_of[b]);
                shift[a][b] = a != b && ka != 0 && ka == kb;
                adj[a][b] = ka != 0 && kb != 0 && neighbour_keys(ka).contains(&kb);
            }
        }
        Tables { key_of, sound, shift, adj }
    })
}

#[inline]
fn ix(c: Ch) -> Option<usize> {
    if (0x0780..0x0780 + N as u16).contains(&c) { Some((c - 0x0780) as usize) } else { None }
}

/// Same key, other Shift state.
#[inline]
pub fn shift_twin(a: Ch, b: Ch) -> bool {
    match (ix(a), ix(b)) {
        (Some(x), Some(y)) => tables().shift[x][y],
        _ => false,
    }
}
/// Neighbouring keys (either Shift state).
#[inline]
pub fn adjacent_keys(a: Ch, b: Ch) -> bool {
    match (ix(a), ix(b)) {
        (Some(x), Some(y)) => tables().adj[x][y],
        _ => false,
    }
}
#[inline]
fn sound_alike(a: Ch, b: Ch) -> bool {
    match (ix(a), ix(b)) {
        (Some(x), Some(y)) => {
            let t = tables();
            t.sound[x] >= 0 && t.sound[x] == t.sound[y]
        }
        _ => false,
    }
}
#[allow(dead_code)]
pub(crate) fn has_key(c: Ch) -> bool {
    ix(c).is_some_and(|x| tables().key_of[x] != 0)
}

/// Cost of typing `b` where `a` was meant.
#[inline]
pub fn sub_cost(a: Ch, b: Ch) -> f64 {
    if a == b {
        0.0
    } else if shift_twin(a, b) {
        0.3
    } else if is_fili(a) && is_fili(b) {
        0.5
    } else if sound_alike(a, b) {
        0.5
    } else if (a == SUKUN && is_fili(b)) || (b == SUKUN && is_fili(a)) {
        0.6
    } else if adjacent_keys(a, b) {
        0.7
    } else {
        1.0
    }
}

#[inline]
fn ins_cost(c: Ch, prev: Option<Ch>, next: Option<Ch>) -> f64 {
    if c == SUKUN {
        return 0.5;
    }
    if is_fili(c) {
        return 0.7;
    }
    if prev == Some(c) {
        return 0.6;
    }
    let near = |x: Option<Ch>| x.is_some_and(|x| shift_twin(x, c) || adjacent_keys(x, c));
    if near(prev) || near(next) {
        return 0.7;
    }
    1.0
}
#[inline]
fn del_cost(c: Ch) -> f64 {
    if c == SUKUN {
        0.5
    } else if is_fili(c) {
        0.6
    } else {
        1.0
    }
}

/// Weighted Damerau-Levenshtein (optimal string alignment) from the intended
/// `target` to the `typed` word; `INFINITY` once every path costs more than `max`.
pub fn thaana_distance(typed: &[Ch], target: &[Ch], max: f64) -> f64 {
    let a = typed;
    let b = target;
    let n = a.len();
    let m = b.len();
    if (n as f64 - m as f64).abs() > max * 2.0 {
        return f64::INFINITY;
    }
    // Small fixed buffers: words are short.
    let mut buf = [0f64; 3 * 64];
    let mut heap;
    let rows: &mut [f64] = if m < 64 {
        &mut buf[..]
    } else {
        heap = vec![0f64; 3 * (m + 1)];
        &mut heap[..]
    };
    let w = m + 1;
    let (mut p2, mut p1, mut cu) = (0usize, 1usize, 2usize);
    for j in 0..w {
        rows[p2 * w + j] = 0.0;
    }
    rows[p1 * w] = 0.0;
    for j in 1..=m {
        rows[p1 * w + j] = rows[p1 * w + j - 1] + del_cost(b[j - 1]);
    }
    for i in 1..=n {
        let prev_c = if i >= 2 { Some(a[i - 2]) } else { None };
        let next_c = a.get(i).copied();
        let ins = ins_cost(a[i - 1], prev_c, next_c);
        rows[cu * w] = rows[p1 * w] + ins;
        let mut row_min = rows[cu * w];
        for j in 1..=m {
            let x = rows[p1 * w + j] + ins;
            let y = rows[cu * w + j - 1] + del_cost(b[j - 1]);
            let z = rows[p1 * w + j - 1] + sub_cost(b[j - 1], a[i - 1]);
            let mut v = x.min(y).min(z);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] && a[i - 1] != a[i - 2] {
                v = v.min(rows[p2 * w + j - 2] + 0.7);
            }
            rows[cu * w + j] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if row_min > max {
            return f64::INFINITY;
        }
        (p2, p1, cu) = (p1, cu, p2);
    }
    rows[p1 * w + m]
}

/// Plain twin of a dotted (Arabic) letter, per the DBA table; ޚ ޣ ޝ stay.
#[inline]
pub fn fold_char(c: Ch) -> Ch {
    match c {
        0x0798 => 0x0790, // ޘ -> ސ
        0x079B => 0x0792, // ޛ -> ޒ
        0x079F => 0x0792, // ޟ -> ޒ
        0x07A1 => 0x0792, // ޡ -> ޒ
        0x07A5 => 0x0788, // ޥ -> ވ
        0x079C => 0x0792, // ޜ -> ޒ
        0x07A4 => 0x078E, // ޤ -> ގ
        0x079E => 0x0790, // ޞ -> ސ
        0x0799 => 0x0780, // ޙ -> ހ
        0x07A2 => 0x0787, // ޢ -> އ
        0x07A0 => 0x078C, // ޠ -> ތ
        _ => c,
    }
}
pub fn fold_dotted(w: &[Ch]) -> Vec<Ch> {
    w.iter().map(|&c| fold_char(c)).collect()
}
pub fn has_dotted(w: &[Ch]) -> bool {
    w.iter().any(|&c| fold_char(c) != c || c == 0x07B1)
}

/// Every consonant has its fili or sukun (bar the noonu prenasal and loanword ރ/ގ).
pub fn well_formed(w: &[Ch]) -> bool {
    const BARE: [Ch; 3] = [0x0782, 0x0783, 0x078E]; // ނ ރ ގ
    let mut cons = false;
    let mut mark = false;
    for i in 0..w.len() {
        let c = w[i];
        if is_cons(c) {
            if cons && !BARE.contains(&w[i - 1]) {
                return false;
            }
            cons = true;
            mark = false;
        } else if is_mark(c) {
            if mark || !cons {
                return false;
            }
            cons = false;
            mark = true;
        } else {
            return false;
        }
    }
    !cons || w.last() == Some(&0x078E) || w.last() == Some(&0x0783)
}

pub const CONSONANTS: &str = "ހށނރބޅކއވމފދތލގޏސޑޒޓޔޕޖޗޘޙޚޛޜޝޞޟޠޡޢޣޤޥޱ";

fn consonants() -> &'static [Ch] {
    static C: OnceLock<Vec<Ch>> = OnceLock::new();
    C.get_or_init(|| u(CONSONANTS))
}

/// Every skeleton one consonant edit away (drop, add, change, swap), in the
/// same first-seen order as the JavaScript `Set`. Calls `f` once per
/// distinct key; `f` returns `true` to stop early.
pub fn skeleton_edits(s: &[Ch], mut f: impl FnMut(&[Ch]) -> bool) {
    let mut seen: rustc_hash::FxHashSet<Vec<Ch>> = rustc_hash::FxHashSet::default();
    let mut emit = |k: Vec<Ch>, seen: &mut rustc_hash::FxHashSet<Vec<Ch>>| -> bool {
        if seen.contains(&k) {
            return false;
        }
        let stop = f(&k);
        seen.insert(k);
        stop
    };
    if emit(s.to_vec(), &mut seen) {
        return;
    }
    let n = s.len();
    for i in 0..n {
        let mut k = Vec::with_capacity(n);
        k.extend_from_slice(&s[..i]);
        k.extend_from_slice(&s[i + 1..]);
        if emit(k, &mut seen) {
            return;
        }
    }
    let cs = consonants();
    for i in 0..=n {
        for &x in cs {
            let mut k = Vec::with_capacity(n + 1);
            k.extend_from_slice(&s[..i]);
            k.push(x);
            k.extend_from_slice(&s[i..]);
            if emit(k, &mut seen) {
                return;
            }
        }
    }
    for i in 0..n {
        for &x in cs {
            if x == s[i] {
                continue;
            }
            let mut k = s.to_vec();
            k[i] = x;
            if emit(k, &mut seen) {
                return;
            }
        }
    }
    for i in 0..n.saturating_sub(1) {
        if s[i] != s[i + 1] {
            let mut k = s.to_vec();
            k.swap(i, i + 1);
            if emit(k, &mut seen) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(a: &str, b: &str) -> f64 {
        thaana_distance(&u(a), &u(b), 3.0)
    }
    #[test]
    fn thaana_basics() {
        assert!(shift_twin(u("ސ")[0], u("ށ")[0]) && shift_twin(u("ހ")[0], u("ޙ")[0]) && shift_twin(u("ތ")[0], u("ޓ")[0]));
        assert!(shift_twin(u("ނ")[0], u("ޏ")[0]) && shift_twin(u("ަ")[0], u("ާ")[0]));
        assert!(d("ރައީށް", "ރައީސް") < d("ބަނުން", "ބޭނުން") && d("ބަނުން", "ބޭނުން") < d("ބަކުން", "ބޭނުން"));
        assert!(d("މިކސން", "މިކަން") < d("މިކރން", "މިކަން"));
        assert!(thaana_distance(&u("ކަމެއ"), &u("ކަމެއް"), 3.0) <= 0.5);
        assert!(thaana_distance(&u("ހަ"), &u("ބޮޑުބަޔަކު"), 1.0).is_infinite());
        assert_eq!(skeleton(&u("ހިމަނައިގެން")), u("ހމނއގނ"));
        assert_eq!(fold_dotted(&u("ޙަޤީޤަތް")), u("ހަގީގަތް"));
        assert_eq!(fold_dotted(&u("ޚަބަރު")), u("ޚަބަރު"));
        assert!(well_formed(&u("ގަނޑު")) && !well_formed(&u("މިކސން")));
    }
}
