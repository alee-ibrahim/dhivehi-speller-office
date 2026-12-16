//! The Dhivehi speller: deterministic, local, no model.
//!
//! A word is correct when it is a corpus form (not a "suspect": a rare form one
//! cheap edit from a far more common one), a Radheef headword, a headword plus
//! a corpus-mined suffix chain (with the sukun/fili change and sandhi at the
//! join), two common words written together, a word with the prefixes
//! މި/އެ/ނު or a clitic (ތޯ, އޭ, މެ …), or any of these with dotted letters
//! folded to plain. A derived form never seen in the corpus that is one cheap
//! slip from a very common form is that form mistyped. Suggestions come from an
//! index keyed by consonant skeleton, ranked by a Thaana keyboard-aware edit
//! distance, then frequency. Ported from the author's TypeScript speller, with
//! identical decisions and suggestion order, plus one rule of its own: plain
//! spellings of the words the Dhivehi Academy requires dotted (Hijri months,
//! Arabic titles, religious terms, protected Arabic names) are flagged with the
//! official dotted form first (`required_fix`, data/thikijehi-required.tsv),
//! and the other word-level Academy rules (`rule_fix`, data/dba-spelling.tsv).
//! Radheef wins: a Radheef headword, or a headword plus an ending, is never
//! flagged by a rule or a suspect test (`radheef_form`, `radheef_known`).

use crate::thaana::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Mutex;

type Word = Box<[Ch]>;

pub mod params {
    pub const MIN_COUNT: u32 = 5;
    pub const SUGGEST_MIN_COUNT: u32 = 20;
    pub const COMPOUND_MIN_COUNT: u32 = 100;
    pub const NEAR_COMMON_MIN_COUNT: u32 = 2000;
    pub const NEAR_COMMON_MAX_DIST: f64 = 0.6;
    pub const CORPUS_STEM_MIN_COUNT: u32 = 300;
    /// A plain spelling reached by folding dotted letters is a typo when it is
    /// this rare and a form this many times as common is one cheap edit away
    /// (the build-time suspect test, applied at run time to folded words).
    pub const SUSPECT_MAX_COUNT: u32 = 300;
    pub const SUSPECT_MAX_DIST: f64 = 0.7;
    pub fn suspect_ratio(count: u32) -> f64 {
        if count <= 30 {
            40.0
        } else if count <= 100 {
            150.0
        } else {
            600.0
        }
    }
    /// A partly dotted spelling is a slip when a more fully dotted spelling of
    /// the same word is at least this many times as common (ހައްޤު, ޙައްގު -> ޙައްޤު).
    pub const MIXED_DOTS_RATIO: u32 = 5;
}
use params::*;

/// Correct words the rules miss, confirmed by review (dv.ts DV_ALLOW).
pub const DV_ALLOW: &[&str] = &["ފިރްޢައުނާއި", "ނުނިންމެންޏާ", "ހުށަހަޅާފިނަމަ", "އިސްތިލާޙުތައް", "އޮޑިޓަޑް"];
const PREFIXES: &[&str] = &["މި", "އެ", "ނު"];
/// One-letter suffix chains that are case endings (genitive, ablative, dative,
/// comitative, indefinite, topic): the only short chains that count for Radheef precedence.
pub const SHORT_ENDINGS: &[&str] = &["ގެ", "ން", "ށް", "ަށް", "ާއި", "ެއް", "ަކީ", "ަކު", "ަކާ", "ުން", "ިން", "ީން", "ުގެ", "ިގެ", "ީގެ", "ާގެ", "ޭގެ", "ްގެ"];
const CLITICS: &[&str] = &["ތޯއޭ", "ތޯ", "ތަ", "ދޯ", "އޭ", "ނޭ", "ހޭ", "ޔޭ", "މެ", "ތީވެ", "ތީ", "ކަން", "ކަމަށް", "ކަމަށާއި", "ވެސް", "ހެއްޔެވެ", "ހެއްޔޭ", "ހެން", "ފަދަ"];

