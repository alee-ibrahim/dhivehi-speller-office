//! Which words in a piece of text are spelling issues (the Dhivehi part of
//! the TypeScript original's `spellIssues`).
//! English is not checked here: in Divehi-tagged text a Latin word is accepted
//! (Word hands English-tagged text to its own English speller).

use crate::dv::DvSpeller;
use crate::thaana::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// Offset in UTF-16 units from the start of the text.
    pub start: usize,
    pub len: usize,
    pub word: Vec<Ch>,
    pub suggestions: Vec<Vec<Ch>>,
}

pub const MAX_SUGGESTIONS: usize = 3;

const DV_TITLES: &[&str] = &[
    "ރައީސް", "ރައީސުލްޖުމްހޫރިއްޔާ", "މެންބަރު", "ނައިބު", "ވަޒީރު", "މިނިސްޓަރ", "މިނިސްޓަރު", "ޑރ", "ޑރ.", "ޑޮކްޓަރ", "އަލްފާޟިލް", "އަލްފާޟިލާ",
    "އަލްއުސްތާޛު", "އަލްއުސްތާޛާ", "ޖަނަރަލް", "ޖެނެރަލް", "ކޮމިޝަނަރ", "ސެކްރެޓަރީ", "ޖަޖު", "ގާޟީ", "ޤާޟީ", "ފަނޑިޔާރު", "ސުލްޠާނު", "ސުލްޠާން", "ކެޕްޓަން",
    "ބްރިގޭޑިއަރ", "ކާނަލް", "މޭޖަރ", "ސާޖަންޓް", "ރަށު", "ކައުންސިލަރު", "ކައުންސިލަރ",
];

fn titles() -> &'static rustc_hash::FxHashSet<Vec<Ch>> {
    static T: std::sync::OnceLock<rustc_hash::FxHashSet<Vec<Ch>>> = std::sync::OnceLock::new();
    T.get_or_init(|| DV_TITLES.iter().map(|t| u(t)).collect())
}

/// JavaScript's `\s` (WhiteSpace + LineTerminator).
#[inline]
pub fn js_space(c: Ch) -> bool {
    matches!(c, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}
#[inline]
fn ascii_word(c: Ch) -> bool {
    c < 128 && ((c as u8).is_ascii_alphanumeric() || c == b'_' as u16)
}
#[inline]
fn is_latin(c: Ch) -> bool {
    c < 128 && (c as u8).is_ascii_alphabetic()
}

/// `/[0-9٠-٩@]|:\/\/|www\.|\.(com|mv|org|gov)\b/i`
fn numberish(t: &[Ch]) -> bool {
    let lower: Vec<Ch> = t.iter().map(|&c| if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c }).collect();
    if lower.iter().any(|&c| (0x30..=0x39).contains(&c) || (0x0660..=0x0669).contains(&c) || c == b'@' as u16) {
        return true;
    }
    let s = |x: &str| x.encode_utf16().collect::<Vec<Ch>>();
    let find = |pat: &[Ch]| lower.windows(pat.len()).position(|w| w == pat);
    if find(&s("://")).is_some() || find(&s("www.")).is_some() {
        return true;
    }
    for tld in ["com", "mv", "org", "gov"] {
        let pat = s(&format!(".{tld}"));
        for i in 0..lower.len().saturating_sub(pat.len() - 1) {
            if lower[i..].starts_with(&pat) {
                let after = lower.get(i + pat.len()).copied();
                if !after.is_some_and(ascii_word) {
                    return true;
                }
            }
        }
    }
    false
}

/// `[ء-يٮ-ۓﭐ-ﷻﹰ-ﻼ]`: Arabic letters (a quotation), not Dhivehi's Arabic punctuation.
fn arabic_letter(c: Ch) -> bool {
    (0x0621..=0x064A).contains(&c) || (0x066E..=0x06D3).contains(&c) || (0xFB50..=0xFDFB).contains(&c) || (0xFE70..=0xFEFC).contains(&c)
}

/// Maximal runs matching `pred`: (start, end).
fn runs(t: &[Ch], pred: impl Fn(Ch) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if pred(t[i]) {
            let s = i;
            while i < t.len() && pred(t[i]) {
                i += 1;
            }
            out.push((s, i));
        } else {
            i += 1;
        }
    }
    out
}

/// `/[A-Za-z]+(?:['’][A-Za-z]+)*/g` — only "is there any" matters here.
fn has_latin(t: &[Ch]) -> bool {
    t.iter().any(|&c| is_latin(c))
}

