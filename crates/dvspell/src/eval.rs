//! Accuracy measurement: false positives on clean text, and recall and
//! suggestion accuracy on typos planted with a seeded typo model (Shift slips,
//! wrong vowel sign, neighbouring key, lost/extra sukun or fili, dropped or
//! doubled letter, swapped letters). Same seed, same typos, same words as the
//! TypeScript original.

use crate::dv::DvSpeller;
use crate::issues::{Issue, js_space, spell_issues};
use crate::thaana::*;

pub fn rng(seed: u32) -> impl FnMut() -> f64 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6d2b79f5);
        let mut t = a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

const ALL: &str = "ހށނރބޅކއވމފދތލގޏސޑޒޓޔޕޖޗޘޙޚޛޜޝޞޟޠޡޢޣޤޥަާިީުޫެޭޮޯް";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypoKind {
    Shift,
    Vowel,
    Adjacent,
    DropSign,
    Sukun,
    ExtraLetter,
    DropLetter,
    Swap,
}
pub const KINDS: [TypoKind; 8] =
    [TypoKind::Shift, TypoKind::Vowel, TypoKind::Adjacent, TypoKind::DropSign, TypoKind::Sukun, TypoKind::ExtraLetter, TypoKind::DropLetter, TypoKind::Swap];
impl TypoKind {
    pub fn name(self) -> &'static str {
        ["shift", "vowel", "adjacent", "drop-sign", "sukun", "extra-letter", "drop-letter", "swap"][self as usize]
    }
}

/// One typo of the given kind in `w`, or None when the word offers no place for it.
pub fn plant_typo(w: &[Ch], kind: TypoKind, r: &mut dyn FnMut() -> f64) -> Option<Vec<Ch>> {
    let all = u(ALL);
    let fili: Vec<Ch> = all.iter().copied().filter(|&c| is_fili(c)).collect();
    let mut c: Vec<Ch> = w.to_vec();
    let pick = |c: &Vec<Ch>, r: &mut dyn FnMut() -> f64, ok: &dyn Fn(usize) -> bool| -> Option<usize> {
        let idx: Vec<usize> = (0..c.len()).filter(|&i| ok(i)).collect();
        if idx.is_empty() { None } else { Some(idx[(r() * idx.len() as f64).floor() as usize]) }
    };
    let choose = |xs: &[Ch], r: &mut dyn FnMut() -> f64| -> Option<Ch> {
        let i = (r() * xs.len() as f64).floor() as usize;
        xs.get(i).copied()
    };
    match kind {
        TypoKind::Shift => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| all.iter().any(|&x| shift_twin(cc[k], x)))?;
            let opts: Vec<Ch> = all.iter().copied().filter(|&x| shift_twin(c[i], x)).collect();
            c[i] = choose(&opts, r)?;
        }
        TypoKind::Vowel => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| is_fili(cc[k]))?;
            let opts: Vec<Ch> = fili.iter().copied().filter(|&x| x != c[i] && !shift_twin(c[i], x)).collect();
            c[i] = choose(&opts, r)?;
        }
        TypoKind::Adjacent => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| all.iter().any(|&x| adjacent_keys(cc[k], x)))?;
            let opts: Vec<Ch> = all.iter().copied().filter(|&x| adjacent_keys(c[i], x)).collect();
            c[i] = choose(&opts, r)?;
        }
        TypoKind::DropSign => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| k > 0 && is_fili(cc[k]))?;
            c.remove(i);
        }
        TypoKind::Sukun => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| k > 0 && (is_fili(cc[k]) || cc[k] == SUKUN))?;
            if c[i] == SUKUN {
                c.remove(i);
            } else {
                c[i] = SUKUN;
            }
        }
        TypoKind::ExtraLetter => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| all.iter().any(|&x| adjacent_keys(cc[k], x)))?;
            let at = i + if r() < 0.5 { 0 } else { 1 };
            let opts: Vec<Ch> = all.iter().copied().filter(|&x| adjacent_keys(c[i], x) && is_cons(x)).collect();
            // JS splices in `undefined`, which join() prints as "": nothing inserted.
            if let Some(x) = choose(&opts, r) {
                c.insert(at, x);
            }
        }
        TypoKind::DropLetter => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| k > 0 && is_cons(cc[k]) && k + 1 < cc.len())?;
            let n = if is_cons(c[i + 1]) { 1 } else { 2 };
            c.drain(i..(i + n).min(c.len()));
        }
        TypoKind::Swap => {
            let cc = c.clone();
            let i = pick(&c, r, &|k| k + 1 < cc.len() && cc[k] != cc[k + 1] && is_cons(cc[k]) == is_cons(cc[k + 1]))?;
            c.swap(i, i + 1);
        }
    }
    if c == w { None } else { Some(c) }
}