/// Raw build data (dv-speller.json.gz).
pub struct DvData {
    pub heads: Vec<String>,
    pub tails: Vec<String>,
    pub suspects: Vec<String>,
    /// `<dotted word> TAB <category>` lines (data/thikijehi-required.tsv); empty = no required-thikijehi check.
    pub required: String,
    /// `<kind> TAB <from> TAB <to>` lines (data/dba-spelling.tsv); empty = these rules off.
    pub spelling: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scored {
    pub word: Vec<Ch>,
    pub distance: f64,
}

pub struct DvSpeller {
    freq: FxHashMap<Word, u32>,
    heads: FxHashSet<Word>,
    plain_seen: FxHashSet<Word>,
    head_set: FxHashSet<Word>,
    stems: FxHashSet<Word>,
    tails: FxHashSet<Word>,
    max_tail: usize,
    /// Suggestion candidates, by id.
    cands: Vec<Word>,
    cand_freq: Vec<u32>,
    index: FxHashMap<Word, Vec<u32>>,
    allow: FxHashSet<Word>,
    /// Plain spelling -> corpus forms with dotted letters that fold to it.
    by_fold: FxHashMap<Word, Vec<u32>>,
    dotted_forms: Vec<Word>,
    /// Plain spelling -> the dotted spelling the Academy requires.
    required: FxHashMap<Word, Word>,
    /// Words the rules keep dotted; never reduced.
    protected: FxHashSet<Word>,
    /// Radheef headwords exactly as listed.
    raw_heads: FxHashSet<Word>,
    /// Join stems of the Radheef headwords only (ބޭނުން -> ބޭނުނ, ބޭނުމ), for `radheef_form`.
    head_stems: FxHashSet<Word>,
    /// Suffix chains that end in a particle the Academy writes apart (ވެސް, ނަމަ, އެކު …):
    /// a word ending in one is two words, not a headword plus an ending.
    particle_tails: FxHashSet<Word>,
    short_endings: Vec<Vec<Ch>>,
    /// Corpus forms dropped as likely typos (dv-speller.json.gz `suspects`).
    suspects: FxHashSet<Word>,
    /// Rule 9, the book's named examples: dotted -> plain.
    reduce_named: FxHashMap<Word, Word>,
    /// Non-standard month spelling -> official.
    months: FxHashMap<Word, Word>,
    /// House number spellings (data/dba-spelling.tsv `house-number`): 80 އަށްޑިހަ, 200 ދުއިސައްތަ.
    house_numbers: FxHashMap<Word, Word>,
    /// Rule 3: ޚ/ޣ dropped -> the headword with them.
    nodrop: FxHashMap<Word, Word>,
    /// Rule 5's table: dotted letter -> plain letter (ޜ -> ޝ by default).
    fold5: Vec<(Ch, Ch)>,
    /// Rule 5: word starts in which the book writes ޜ as ޒ (ޓެލެވިޜ- -> ޓެލެވިޒ-).
    zhe_z: Vec<(Word, Word)>,
    /// Rule 5's own example pairs: dotted -> plain, exactly as the book gives them.
    named5: FxHashMap<Word, Word>,
    /// §6(ށ) particles that stand apart, longest first.
    particles: Vec<Vec<Ch>>,
    /// The comitative endings after which އެކު stands apart (ާ, ާއި).
    comitative: Vec<Vec<Ch>>,
    /// §5(ށ): count words and scale words, each written apart.
    count_words: Vec<Vec<Ch>>,
    scale_words: Vec<Vec<Ch>>,
    prefixes: Vec<Vec<Ch>>,
    clitics: Vec<Vec<Ch>>,
    cache: Mutex<FxHashMap<Word, bool>>,
}

fn last(w: &[Ch]) -> Ch {
    *w.last().unwrap_or(&0)
}
/// The stems a sign-initial suffix joins to: the word minus its last sign, and
/// for -ން / -ސް / -ށް also the sandhi stem (ބޭނުން -> ބޭނުމ-, ބަސް -> ބަހ-).
fn join_stems(w: &[Ch]) -> Vec<Word> {
    let mut out: Vec<Word> = vec![w[..w.len() - 1].into()];
    let n = w.len();
    if n >= 2 && w[n - 1] == SUKUN {
        match w[n - 2] {
            0x0782 => out.push([&w[..n - 2], &[0x0789]].concat().into()),          // ން -> މ
            0x0790 | 0x0781 => out.push([&w[..n - 2], &[0x0780]].concat().into()), // ސް ށް -> ހ
            _ => {}
        }
    }
    out
}
fn ends_with(w: &[Ch], s: &[Ch]) -> bool {
    w.len() >= s.len() && &w[w.len() - s.len()..] == s
}
/// `w.slice(-3)` in JavaScript.
fn tail3(w: &[Ch]) -> &[Ch] {
    &w[w.len().saturating_sub(3)..]
}

impl DvSpeller {
    pub fn new(vocab_tsv: &str, data: &DvData) -> DvSpeller {
        let suspects: FxHashSet<Word> = data.suspects.iter().map(|s| u(s).into()).collect();
        // freq in TSV order (JS Map insertion order).
        let mut freq: FxHashMap<Word, u32> = FxHashMap::default();
        let mut order: Vec<Word> = Vec::new();
        for line in vocab_tsv.split('\n') {
            let Some(tab) = line.find('\t') else { continue };
            if tab < 1 {
                continue;
            }
            let c: u32 = line[tab + 1..].trim().parse::<f64>().map(|x| x as u32).unwrap_or(0);
            if c < MIN_COUNT {
                continue;
            }
            let w: Word = u(&line[..tab]).into();
            if suspects.contains(&w) {
                continue;
            }
            if freq.insert(w.clone(), c).is_none() {
                order.push(w);
            }
        }
        // heads: data order, then folded spellings.
        let mut heads: FxHashSet<Word> = FxHashSet::default();
        let mut head_order: Vec<Word> = Vec::new();
        for h in &data.heads {
            let w: Word = u(h).into();
            if heads.insert(w.clone()) {
                head_order.push(w);
            }
        }
        for h in &data.heads {
            let w: Word = fold_dotted(&u(h)).into();
            if heads.insert(w.clone()) {
                head_order.push(w);
            }
        }
        let mut plain_seen = FxHashSet::default();
        for w in &order {
            if has_dotted(w) {
                plain_seen.insert(fold_dotted(w).into_boxed_slice());
            }
        }
        // makeMorph
        let head_set = heads.clone();
        let mut stems: FxHashSet<Word> = FxHashSet::default();
        for h in &head_set {
            if skeleton_len(h) >= 2 && is_mark(last(h)) {
                stems.extend(join_stems(h));
            }
        }
        for w in &order {
            let c = freq[w];
            let l = last(w);
            if c >= CORPUS_STEM_MIN_COUNT && (l == 0x07AA || l == SUKUN) && skeleton_len(w) >= 2 {
                stems.extend(join_stems(w));
            }
        }
        let tails: FxHashSet<Word> = data.tails.iter().map(|t| u(t).into()).collect();
        let max_tail = tails.iter().map(|t| t.len()).max().unwrap_or(0);
        // Suggestion index: common forms, then lemmas not in freq; most common first (stable).
        let mut cands: Vec<Word> = Vec::new();
        let mut cand_freq: Vec<u32> = Vec::new();
        let mut index: FxHashMap<Word, Vec<u32>> = FxHashMap::default();
        let mut add = |w: &Word, f: u32| {
            let id = cands.len() as u32;
            cands.push(w.clone());
            cand_freq.push(f);
            index.entry(skeleton(w).into()).or_default().push(id);
        };
        for w in &order {
            let c = freq[w];
            if c >= SUGGEST_MIN_COUNT {
                add(w, c);
            }
        }
        for h in &head_order {
            if !freq.contains_key(h) && skeleton_len(h) >= 2 {
                add(h, 0);
            }
        }
        for l in index.values_mut() {
            l.sort_by(|&a, &b| cand_freq[b as usize].cmp(&cand_freq[a as usize]));
        }
        let mut by_fold: FxHashMap<Word, Vec<u32>> = FxHashMap::default();
        let mut dotted_forms: Vec<Word> = Vec::new();
        for w in &order {
            let f = fold_dotted(w);
            if *f != **w {
                by_fold.entry(f.into()).or_default().push(dotted_forms.len() as u32);
                dotted_forms.push(w.clone());
            }
        }
        // Words the Academy requires dotted: plain spelling -> official spelling.
        // A plain spelling that is a Radheef headword in its own right (ސަފަރު
        // "travel" for the month ޞަފަރު) is a different word and is never flagged,
        // and neither are the meaning pairs (ޢަމަލު / އަމަލު).
        let raw_heads: FxHashSet<Word> = data.heads.iter().map(|h| u(h).into()).collect();
        let mut required: FxHashMap<Word, Word> = FxHashMap::default();
        for line in data.required.lines() {
            let mut cols = line.split('\t');
            let (Some(word), cat) = (cols.next(), cols.next().unwrap_or("")) else { continue };
            if word.is_empty() || cat == "meaning-pair" {
                continue;
            }
            let dotted: Word = u(word).into();
            let plain: Word = fold_dotted(&dotted).into();
            if plain == dotted || raw_heads.contains(&plain) {
                continue;
            }
            required.entry(plain).or_insert(dotted);
        }
        // Every word the rules keep dotted (names, months, titles, religious terms,
        // meaning pairs): never reduced to plain letters.
        let protected: FxHashSet<Word> = data.required.lines().filter_map(|l| l.split('\t').next()).filter(|w| !w.is_empty()).map(|w| u(w).into()).collect();
        // Other word-level DBA spelling rules (data/dba-spelling.tsv).
        let mut reduce_named: FxHashMap<Word, Word> = FxHashMap::default();
        let mut months: FxHashMap<Word, Word> = FxHashMap::default();
        let mut house_numbers: FxHashMap<Word, Word> = FxHashMap::default();
        let mut fold5: Vec<(Ch, Ch)> = Vec::new();
        let mut zhe_z: Vec<(Word, Word)> = Vec::new();
        let mut named5: FxHashMap<Word, Word> = FxHashMap::default();
        let mut particles: Vec<Vec<Ch>> = Vec::new();
        let mut comitative: Vec<Vec<Ch>> = Vec::new();
        let mut count_words: Vec<Vec<Ch>> = Vec::new();
        let mut scale_words: Vec<Vec<Ch>> = Vec::new();
        for line in data.spelling.lines() {
            let c: Vec<&str> = line.split('\t').collect();
            if c.len() < 3 {
                continue;
            }
            let (from, to): (Word, Word) = (u(c[1]).into(), u(c[2]).into());
            match c[0] {
                "reduce-named" => {
                    reduce_named.insert(from, to);
                }
                "month" => {
                    months.insert(from, to);
                }
                "house-number" => {
                    house_numbers.insert(from, to);
                }
                "fold5" if from.len() == 1 && to.len() == 1 => fold5.push((from[0], to[0])),
                "zhe-z" => zhe_z.push((from, to)),
                "plain-named-5" => {
                    named5.insert(from, to);
                }
                "particle-apart" => particles.push(from.to_vec()),
                "particle-after-comitative" => {
                    particles.push(from.to_vec());
                    comitative.push(to.to_vec());
                }
                "number-count" => count_words.push(from.to_vec()),
                "number-scale" => scale_words.push(from.to_vec()),
                _ => {}
            }
        }
        particles.dedup();
        particles.sort_by_key(|p| std::cmp::Reverse(p.len())); // stable: ނަމަވެސް before ނަމަ and ވެސް
        count_words.sort_by_key(|c| std::cmp::Reverse(c.len()));
        // Rule 3 (ޚ ޣ are Dhivehi sounds, never dropped): a Radheef headword with ޚ or
        // ޣ written with ހ / ގ instead, unless that plain spelling is a headword itself
        // (ހަބަރު, the medicine, beside ޚަބަރު, news).
        let mut nodrop: FxHashMap<Word, Word> = FxHashMap::default();
        if !data.spelling.is_empty() {
            for h in &raw_heads {
                if !h.iter().any(|&c| c == 0x079A || c == 0x07A3) {
                    continue;
                }
                let plain: Word = h.iter().map(|&c| if c == 0x079A { 0x0780 } else if c == 0x07A3 { 0x078E } else { c }).collect::<Vec<_>>().into();
                if !raw_heads.contains(&plain) && skeleton_len(&plain) >= 2 {
                    nodrop.insert(plain, h.clone());
                }
            }
        }
        // Radheef precedence: the join stems of the headwords themselves, and the
        // suffix chains that are really a stand-apart particle.
        let mut head_stems: FxHashSet<Word> = FxHashSet::default();
        // Only a final ު or sukun gives way to an ending (ގައުމު -> ގައުމަށް, ބޭނުން ->
        // ބޭނުމަށް), as for the corpus stems; a final ަ does not (ދެހަ + ާސް is not ދެހާސް).
        for h in &raw_heads {
            let l = last(h);
            if skeleton_len(h) >= 2 && (l == 0x07AA || l == SUKUN) {
                head_stems.extend(join_stems(h));
            }
        }
        let particle_tails: FxHashSet<Word> = tails.iter().filter(|t| particles.iter().any(|p| ends_with(t, p))).cloned().collect();
        let mut allow = FxHashSet::default();
        for a in DV_ALLOW {
            allow.insert(u(a).into_boxed_slice());
            allow.insert(fold_dotted(&u(a)).into_boxed_slice());
        }
        DvSpeller {
            freq,
            heads,
            plain_seen,
            head_set,
            stems,
            tails,
            max_tail,
            cands,
            cand_freq,
            index,
            allow,
            by_fold,
            dotted_forms,
            required,
            protected,
            raw_heads,
            head_stems,
            particle_tails,
            short_endings: SHORT_ENDINGS.iter().map(|e| u(e)).collect(),
            suspects,
            reduce_named,
            months,
            house_numbers,
            nodrop,
            fold5,
            zhe_z,
            named5,
            particles,
            comitative,
            count_words,
            scale_words,
            prefixes: PREFIXES.iter().map(|p| u(p)).collect(),
            clitics: CLITICS.iter().map(|p| u(p)).collect(),
            cache: Mutex::new(FxHashMap::default()),
        }
    }