/// Shapes that in Dhivehi text almost only spell English loanwords (index.ts LOANWORD).
pub fn loanword(w: &[Ch]) -> bool {
    const P: Ch = 0x0795; // ޕ
    const CH: Ch = 0x0797; // ޗ
    const DD: Ch = 0x0791; // ޑ
    const TT: Ch = 0x0793; // ޓ
    const S: Ch = 0x0790; // ސ
    const Z: Ch = 0x0792; // ޒ
    const R: Ch = 0x0783; // ރ
    let n = w.len();
    if w.iter().any(|&c| c == P || c == CH) {
        return true;
    }
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (w[i], w[i + 1]);
        if a == SUKUN && (b == DD || b == TT) {
            return true;
        }
        if (a == DD || a == TT) && b == SUKUN {
            return true;
        }
        if a == R && (0x0780..=0x07A5).contains(&b) {
            return true;
        }
    }
    if n >= 3 && w[n - 3] == SUKUN && (w[n - 2] == S || w[n - 2] == Z) && w[n - 1] == SUKUN {
        return true;
    }
    if n >= 3 && w[0] == S && w[1] == SUKUN && [0x0786, TT, P, 0x078D].contains(&w[2]) {
        return true;
    }
    // [ޝށ]ަން
    for i in 0..n.saturating_sub(3) {
        if (w[i] == 0x079D || w[i] == 0x0781) && w[i + 1] == 0x07A6 && w[i + 2] == 0x0782 && w[i + 3] == SUKUN {
            return true;
        }
    }
    // ިންގް?$
    let ing = [0x07A8, 0x0782, SUKUN, 0x078E];
    if ends_with(w, &ing) || (n >= 1 && w[n - 1] == SUKUN && ends_with(&w[..n - 1], &ing)) {
        return true;
    }
    false
}
fn ends_with(w: &[Ch], s: &[Ch]) -> bool {
    w.len() >= s.len() && &w[w.len() - s.len()..] == s
}

/// Spelling issues in one paragraph, in order (the Dhivehi half of
/// `spellIssues`). `ignore` holds words never to flag.
pub fn spell_issues(text: &[Ch], dv: &DvSpeller, ignore: &dyn Fn(&[Ch]) -> bool) -> Vec<Issue> {
    let mut out = Vec::new();
    let mut name_run: i32 = 0;
    let tokens = runs(text, |c| !js_space(c));
    for (ts, te) in tokens {
        let tok = &text[ts..te];
        if numberish(tok) || tok.iter().any(|&c| arabic_letter(c)) {
            name_run = 0;
            continue;
        }
        let thaana = runs(tok, is_thaana);
        let latin = has_latin(tok);
        if !thaana.is_empty() && latin {
            continue; // a mixed token: a code, a brand
        }
        if !thaana.is_empty() {
            // bare = tok without leading/trailing non-Thaana
            let bs = thaana[0].0;
            let be = thaana[thaana.len() - 1].1;
            let bare = &tok[bs..be];
            let titled = name_run > 0;
            if titles().contains(bare) {
                let lc = *tok.last().unwrap();
                name_run = if [0x060C, b',' as u16, b'.' as u16, b':' as u16, 0x061B, b'!' as u16, 0x061F].contains(&lc) { 0 } else { 2 };
                continue;
            }
            for &(ms, me) in &thaana {
                let w = &tok[ms..me];
                let k = skeleton_len(w);
                if k <= 1 || (k <= 2 && tok.get(me) == Some(&(b'.' as u16))) {
                    continue;
                }
                if ignore(w) || dv.known(w) {
                    continue;
                }
                let sugg = dv.suggest_scored(w, MAX_SUGGESTIONS);
                if sugg.is_empty() {
                    continue;
                }
                let nearest = sugg.iter().map(|s| s.distance).fold(f64::INFINITY, f64::min);
                // A Dhivehi Academy rule flag stands even after a title or in a loanword
                // shape: the correct form is known exactly.
                let rule = dv.rule_fix(w).map(|(_, r)| r);
                // After a title comes a name: rules 5 and 9 (plain letters) are not
                // applied to it (an Arabic name keeps its letters); the other rule flags stand.
                let plain_rule = matches!(rule, Some(crate::dv::Rule::AlwaysPlain | crate::dv::Rule::PlainStandard));
                if titled && (rule.is_none() || plain_rule) && nearest > 0.6 {
                    continue;
                }
                if titled && plain_rule {
                    continue;
                }
                if rule.is_none() && loanword(w) && well_formed(w) && ((0.45..=0.65).contains(&nearest) || nearest > 0.95) {
                    continue;
                }
                out.push(Issue { start: ts + ms, len: me - ms, word: w.to_vec(), suggestions: sugg.into_iter().map(|s| s.word).collect() });
            }
            name_run = if titled { name_run - 1 } else { 0 };
            continue;
        }
        name_run = 0;
        // Latin: accepted (no English speller in Divehi-tagged text).
    }
    out
}
