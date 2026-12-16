//! dvspell: the Dhivehi spelling engine shared by the Word helper exe
//! (`dv-speller.exe`, Tino Didriksen's office-speller protocol) and our own
//! in-process Office speller DLL (`dvspell64.dll`).
//!
//! The rules are a port of the author's TypeScript speller (see `dv.rs`); the
//! data (Radheef lemmas, suffix chains, corpus vocabulary from dhivehi-rules,
//! MIT) is embedded in the binary.

pub mod dv;
pub mod eval;
pub mod issues;
pub mod jsmath;
pub mod thaana;

use dv::{DvData, DvSpeller};
use issues::{Issue, spell_issues};
use rustc_hash::{FxHashMap, FxHashSet};
use std::io::Read;
use std::sync::{Mutex, OnceLock, RwLock};
use thaana::Ch;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

static VOCAB_GZ: &[u8] = include_bytes!("../../../data/thaana-vocab.tsv.gz");
static DATA_GZ: &[u8] = include_bytes!("../../../data/dv-speller.json.gz");
/// Words the Dhivehi Academy requires dotted (scripts/build-thikijehi.py, from dhivehi-rules).
static REQUIRED_TSV: &str = include_str!("../../../data/thikijehi-required.tsv");
/// Other word-level Dhivehi Academy spelling rules (scripts/build-thikijehi.py).
static SPELLING_TSV: &str = include_str!("../../../data/dba-spelling.tsv");

fn gunzip(b: &[u8]) -> String {
    let mut s = String::new();
    flate2::read::GzDecoder::new(b).read_to_string(&mut s).expect("embedded data is valid gzip/UTF-8");
    s
}

/// Parse dv-speller.json (heads, tails, suspects).
pub fn parse_data(json: &str) -> DvData {
    let v: serde_json::Value = serde_json::from_str(json).expect("dv-speller.json");
    let arr = |k: &str| -> Vec<String> { v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() };
    DvData { heads: arr("heads"), tails: arr("tails"), suspects: arr("suspects"), required: String::new(), spelling: String::new() }
}

/// The embedded word data (Radheef headwords, suffix chains, suspects), as shipped.
pub fn shipped_data() -> DvData {
    parse_data(&gunzip(DATA_GZ))
}

/// The speller over the embedded data (built once, ~0.3 s).
pub fn shipped() -> &'static DvSpeller {
    static S: OnceLock<DvSpeller> = OnceLock::new();
    S.get_or_init(|| {
        let mut data = parse_data(&gunzip(DATA_GZ));
        data.required = REQUIRED_TSV.to_string();
        data.spelling = SPELLING_TSV.to_string();
        DvSpeller::new(&gunzip(VOCAB_GZ), &data)
    })
}

/// The data files a data release ships (`<install root>\data\<version>\`), the same as `data/` here.
pub const DATA_FILES: [&str; 4] = ["thaana-vocab.tsv.gz", "dv-speller.json.gz", "thikijehi-required.tsv", "dba-spelling.tsv"];
/// Optional extra accepted words in a data release folder (one per line, `#` comments).
pub const EXTRA_WORDS: &str = "extra-words.txt";

fn gunzip_opt(b: &[u8]) -> Option<String> {
    let mut s = String::new();
    flate2::read::GzDecoder::new(b).read_to_string(&mut s).ok()?;
    Some(s)
}

/// A speller built from the data files in `dir` (an installed data release).
/// `None` when a file is missing, unreadable or implausibly small, or the data
/// does not parse: the caller then uses the data built into the binary.
pub fn speller_from_dir(dir: &std::path::Path) -> Option<DvSpeller> {
    let rd = |n: &str| std::fs::read(dir.join(n)).ok();
    let vocab = gunzip_opt(&rd(DATA_FILES[0])?)?;
    let json = gunzip_opt(&rd(DATA_FILES[1])?)?;
    let required = String::from_utf8(rd(DATA_FILES[2])?).ok()?;
    let spelling = String::from_utf8(rd(DATA_FILES[3])?).ok()?;
    if vocab.lines().count() < 10_000 {
        return None;
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut data = parse_data(&json);
        if data.heads.len() < 1_000 {
            return None;
        }
        data.required = required;
        data.spelling = spelling;
        Some(DvSpeller::new(&vocab, &data))
    }))
    .ok()
    .flatten()
}

/// The engine Word talks to: the speller, the person's own words, and caches.
pub struct Engine {
    pub dv: &'static DvSpeller,
    user: RwLock<FxHashSet<Vec<Ch>>>,
    /// Organisation / main-lexicon words: not affected by `clear_user_words`.
    fixed: RwLock<FxHashSet<Vec<Ch>>>,
    /// Paragraph text -> its issues (VerifyBuffer and helper spans).
    issues: Mutex<FxHashMap<Vec<Ch>, std::sync::Arc<Vec<Issue>>>>,
}

impl Engine {
    pub fn new() -> Engine {
        Self::with_speller(shipped())
    }
    /// An engine over a given speller (e.g. one from `speller_from_dir`, leaked to `'static`).
    pub fn with_speller(dv: &'static DvSpeller) -> Engine {
        Engine { dv, user: RwLock::new(FxHashSet::default()), fixed: RwLock::new(FxHashSet::default()), issues: Mutex::new(FxHashMap::default()) }
    }