    /// Corpus count (0 when unseen or a suspect).
    pub fn count(&self, w: &[Ch]) -> u32 {
        self.freq.get(w).copied().unwrap_or(0)
    }
    fn attested(&self, w: &[Ch], min: u32) -> bool {
        self.count(w) >= min
    }
    fn seen(&self, w: &[Ch]) -> bool {
        self.freq.contains_key(w) || self.plain_seen.contains(w)
    }
    fn base(&self, w: &[Ch]) -> bool {
        self.seen(w) || self.heads.contains(w) || self.morph(w)
    }
    fn morph(&self, w: &[Ch]) -> bool {
        let start = 2.max(w.len().saturating_sub(self.max_tail));
        for i in start..w.len() {
            let t = &w[i..];
            if !self.tails.contains(t) {
                continue;
            }
            let p = &w[..i];
            let ok = if is_cons(t[0]) {
                self.head_set.contains(p) && is_mark(last(p)) && skeleton_len(p) >= 2
            } else {
                self.stems.contains(p)
            };
            if ok {
                return true;
            }
        }
        false
    }
    fn compound(&self, w: &[Ch], depth: u8) -> bool {
        if w.len() < 3 {
            return false;
        }
        for i in 2..w.len() - 1 {
            if !is_mark(w[i - 1]) || !is_cons(w[i]) {
                continue;
            }
            let (a, b) = (&w[..i], &w[i..]);
            if skeleton_len(a) < 2 || skeleton_len(b) < 2 {
                continue;
            }
            let ok = if self.attested(a, COMPOUND_MIN_COUNT) {
                self.attested(b, COMPOUND_MIN_COUNT) || self.morph(b) || (depth == 0 && self.compound(b, 1))
            } else {
                self.attested(b, 20_000) && self.base(a)
            };
            if ok {
                return true;
            }
        }
        false
    }
    fn prefixed(&self, w: &[Ch]) -> bool {
        for p in &self.prefixes {
            if w.starts_with(p) && w.get(p.len()).is_some_and(|&c| is_cons(c)) && skeleton_len(w) >= 3 {
                let rest = &w[p.len()..];
                if self.base(rest) || self.compound(rest, 1) {
                    return true;
                }
            }
        }
        false
    }
    fn clitic(&self, w: &[Ch]) -> bool {
        for c in &self.clitics {
            if !ends_with(w, c) || w.len() <= c.len() {
                continue;
            }
            let b = &w[..w.len() - c.len()];
            if skeleton_len(b) >= 2
                && is_mark(last(b))
                && (self.attested(b, 20) || self.heads.contains(b) || self.morph(b) || self.compound(b, 1) || self.prefixed(b))
            {
                return true;
            }
        }
        false
    }
    fn loan_join(&self, w: &[Ch]) -> bool {
        if w.len() < 2 {
            return false;
        }
        for i in 1..w.len() - 1 {
            if (w[i] != 0x0783 && w[i] != 0x078E) || !is_cons(w[i + 1]) {
                continue;
            }
            let (a, b) = (&w[..=i], &w[i + 1..]);
            if skeleton_len(a) < 2 {
                continue;
            }
            let mut au = a.to_vec();
            au.push(0x07AA);
            let mut asuk = a.to_vec();
            asuk.push(SUKUN);
            if !(self.attested(&au, 20) || self.attested(&asuk, 20) || self.attested(a, 20)) {
                continue;
            }
            if self.tails.contains(b) || self.attested(b, COMPOUND_MIN_COUNT) || self.clitics.iter().any(|c| c.as_slice() == b) {
                return true;
            }
        }
        false
    }
    fn wraps_seen(&self, w: &[Ch]) -> bool {
        self.prefixes.iter().any(|p| w.starts_with(p) && w.get(p.len()).is_some_and(|&c| is_cons(c)) && skeleton_len(w) >= 3 && self.seen(&w[p.len()..]))
            || self
                .clitics
                .iter()
                .any(|c| ends_with(w, c) && w.len() > c.len() && is_mark(w[w.len() - c.len() - 1]) && self.attested(&w[..w.len() - c.len()], 20))
    }
    fn derived(&self, w: &[Ch]) -> bool {
        self.morph(w) || self.prefixed(w) || self.clitic(w) || self.compound(w, 0) || self.loan_join(w)
    }
    fn near_common(&self, w: &[Ch]) -> bool {
        let mut hit = false;
        skeleton_edits(&skeleton(w), |k| {
            if let Some(l) = self.index.get(k) {
                for &id in l {
                    let cand = &self.cands[id as usize];
                    if &**cand == w || self.cand_freq[id as usize] < NEAR_COMMON_MIN_COUNT || tail3(cand) != tail3(w) {
                        continue;
                    }
                    if thaana_distance(w, cand, NEAR_COMMON_MAX_DIST) <= NEAR_COMMON_MAX_DIST {
                        hit = true;
                        return true;
                    }
                }
            }
            false
        });
        hit
    }
    fn plain_known(&self, w: &[Ch]) -> bool {
        self.allow.contains(w) || self.seen(w) || self.heads.contains(w) || self.wraps_seen(w) || (self.derived(w) && !self.near_common(w))
    }