/// Lines of a fixture: split on \r?\n, trimmed, blanks dropped.
pub fn load_fixture(text: &str) -> Vec<Vec<Ch>> {
    text.split('\n')
        .map(|l| {
            let w = u(l);
            let s = w.iter().position(|&c| !js_space(c)).unwrap_or(w.len());
            let e = w.iter().rposition(|&c| !js_space(c)).map(|i| i + 1).unwrap_or(s);
            w[s..e.max(s)].to_vec()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

#[derive(Default, Debug, Clone)]
pub struct KindStats {
    pub planted: usize,
    pub caught: usize,
    pub top3: usize,
    pub real_word: usize,
}
#[derive(Default, Debug, Clone)]
pub struct EvalResult {
    pub words: usize,
    pub paragraphs: usize,
    pub clean_flags: Vec<(String, Vec<String>, String)>,
    pub planted: usize,
    pub real_word: usize,
    pub caught: usize,
    pub top1: usize,
    pub top3: usize,
    pub other_flags: usize,
    pub by_kind: Vec<(TypoKind, KindStats)>,
    pub misses: Vec<(String, String, TypoKind)>,
    pub ms_per_paragraph: f64,
}

fn s16(w: &[Ch]) -> String {
    String::from_utf16_lossy(w)
}

/// `p.split(/\s+/).length`
fn js_split_len(p: &[Ch]) -> usize {
    let mut n = 1;
    let mut i = 0;
    while i < p.len() {
        if js_space(p[i]) {
            n += 1;
            while i < p.len() && js_space(p[i]) {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    n
}

/// Thaana words the eval may plant a typo in:
/// `/(?<![^\s(،.])[ހ-ޱ]+(?=[\s،.)]|$)/g`.
fn plant_sites(p: &[Ch]) -> Vec<(usize, usize)> {
    let before_ok = |c: Ch| js_space(c) || c == b'(' as u16 || c == 0x060C || c == b'.' as u16;
    let after_ok = |c: Ch| js_space(c) || c == 0x060C || c == b'.' as u16 || c == b')' as u16;
    let mut out = Vec::new();
    let mut i = 0;
    while i < p.len() {
        if is_thaana(p[i]) {
            let s = i;
            while i < p.len() && is_thaana(p[i]) {
                i += 1;
            }
            let bok = s == 0 || before_ok(p[s - 1]);
            let aok = i == p.len() || after_ok(p[i]);
            if bok && aok {
                out.push((s, i));
            }
        } else {
            i += 1;
        }
    }
    out
}

pub fn run_eval(sources: &[(&str, Vec<Vec<Ch>>)], dv: &DvSpeller, seed: u32) -> EvalResult {
    let mut r = rng(seed);
    let mut res = EvalResult { by_kind: KINDS.iter().map(|&k| (k, KindStats::default())).collect(), ..Default::default() };
    let none = |_: &[Ch]| false;
    let t0 = std::time::Instant::now();
    let mut k = 0usize;
    for (source, paras) in sources {
        for p in paras {
            res.paragraphs += 1;
            res.words += js_split_len(p);
            for i in spell_issues(p, dv, &none) {
                res.clean_flags.push((s16(&i.word), i.suggestions.iter().map(|s| s16(s)).collect(), source.to_string()));
            }
            let sites: Vec<(usize, usize)> = plant_sites(p).into_iter().filter(|&(s, e)| skeleton_len(&p[s..e]) >= 3 && dv.count(&p[s..e]) >= 100).collect();
            if sites.is_empty() {
                continue;
            }
            let (ms, me) = sites[(r() * sites.len() as f64).floor() as usize];
            let kind = KINDS[k % KINDS.len()];
            k += 1;
            let target = &p[ms..me];
            let Some(typo) = plant_typo(target, kind, &mut r) else { continue };
            let mut text = p[..ms].to_vec();
            text.extend_from_slice(&typo);
            text.extend_from_slice(&p[me..]);
            let bk = &mut res.by_kind.iter_mut().find(|(kk, _)| *kk == kind).unwrap().1;
            if dv.known(&typo) {
                res.real_word += 1;
                bk.real_word += 1;
                continue;
            }
            res.planted += 1;
            bk.planted += 1;
            let flags: Vec<Issue> = spell_issues(&text, dv, &none);
            let hit = flags.iter().find(|f| f.start < ms + typo.len() && ms < f.start + f.len);
            res.other_flags += flags.len() - usize::from(hit.is_some());
            let Some(hit) = hit else {
                res.misses.push((s16(&typo), s16(target), kind));
                continue;
            };
            res.caught += 1;
            bk.caught += 1;
            let fixed: Vec<Vec<Ch>> = hit
                .suggestions
                .iter()
                .map(|s| {
                    let mut f = text[..hit.start].to_vec();
                    f.extend_from_slice(s);
                    f.extend_from_slice(&text[hit.start + hit.len..]);
                    f
                })
                .collect();
            // The meant word as written, or in its rule-correct form when the source
            // text itself breaks a rule (ނެތްނަމަ in the text, ނެތް ނަމަ suggested).
            let right = |f: &Vec<Ch>| {
                f == p
                    || dv.rule_fix(target).is_some_and(|(t, _)| {
                        let mut q = p[..ms].to_vec();
                        q.extend_from_slice(&t);
                        q.extend_from_slice(&p[me..]);
                        *f == q
                    })
            };
            if fixed.first().is_some_and(right) {
                res.top1 += 1;
            }
            if fixed.iter().any(right) {
                res.top3 += 1;
                bk.top3 += 1;
            }
        }
    }
    res.ms_per_paragraph = t0.elapsed().as_secs_f64() * 1000.0 / (res.paragraphs as f64 * 2.0);
    res
}

/// The user's own test lines: typo -> the word meant.
pub const USER_CASES: [(&str, &str); 4] = [("ބަނުންވަނީ", "ބޭނުންވަނީ"), ("ކޮނސަކަމެއް", "ކޮންކަމެއް"), ("ހިމސނައިގެން", "ހިމަނައިގެން"), ("މިކސން", "މިކަން")];