    /// Words never flagged (Ignore All / Add to Dictionary / a user word list).
    pub fn add_user_word(&self, w: &[Ch]) {
        let w = trim_punct(w);
        if w.is_empty() {
            return;
        }
        if let Ok(mut u) = self.user.write() {
            u.insert(w.to_vec());
        }
        self.clear_cache();
    }
    pub fn remove_user_word(&self, w: &[Ch]) {
        if let Ok(mut u) = self.user.write() {
            u.remove(trim_punct(w));
        }
        self.clear_cache();
    }
    pub fn clear_user_words(&self) {
        if let Ok(mut u) = self.user.write() {
            u.clear();
        }
        self.clear_cache();
    }
    pub fn user_word_count(&self) -> usize {
        self.user.read().map(|u| u.len()).unwrap_or(0)
    }
    /// Load a UTF-8/UTF-16 word list (one word per line, `#` comments). Missing file = nothing.
    pub fn load_user_file(&self, path: &std::path::Path) -> usize {
        self.load_word_file(path, false)
    }
    /// Like `load_user_file`; `fixed` words survive `clear_user_words` (the main LEX list).
    pub fn load_word_file(&self, path: &std::path::Path, fixed: bool) -> usize {
        let Ok(bytes) = std::fs::read(path) else { return 0 };
        let text = decode_text(&bytes);
        let mut n = 0;
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            if fixed {
                let w = thaana::u(l);
                let w = trim_punct(&w);
                if !w.is_empty() {
                    if let Ok(mut f) = self.fixed.write() {
                        f.insert(w.to_vec());
                    }
                }
            } else {
                self.add_user_word(&thaana::u(l));
            }
            n += 1;
        }
        self.clear_cache();
        n
    }
    fn clear_cache(&self) {
        if let Ok(mut c) = self.issues.lock() {
            c.clear();
        }
    }

    /// All issues in a paragraph, cached by its text.
    pub fn paragraph_issues(&self, text: &[Ch]) -> std::sync::Arc<Vec<Issue>> {
        if let Ok(c) = self.issues.lock() {
            if let Some(v) = c.get(text) {
                return v.clone();
            }
        }
        let user = self.user.read().ok();
        let fixed = self.fixed.read().ok();
        let ignore = |w: &[Ch]| user.as_ref().is_some_and(|u| u.contains(w)) || fixed.as_ref().is_some_and(|f| f.contains(w));
        let v = std::sync::Arc::new(spell_issues(text, self.dv, &ignore));
        drop(user);
        drop(fixed);
        if let Ok(mut c) = self.issues.lock() {
            if c.len() > 100_000 {
                c.clear();
            }
            c.insert(text.to_vec(), v.clone());
        }
        v
    }

    /// One line of Tino Didriksen's office-speller backend protocol
    /// (hfst-ospell `office.cc`): `<N> <text>` -> `*` valid, `#` invalid with
    /// no suggestions, `&\tS1\tS2…` invalid with suggestions, `!` bad request.
    /// Returns `None` for a blank line (no reply).
    pub fn answer(&self, line: &str) -> Option<String> {
        let line = line.trim_end();
        if line.is_empty() {
            return None;
        }
        if let Some(opt) = line.strip_prefix("$$") {
            // $$d / $$T / $$w / $$b / $$t: acknowledged, nothing to tune.
            return Some(format!("@@ Option {} ignored", opt.trim()));
        }
        let Some((n, text)) = line.split_once(' ') else { return Some("!".into()) };
        let Ok(n) = n.parse::<usize>() else { return Some("!".into()) };
        if text == "nuvviDspeller" {
            return Some(format!("&\tdv-speller {VERSION}\tDhivehi (dv-MV)\tRadheef + dhivehi-rules corpus"));
        }
        let t = thaana::u(text);
        let issues = self.paragraph_issues(&t);
        let Some(first) = issues.first() else { return Some("*".into()) };
        if n == 0 {
            return Some("#".into());
        }
        let k = n.min(issues::MAX_SUGGESTIONS);
        let mut out = String::from("&");
        for s in first.suggestions.iter().take(k) {
            let mut full = t[..first.start].to_vec();
            full.extend_from_slice(s);
            full.extend_from_slice(&t[first.start + first.len..]);
            out.push('\t');
            out.push_str(&String::from_utf16_lossy(&full));
        }
        if out.len() == 1 { Some("#".into()) } else { Some(out) }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

/// Strip leading/trailing whitespace and punctuation (Arabic comma, ?, ;,
/// quotes, brackets, ZWNJ/ZWJ…): anything that is not a letter or digit.
pub fn trim_punct(w: &[Ch]) -> &[Ch] {
    let keep = |c: Ch| thaana::is_thaana(c) || char::from_u32(c as u32).is_some_and(|ch| ch.is_alphanumeric());
    let s = w.iter().position(|&c| keep(c)).unwrap_or(w.len());
    let e = w.iter().rposition(|&c| keep(c)).map(|i| i + 1).unwrap_or(s);
    &w[s..e.max(s)]
}

/// UTF-8 (with or without BOM) or UTF-16 LE (Word's CUSTOM.DIC) text.
pub fn decode_text(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}