    /// A rare plain form one cheap edit from a far more common one (the
    /// build-time suspect test). Used on a dotted word's folded spelling, so
    /// a misspelt dotted word is not accepted through a misspelt plain one.
    fn rare_near_common(&self, f: &[Ch]) -> bool {
        let c = self.count(f);
        if c == 0 || c > SUSPECT_MAX_COUNT || self.heads.contains(f) {
            return false;
        }
        let need = suspect_ratio(c) * c as f64;
        let mut hit = false;
        skeleton_edits(&skeleton(f), |k| {
            if let Some(l) = self.index.get(k) {
                for &id in l {
                    let cand = &self.cands[id as usize];
                    if &**cand == f || (self.cand_freq[id as usize] as f64) < need {
                        continue;
                    }
                    if thaana_distance(f, cand, SUSPECT_MAX_DIST) <= SUSPECT_MAX_DIST {
                        hit = true;
                        return true;
                    }
                }
            }
            false
        });
        hit
    }

    /// Partly dotted: a spelling of the same word with these dotted letters
    /// and more is MIXED_DOTS_RATIO times as common (ހައްޤު / ޙައްގު for ޙައްޤު).
    fn mixed_dots(&self, w: &[Ch]) -> bool {
        let f = fold_dotted(w);
        if f == w || self.heads.contains(w) || self.allow.contains(w) {
            return false;
        }
        let Some(ids) = self.by_fold.get(f.as_slice()) else { return false };
        let cw = self.count(w).max(1);
        ids.iter().any(|&id| {
            let v = &self.dotted_forms[id as usize];
            if &**v == w || v.len() != w.len() || self.count(v) < MIXED_DOTS_RATIO * cw {
                return false;
            }
            // v keeps every dotted letter of w and has at least one more.
            let mut more = false;
            for i in 0..w.len() {
                let (dw, dv) = (fold_char(w[i]) != w[i], fold_char(v[i]) != v[i]);
                if dw && v[i] != w[i] {
                    return false;
                }
                if dv && !dw {
                    more = true;
                }
            }
            more
        })
    }

    /// Radheef wins: a Radheef headword exactly as listed, or a headword plus a
    /// suffix chain (with the sukun/fili change and sandhi at the join), is
    /// correct. No Academy rule and no suspect test overrides it. A chain that
    /// ends in a stand-apart particle (ވެސް, ނަމަ, އެކު …) does not count: that
    /// is two words written together, not an ending. A one-letter chain counts
    /// only when it is a case ending (`SHORT_ENDINGS`). One exception stays, for
    /// an inflection never seen in the corpus only (`radheef_known`).
    /// The ordinal ވަނަ after a Radheef number counts too (އައްޑިހަވަނަ).
    pub fn radheef_form(&self, w: &[Ch]) -> bool {
        const VANA: [Ch; 4] = [0x0788, 0x07A6, 0x0782, 0x07A6];
        self.raw_heads.contains(w) || self.radheef_join(w) || (ends_with(w, &VANA) && w.len() > VANA.len() && self.raw_heads.contains(&w[..w.len() - VANA.len()]))
    }
    fn radheef_join(&self, w: &[Ch]) -> bool {
        let start = 2.max(w.len().saturating_sub(self.max_tail));
        for i in start..w.len() {
            let t = &w[i..];
            // A short chain (one letter) is a real ending only when it is a case
            // ending; others (ރު, ދު, ސް, ާސް, ީމަ …) mostly cut a word in the wrong
            // place (ހިޔާ + ރު is ހިޔާރު, which is ޚިޔާރު with ޚ dropped).
            if !self.tails.contains(t) || self.particle_tails.contains(t) || (skeleton_len(t) < 2 && !self.short_endings.iter().any(|e| e.as_slice() == t)) {
                continue;
            }
            let p = &w[..i];
            let ok = if is_cons(t[0]) { self.raw_heads.contains(p) && is_mark(last(p)) && skeleton_len(p) >= 2 } else { self.head_stems.contains(p) };
            if ok {
                return true;
            }
        }
        false
    }
    /// A Radheef form that is accepted outright. A headword always is. A
    /// headword plus an ending is, when the corpus has it (even as a "suspect")
    /// or it is not one cheap slip from a very common word: an unseen
    /// ބަނުން + ވަނީ is still ބޭނުންވަނީ mistyped.
    fn radheef_known(&self, w: &[Ch]) -> bool {
        self.raw_heads.contains(w) || (self.radheef_join(w) && (self.seen(w) || self.suspect_seen(w) || !self.near_common(w)))
    }
    /// Seen in the corpus but dropped from the counts as a suspect (a rare
    /// form one slip from a common one).
    fn suspect_seen(&self, w: &[Ch]) -> bool {
        self.suspects.contains(w)
    }

    /// True when the word is spelt correctly (or we cannot tell). Cached.
    pub fn known(&self, w: &[Ch]) -> bool {
        if let Ok(c) = self.cache.lock() {
            if let Some(&v) = c.get(w) {
                return v;
            }
        }
        let v = self.radheef_known(w) || self.known_by_rules(w);
        if let Ok(mut c) = self.cache.lock() {
            if c.len() > 200_000 {
                c.clear();
            }
            c.insert(w.into(), v);
        }
        v
    }

    fn known_by_rules(&self, w: &[Ch]) -> bool {
        let mut v = self.plain_known(w) && !self.mixed_dots(w);
        if !v {
            let f = fold_dotted(w);
            v = f != w && !self.mixed_dots(w) && self.plain_known(&f) && !self.rare_near_common(&f);
        }
        v && self.rule_fix(w).is_none()
    }

    /// Up to `n` corrections, best first, each with its Thaana distance.
    pub fn suggest_scored(&self, w: &[Ch], n: usize) -> Vec<Scored> {
        let k = skeleton_len(w);
        let max = if k <= 2 {
            0.7
        } else if k <= 3 {
            1.0
        } else if k <= 5 {
            1.6
        } else {
            2.0
        };
        let mut scored: Vec<(u32, f64, f64)> = Vec::new(); // (id, score, d) in insertion order
        let mut tried: FxHashSet<u32> = FxHashSet::default();
        let f = fold_dotted(w);
        let probes: Vec<&[Ch]> = if f == w { vec![w] } else { vec![w, &f] };
        for probe in probes {
            skeleton_edits(&skeleton(probe), |key| {
                if let Some(l) = self.index.get(key) {
                    for &id in l {
                        let cand = &self.cands[id as usize];
                        // Never offer a partly dotted slip (ހައްޤު) as a correction.
                        if &**cand == w || !tried.insert(id) || self.mixed_dots(cand) {
                            continue;
                        }
                        let d = thaana_distance(w, cand, max);
                        if d > max {
                            continue;
                        }
                        let fr = self.freq.get(&**cand).copied().unwrap_or(1) as f64;
                        let score = d - 0.15 * crate::jsmath::log10(1.0 + fr);
                        scored.push((id, score, d));
                    }
                }
                false
            });
        }
        // Stable sort by score, like Array.prototype.sort with (a, b) => a - b.
        scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        let mut out: Vec<Scored> = Vec::with_capacity(n);
        // A plain spelling of a word the Academy requires dotted: the official form comes first.
        if let Some((d, _)) = self.rule_fix(w) {
            let dist = thaana_distance(w, &d, f64::INFINITY);
            out.push(Scored { word: d, distance: dist });
        }
        for (id, _, d) in scored {
            if out.len() >= n {
                break;
            }
            let mut word = self.cands[id as usize].to_vec();
            // A candidate that breaks a rule is offered in its correct form
            // (ނެތްނށަމަ -> ނެތް ނަމަ, not ނެތްނަމަ).
            if let Some((fixed, _)) = self.rule_fix(&word) {
                word = fixed;
            }
            if out.iter().any(|s| s.word == word) || word.as_slice() == w {
                continue;
            }
            out.push(Scored { word, distance: d });
        }
        out
    }

    /// The official dotted spelling when `w` is a plain spelling (possibly
    /// inflected) of a word the Dhivehi Academy requires to keep its dots
    /// (Hijri months, Arabic titles, religious terms, protected Arabic names):
    /// ރަމަޒާން -> ރަމަޟާން, ރަމަޒާނުގެ -> ރަމަޟާނުގެ.
    pub fn required_fix(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if self.required.is_empty() || skeleton_len(w) < 2 {
            return None;
        }
        if let Some(d) = self.required.get(w) {
            return Some(d.to_vec());
        }
        // An inflected plain form is taken for the protected word when it is rare,
        // or when the dotted form is in use and the plain one is not far more
        // common; otherwise it is a word of its own (އަލުން "again" is not
        // ޢަލުން, from the name ޢަލި).
        let d = self.required_fix_raw(w)?;
        let (cw, cd) = (self.count(w), self.count(&d));
        if cw >= 20 && (cd < 5 || cw >= 20 * cd) {
            return None;
        }
        Some(d)
    }

    fn required_fix_raw(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if let Some(d) = self.required.get(w) {
            return Some(d.to_vec());
        }
        for i in 2..w.len() {
            let (p, rest) = (&w[..i], &w[i..]);
            if !(self.tails.contains(rest) || self.clitics.iter().any(|c| c.as_slice() == rest)) {
                continue;
            }
            if is_cons(rest[0]) {
                // whole word + a suffix that starts with a letter
                if let Some(d) = self.required.get(p) {
                    if is_mark(last(p)) {
                        let mut out = d.to_vec();
                        out.extend_from_slice(rest);
                        return Some(out);
                    }
                }
            } else {
                // the final ު or sukun gives way to a suffix that starts with a sign
                for m in [0x07AA, SUKUN] {
                    let mut base = p.to_vec();
                    base.push(m);
                    if let Some(d) = self.required.get(base.as_slice()) {
                        let mut out = d[..d.len() - 1].to_vec();
                        out.extend_from_slice(rest);
                        return Some(out);
                    }
                }
            }
        }
        None
    }
    pub fn suggest(&self, w: &[Ch], n: usize) -> Vec<Vec<Ch>> {
        self.suggest_scored(w, n).into_iter().map(|s| s.word).collect()
    }

    /// A Dhivehi Academy spelling rule this word breaks, with the correct form.
    /// Checked before the corpus: a rule flag wins over "the word is in the corpus",
    /// but never for a Radheef form (`radheef_form`): Radheef wins over every rule.
    pub fn rule_fix(&self, w: &[Ch]) -> Option<(Vec<Ch>, Rule)> {
        if skeleton_len(w) < 2 || self.radheef_form(w) {
            return None;
        }
        if let Some(d) = self.required_fix(w) {
            return Some((d, Rule::RequiredDots));
        }
        if let Some(p) = lookup_inflected(&self.reduce_named, w) {
            return Some((p, Rule::PlainNamed));
        }
        if let Some(p) = lookup_inflected(&self.months, w) {
            return Some((p, Rule::MonthName));
        }
        if let Some(p) = lookup_inflected(&self.named5, w) {
            return Some((p, Rule::AlwaysPlain));
        }
        if let Some(p) = self.always_plain(w) {
            return Some((p, Rule::AlwaysPlain));
        }
        if let Some(d) = lookup_inflected(&self.nodrop, w) {
            // The plain spelling in heavy use with the ޚ/ޣ spelling unseen is more
            // likely a different word than a dropped letter: leave it.
            if !(self.count(w) >= 50 && self.count(&d) == 0) {
                return Some((d, Rule::KeepDhivehiSounds));
            }
        }
        if let Some(s) = self.house_number(w) {
            return Some((s, Rule::HouseNumber));
        }
        if let Some(s) = self.number_apart(w) {
            return Some((s, Rule::NumberApart));
        }
        if let Some(s) = self.particle_apart(w) {
            return Some((s, Rule::ParticleApart));
        }
        if let Some(s) = self.sukun_as_ubufili(w) {
            return Some((s, Rule::SukunAsUbufili));
        }
        if let Some(p) = self.plain_standard(w) {
            return Some((p, Rule::PlainStandard));
        }
        None
    }

    /// Thikijehi rule 9: where Radheef gives a word plain, the plain spelling is
    /// standard. A dotted spelling (ޢަދަދު, ޢަދަދުތައް) is flagged, plain first
    /// (އަދަދު, އަދަދުތައް), when its plain fold is a Radheef headword (or a
    /// headword plus an ending), the word is not one the rules keep dotted
    /// (names, months, titles, religious terms, meaning pairs), and the plain
    /// spelling is in use MIXED_DOTS_RATIO times as often as the dotted one. Both
    /// spellings in common use (ޤާނޫނު / ގާނޫނު, ޙައްޤު / ހައްގު, ޝަރީޢަތް /
    /// ޝަރީއަތް) stay accepted. ޚ and ޣ never fold (rule 3).
    fn plain_standard(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if self.spelling_off() {
            return None;
        }
        let plain = fold_dotted(w);
        if plain == w || self.is_protected(w) || self.allow.contains(w) {
            return None;
        }
        // The word itself, or the base the ending comes off (stems_of keeps
        // positions, so the i-th stem of w folds to the i-th stem of plain).
        let base = if self.raw_heads.contains(plain.as_slice()) {
            None
        } else {
            let (sp, sw) = (stems_of(&plain), stems_of(w));
            Some(sp.iter().zip(sw).find(|(p, _)| self.raw_heads.contains(p.as_slice())).map(|(p, d)| (p.clone(), d))?)
        };
        let ratio_ok = |cp: u32, cw: u32| cp >= MIN_COUNT && cp >= MIXED_DOTS_RATIO * cw.max(1);
        let (cp, cw) = (self.count(&plain), self.count(w));
        let ok = if cp >= MIN_COUNT || cw >= MIN_COUNT {
            ratio_ok(cp, cw)
        } else if let Some((bp, bw)) = &base {
            // A rare inflection: decide on the base word's spellings.
            ratio_ok(self.count(bp), self.count(bw))
        } else {
            false
        };
        ok.then_some(plain)
    }

    /// House number spellings: ދުވިސައްތަ -> ދުއިސައްތަ (200), އައްޑިހަ -> އަށްޑިހަ (80),
    /// also with an ending (ދުވިސައްތައަށް) or the ordinal ވަނަ (އައްޑިހަވަނަ).
    fn house_number(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if let Some(t) = lookup_inflected(&self.house_numbers, w) {
            return Some(t);
        }
        let vana = u("ވަނަ");
        if ends_with(w, &vana) && w.len() > vana.len() {
            let mut t = lookup_inflected(&self.house_numbers, &w[..w.len() - vana.len()])?;
            t.extend_from_slice(&vana);
            return Some(t);
        }
        None
    }

    /// Word division 2024 §5(ށ): each number word is written apart. Only a count
    /// word glued to a scale word (ސަތޭކަ, ހާސް, ލައްކަ, މިލިއަން, ބިލިއަން), with
    /// an optional ordinal ވަނަ, which stays joined (§5(ނ)): ދެހާސް -> ދެ ހާސް,
    /// ދެހާސްވަނަ -> ދެ ހާސްވަނަ. Single-word numbers (ދުވިސައްތަ, ހާހާ, ފަސްދޮޅަސް)
    /// stay whole. Radheef's one-word ފަސްސަތޭކަ is not flagged: Radheef wins (`rule_fix`).
    fn number_apart(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        let vana = u("ވަނަ");
        let body = if ends_with(w, &vana) { &w[..w.len() - vana.len()] } else { w };
        for c in &self.count_words {
            if body.len() <= c.len() || &body[..c.len()] != c.as_slice() {
                continue;
            }
            let rest = &body[c.len()..];
            if self.scale_words.iter().any(|s| s.as_slice() == rest) {
                let mut out = c.clone();
                out.push(b' ' as u16);
                out.extend_from_slice(&w[c.len()..]);
                return Some(out);
            }
        }
        None
    }

    /// Thikijehi rule 11: a sukun on ޢ or ޣ inside an Arabic word is written as
    /// ު (މަޢުލޫމާތު, not މަޢްލޫމާތު; އަޣުލަބިއްޔަތު). Flagged only when that
    /// spelling is in use (5+ times in the corpus) or a Radheef headword, and the
    /// word is not a headword with the sukun itself (ވަޢްޟު); a slip like ރާޢްޖޭ
    /// (for ރާއްޖޭ) is left to the dictionary.
    fn sukun_as_ubufili(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if self.spelling_off() || self.raw_heads.contains(w) {
            return None;
        }
        let mut out = w.to_vec();
        let mut changed = false;
        for i in 0..w.len().saturating_sub(2) {
            if (w[i] == 0x07A2 || w[i] == 0x07A3) && w[i + 1] == SUKUN && is_cons(w[i + 2]) {
                out[i + 1] = 0x07AA;
                changed = true;
            }
        }
        if !changed || self.is_protected(w) {
            return None;
        }
        let ok = self.count(&out) >= MIN_COUNT || self.raw_heads.contains(out.as_slice()) || stems_of(&out).iter().any(|s| self.raw_heads.contains(s.as_slice()));
        ok.then_some(out)
    }

    /// Rule 5: ޘ ޛ ޟ ޡ ޥ ޜ are always written ސ ޒ ޒ ޒ ވ ޝ (ޜ as ޒ only in the
    /// words the book writes so: ޓެލެވިޒަން), except in the words the rules keep dotted. Only flagged when the plain spelling is evidenced
    /// (Radheef, or in use: 50+ times and at least a quarter as often as the
    /// dotted one), the same bar the dhivehi-rules fixer uses, since an
    /// unlisted Arabic name looks just like a word to reduce.
    fn always_plain(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if self.spelling_off() || !w.iter().any(|&c| self.fold5.iter().any(|&(d, _)| d == c)) {
            return None;
        }
        if self.is_protected(w) {
            return None;
        }
        let mut plain: Vec<Ch> = w.to_vec();
        if let Some((d, p)) = self.zhe_z.iter().find(|(d, _)| w.starts_with(d)) {
            plain.splice(..d.len(), p.iter().copied());
            plain.iter_mut().for_each(|c| if *c == 0x079C { *c = 0x0792 });
        }
        let plain: Vec<Ch> = plain.iter().map(|&c| self.fold5.iter().find(|&&(d, _)| d == c).map_or(c, |&(_, p)| p)).collect();
        let (cp, cw) = (self.count(&plain), self.count(w));
        let evidenced = self.raw_heads.contains(plain.as_slice()) || (cp >= 50 && 4 * cp >= cw) || stems_of(&plain).iter().any(|s| self.raw_heads.contains(s.as_slice()));
        evidenced.then_some(plain)
    }

    fn is_protected(&self, w: &[Ch]) -> bool {
        self.protected.contains(w) || stems_of(w).iter().any(|s| self.protected.contains(s.as_slice()))
    }

    fn spelling_off(&self) -> bool {
        self.reduce_named.is_empty() && self.months.is_empty()
    }

    /// §6(ށ) of the 2024 word-division rules: ވެސް, ނަމަވެސް, ނަމަ, ފަދަ, ޓަކައި,
    /// ފިޔަވައި, މެނުވީ, ކަހަލަ, ނުވަތަ, އެކަމަކު, and އެކު after the comitative
    /// -ާ / -ާއި (ކަމާއެކު), always stand apart. A joined form Radheef lists as
    /// one word (އެއްވެސް, ކޮންމެވެސް, އެހެންނަމަވެސް) is not an error.
    fn particle_apart(&self, w: &[Ch]) -> Option<Vec<Ch>> {
        if self.spelling_off() || self.raw_heads.contains(w) {
            return None;
        }
        let ekku = u("އެކު");
        for p in &self.particles {
            if w.len() <= p.len() + 1 || !ends_with(w, p) {
                continue;
            }
            let stem = &w[..w.len() - p.len()];
            if skeleton_len(stem) < 1 || !is_mark(last(stem)) {
                continue;
            }
            if *p == ekku && !self.comitative.iter().any(|c| ends_with(stem, c)) {
                continue;
            }
            let mut out = stem.to_vec();
            out.push(b' ' as u16);
            out.extend_from_slice(p);
            return Some(out);
        }
        None
    }
}

/// Which Dhivehi Academy rule a word breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Thikijehi rules 1, 4, 6, 10: words that keep their dotted letters (months, titles, religious terms, names).
    RequiredDots,
    /// Thikijehi rule 9: the book's own examples of words written plain (ގައުމު, ހަގީގަތް …).
    PlainNamed,
    /// Thikijehi rule 5: ޘ ޛ ޟ ޡ ޥ ޜ are always written plain (ޜ as ޝ), and the book's own pairs.
    AlwaysPlain,
    /// Thikijehi rule 3: ޚ and ޣ are Dhivehi sounds and are never dropped.
    KeepDhivehiSounds,
    /// Official month spellings (Gazette, 13 August 2013).
    MonthName,
    /// Word division 2024 §6(ށ): particles that always stand apart.
    ParticleApart,
    /// Word division 2024 §5(ށ): each number word apart (ދެ ހާސް).
    NumberApart,
    /// House number spelling: 200 is ދުއިސައްތަ (the 80 entry, އައްޑިހަ, is a Radheef headword, so it never applies).
    HouseNumber,
    /// Thikijehi rule 11: ު, not a sukun, on ޢ / ޣ inside an Arabic word (މަޢުލޫމާތު).
    SukunAsUbufili,
    /// Thikijehi rule 9: plain where Radheef gives the word plain and the plain spelling is far more common (އަދަދު, not ޢަދަދު).
    PlainStandard,
}

impl Rule {
    pub fn id(self) -> &'static str {
        match self {
            Rule::RequiredDots => "thikijehi-required",
            Rule::PlainNamed => "thikijehi-9-named",
            Rule::AlwaysPlain => "thikijehi-5-always-plain",
            Rule::KeepDhivehiSounds => "thikijehi-3-keep-kh-gh",
            Rule::MonthName => "month-official",
            Rule::ParticleApart => "division-6sh-particle-apart",
            Rule::NumberApart => "division-5sh-number-apart",
            Rule::HouseNumber => "house-number",
            Rule::SukunAsUbufili => "thikijehi-11-ubufili",
            Rule::PlainStandard => "thikijehi-9-plain-standard",
        }
    }
}

/// Case and derivational endings for finding an inflected word's base (as in dhivehi-rules' `stems`).
const STEM_ENDINGS: [&str; 18] = ["ތަކުގައި", "ތަކުގެ", "ތަކަށް", "ތަކުން", "ތައް", "ގައި", "އަކީ", "އަށް", "އިން", "އާއި", "އެއް", "ގެ", "ށް", "ން", "އާ", "އީ", "ކަން", "ކޮށް"];

/// Possible bases of an inflected word: the word minus an ending, with the
/// dative's ަ put back to ު, or a dropped final ު restored.
fn stems_of(w: &[Ch]) -> Vec<Vec<Ch>> {
    let mut out = Vec::new();
    for e in STEM_ENDINGS {
        let e = u(e);
        if ends_with(w, &e) && w.len() >= e.len() + 3 {
            let base = &w[..w.len() - e.len()];
            out.push(base.to_vec());
            let l = last(base);
            if l == 0x07A6 {
                let mut b = base[..base.len() - 1].to_vec();
                b.push(0x07AA);
                out.push(b);
            } else if !is_mark(l) {
                let mut b = base.to_vec();
                b.push(0x07AA);
                out.push(b);
            }
        }
    }
    out
}

/// `map[w]`, or for an inflected `w` the mapped base with the same ending.
fn lookup_inflected(map: &FxHashMap<Word, Word>, w: &[Ch]) -> Option<Vec<Ch>> {
    if map.is_empty() {
        return None;
    }
    if let Some(t) = map.get(w) {
        return Some(t.to_vec());
    }
    for e in STEM_ENDINGS {
        let e = u(e);
        if !ends_with(w, &e) || w.len() < e.len() + 3 {
            continue;
        }
        let base = &w[..w.len() - e.len()];
        if let Some(t) = map.get(base) {
            let mut out = t.to_vec();
            out.extend_from_slice(&e);
            return Some(out);
        }
        let l = last(base);
        // ގައުމު + ަށް -> ގައުމަށް: the dative turns the final ު into ަ
        if l == 0x07A6 {
            let mut k = base[..base.len() - 1].to_vec();
            k.push(0x07AA);
            if let Some(t) = map.get(k.as_slice()) {
                if last(t) == 0x07AA {
                    let mut out = t[..t.len() - 1].to_vec();
                    out.push(0x07A6);
                    out.extend_from_slice(&e);
                    return Some(out);
                }
            }
        } else if !is_mark(l) {
            // a final ު dropped before a sign-initial ending (ގައުމ + އިން is written ގައުމުން elsewhere)
            let mut k = base.to_vec();
            k.push(0x07AA);
            if let Some(t) = map.get(k.as_slice()) {
                if last(t) == 0x07AA {
                    let mut out = t[..t.len() - 1].to_vec();
                    out.extend_from_slice(&e);
                    return Some(out);
                }
            }
        }
    }
    None
}
