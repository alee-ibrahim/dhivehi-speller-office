//! The speller's rule tests (ported with the engine from its TypeScript
//! original), plus the behaviour Word needs from the bridge protocol.
use dvspell::dv::{DV_ALLOW, DvData, DvSpeller};
use dvspell::eval::{USER_CASES, load_fixture, run_eval};
use dvspell::issues::spell_issues;
use dvspell::thaana::u;

fn s(v: &[u16]) -> String {
    String::from_utf16_lossy(v)
}
fn none(_: &[u16]) -> bool {
    false
}

fn tiny() -> DvSpeller {
    let tsv = ["ބޭނުން\t50000", "ބޭނުންވަނީ\t30000", "ވަނީ\t90000", "ގާނޫނު\t9000", "ގާނޫނަށް\t3000", "މިކަން\t60000", "ކުރުމަށް\t9000", "ސެކްޝަނަށް\t500", "ގޮތް\t9000", "ސިޔާސަތު\t900", "ތަކުގެ\t5"]
        .join("\n");
    let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
    DvSpeller::new(&tsv, &DvData { heads: v(&["ބަނުން", "ގާނޫނު", "ސިޔާސަތު"]), tails: v(&["ުގެ", "ަށް", "ތަކުގެ", "ވަނީ"]), suspects: vec![], required: String::new(), spelling: String::new() })
}

#[test]
fn rules_on_a_tiny_dictionary() {
    let dv = tiny();
    let k = |w: &str| dv.known(&u(w));
    assert!(k("ގާނޫނަށް"), "a corpus form is known");
    assert!(k("ގާނޫނުގެ"), "lemma minus last sign + sign-initial tail");
    assert!(k("ސިޔާސަތުތަކުގެ"), "lemma + letter-initial tail");
    assert!(!k("ބަނުންވަނީ"), "derived form one slip from a very common one");
    assert_eq!(s(&dv.suggest(&u("ބަނުންވަނީ"), 3)[0]), "ބޭނުންވަނީ");
    assert!(k("ބޭނުންކުރުމަށް"), "compound of common words");
    assert!(k("މިސެކްޝަނަށް"), "މި on a seen word");
    assert!(k("ބޭނުންވަނީތޯ"), "question clitic");
    assert!(!k("ގާނޫނަޝް") && k("ޤާނޫނަށް"), "dotted spelling of a plain word");
    assert!(!k("މިކސން") && s(&dv.suggest(&u("މިކސން"), 3)[0]) == "މިކަން");
    let issues = spell_issues(&u("ގާނޫނަށް 2024ވަނަ މިކސން ރ. ABC ބޭނުން"), &dv, &none);
    assert_eq!(issues.len(), 1);
    assert_eq!(s(&issues[0].word), "މިކސން");
    assert_eq!(issues[0].start, u("ގާނޫނަށް 2024ވަނަ ").len());
    assert_eq!(spell_issues(&u("މިކަން، މިކސން، ބޭނުން"), &dv, &none).len(), 1, "Arabic comma does not hide a word");
    let ign = |w: &[u16]| s(w) == "މިކސން";
    assert_eq!(spell_issues(&u("މިކަން މިކސން"), &dv, &ign).len(), 0, "ignore list");
    assert_eq!(spell_issues(&u("ރައީސް ޒަރީރް ވަނީ"), &dv, &none).len(), 0, "names after a title");
}

#[test]
fn shipped_user_cases_and_floors() {
    let dv = dvspell::shipped();
    for (typo, meant) in USER_CASES {
        let sg = dv.suggest(&u(typo), 3);
        assert!(!dv.known(&u(typo)) && s(&sg[0]) == meant, "{typo}: {:?}", sg.iter().map(|x| s(x)).collect::<Vec<_>>());
    }
    // Reviewed words are accepted, unless an Academy rule says otherwise
    // (ހުށަހަޅާފިނަމަ: ނަމަ stands apart since word division 2024 §6(ށ)).
    assert!(DV_ALLOW.iter().all(|w| dv.known(&u(w)) || dv.rule_fix(&u(w)).is_some()));
    assert!(spell_issues(&u("ރެފަރަންސް ނަންބަރު އަދި ޕެންސަން ފަންޑު"), dv, &none).is_empty(), "loanword variants");
    // Accuracy floors on clean text: set DVSPELL_EVAL_FILES to one or more
    // UTF-8 files (one paragraph per line, separated by ';'). Skipped otherwise.
    let Ok(files) = std::env::var("DVSPELL_EVAL_FILES") else {
        eprintln!("DVSPELL_EVAL_FILES not set: accuracy floors skipped");
        return;
    };
    let names: Vec<String> = files.split(';').map(String::from).collect();
    let sources: Vec<(&str, Vec<Vec<u16>>)> = names.iter().map(|f| (f.as_str(), load_fixture(&std::fs::read_to_string(f).unwrap()))).collect();
    let r = run_eval(&sources, dv, 20261127);
    let recall = r.caught as f64 / r.planted as f64;
    let top3 = r.top3 as f64 / r.planted as f64;
    // Dictionary flags only: an Academy rule flag on real text is the rule working
    // (published text often writes ނަމަ or ދެހާސް joined).
    let dict_flags = r.clean_flags.iter().filter(|(w, _, _)| dv.rule_fix(&u(w)).is_none()).count();
    let per1k = 1000.0 * dict_flags as f64 / r.words as f64;
    assert!(recall >= 0.95 && top3 >= 0.90 && per1k <= 7.0, "recall {recall:.3} top3 {top3:.3} flags/1k {per1k:.2}");
}

#[test]
fn word_protocol() {
    let e = dvspell::Engine::new();
    let a = |l: &str| e.answer(l).unwrap();
    assert_eq!(a("0 ދިވެހި"), "*");
    assert_eq!(a("0 ދިވެހިބަސް،"), "*", "Arabic comma stripped");
    assert_eq!(a("0 ރާއްޖެ؟"), "*", "Arabic question mark stripped");
    assert_eq!(a("0 \"ރާއްޖެ\""), "*");
    assert_eq!(a("0 (މަޖްލިސް)؛"), "*");
    assert_eq!(a("0 2026"), "*", "numbers accepted");
    assert_eq!(a("0 abc-ބަސް"), "*", "mixed Latin-Thaana token accepted");
    assert_eq!(a("0 housekeeping"), "*", "Latin accepted");
    assert_eq!(a("0 ދިވެ\u{200C}ހި"), "*", "ZWNJ is a break; one-letter piece skipped");
    assert_eq!(a("0 ދިވެހި ރާއްޖެ؟ މަޖްލިސް."), "*", "multi-word span");
    assert_eq!(a("0 ދިވެހި މިކސން"), "#", "multi-word span with a typo");
    assert_eq!(a("0 މިކސން"), "#");
    assert_eq!(a("3 މިކސން").split('\t').nth(1), Some("މިކަން"));
    assert_eq!(a("30 މިކސން؟").split('\t').nth(1), Some("މިކަން؟"), "punctuation kept on the suggestion");
    assert!(a("3 ބަނުންވަނީ").split('\t').count() <= 4, "at most 3 suggestions");
    assert_eq!(a("bogus"), "!");
    assert!(a("$$d 1").starts_with("@@"));
    assert!(e.answer("   ").is_none());
    e.add_user_word(&u("މިކސން"));
    assert_eq!(a("0 މިކސން"), "*", "user word");
}

#[test]
fn thikijehi() {
    let dv = dvspell::shipped();
    let k = |w: &str| dv.known(&u(w));
    let first = |w: &str| s(&dv.suggest(&u(w), 3)[0]);
    // Correct dotted and plain spellings stay accepted.
    for w in ["ޤާނޫނު", "ގާނޫނު", "ޙައްޤު", "ހައްގު", "މަޖްލިސް", "މަޢުލޫމާތު", "މައުލޫމާތު", "ޚަބަރު", "ފުރުޞަތު", "ޤާނޫނުތަކާއި", "އިޞްލާޙު", "އިސްލާހު"] {
        assert!(k(w), "{w} should be accepted");
    }
    // A misspelt dotted word is not accepted through a misspelt plain one; the dotted form comes first.
    assert!(!k("ޤާނުނު"));
    assert_eq!(first("ޤާނުނު"), "ޤާނޫނު");
    assert!(!k("ޤާނޫނ") && first("ޤާނޫނ") == "ޤާނޫނު");
    assert!(!k("ފުރުޞަތ") && first("ފުރުޞަތ") == "ފުރުޞަތު");
    // Partly dotted slips are flagged; both the plain and the dotted spelling are offered.
    for (w, want) in [("ޙައްގު", ["ހައްގު", "ޙައްޤު"]), ("ހައްޤު", ["ޙައްޤު", "ހައްގު"]), ("އިސްލާޙު", ["އިސްލާހު", "އިޞްލާޙު"])] {
        assert!(!k(w), "{w} should be flagged");
        let sg: Vec<String> = dv.suggest(&u(w), 3).iter().map(|x| s(x)).collect();
        assert!(want.iter().all(|x| sg.contains(&x.to_string())), "{w}: {sg:?}");
        assert!(!sg.iter().any(|x| x == "ހައްޤު" || x == "ޙައްގު"), "no partly dotted suggestion: {sg:?}");
    }
    // A plain typo of a dotted word gets a correct spelling.
    assert!(!k("ފުރުސަތ") && ["ފުރުސަތު", "ފުރުޞަތު"].contains(&first("ފުރުސަތ").as_str()));
}

#[test]
fn required_thikijehi() {
    let dv = dvspell::shipped();
    let k = |w: &str| dv.known(&u(w));
    let first = |w: &str| s(&dv.suggest(&u(w), 3)[0]);
    // Plain spellings of words the Academy requires dotted: flagged, official form first.
    for (plain, dotted) in [("ރަމަޒާން", "ރަމަޟާން"), ("މުހައްރަމް", "މުޙައްރަމް"), ("އިބްރާހީމް", "އިބްރާޙީމް"), ("ރަމަޒާނުގެ", "ރަމަޟާނުގެ")] {
        assert!(!k(plain), "{plain} should be flagged");
        assert_eq!(first(plain), dotted, "{plain}");
    }
    assert_eq!(spell_issues(&u("ރައީސް އިބްރާހީމް"), dv, &none).len(), 1, "flagged even after a title");
    // The official forms are accepted.
    for w in ["ރަމަޟާން", "މުޙައްރަމް", "އިބްރާޙީމް", "ޞަފަރު"] {
        assert!(k(w), "{w} should be accepted");
    }
    // Never flagged: plain words the Academy writes plain, and plain words that are other words.
    for w in ["ގާނޫނު", "ހައްގު", "ސަފަރު", "އަމަލު", "އަލުން", "އަލަށް", "އަލިކޮށް"] {
        assert!(k(w), "{w} should stay accepted");
    }
}

#[test]
fn dba_rules() {
    use dvspell::dv::Rule;
    let dv = dvspell::shipped();
    let fix = |w: &str| dv.rule_fix(&u(w)).map(|(f, r)| (s(&f), r));
    let first = |w: &str| s(&dv.suggest(&u(w), 3)[0]);
    // Each rule: flagged, correct form first.
    for (w, want, rule) in [
        ("ޤަވާޢިދު", "ގަވާއިދު", Rule::PlainNamed),      // thikijehi rule 9, named example (not in Radheef dotted)
        ("ޤަވާޢިދަށް", "ގަވާއިދަށް", Rule::PlainNamed),  // ... inflected (dative)
        ("އަޞްލު", "އަސްލު", Rule::PlainNamed),
        ("ޛިކުރު", "ޒިކުރު", Rule::AlwaysPlain),          // rule 5
        ("ޟަރޫރީ", "ޒަރޫރީ", Rule::AlwaysPlain),
        ("ހިޔާލު", "ޚިޔާލު", Rule::KeepDhivehiSounds),   // rule 3
        ("ޑިސެމްބަރު", "ޑިސެންބަރު", Rule::MonthName),     // official month names
        ("ނޮވެމްބަރުގެ", "ނޮވެންބަރުގެ", Rule::MonthName),
        ("އަހަރުވެސް", "އަހަރު ވެސް", Rule::ParticleApart), // word division §6(ށ)
        ("ކުރިނަމަވެސް", "ކުރި ނަމަވެސް", Rule::ParticleApart),
        ("ރަމަޒާން", "ރަމަޟާން", Rule::RequiredDots),     // rules 1, 4, 6, 10
        // ޜ is written ޝ (rule 5, DBA 2024), except where the book writes ޒ.
        ("ޑިވިޜަން", "ޑިވިޝަން", Rule::AlwaysPlain),
        ("ޓްރެޜަރީ", "ޓްރެޝަރީ", Rule::AlwaysPlain),
        ("ޓެލެވިޜަން", "ޓެލެވިޒަން", Rule::AlwaysPlain),
        // rule 5, the book's own pairs, as it gives them
        ("މުއައްޛިން", "މުއައްޒިނު", Rule::AlwaysPlain),
        ("ޥަހުމް", "ވަހުމު", Rule::AlwaysPlain),
        ("ޥަޙީދު", "ވަޙީދު", Rule::AlwaysPlain),
        // rule 11: ު, not a sukun, on ޢ / ޣ
        ("މަޢްލޫމާތު", "މަޢުލޫމާތު", Rule::SukunAsUbufili),
        ("އަޣްލަބިއްޔަތު", "އަޣުލަބިއްޔަތު", Rule::SukunAsUbufili),
        // word division §6(ށ), the particles added in 2024
        ("ވާނަމަ", "ވާ ނަމަ", Rule::ParticleApart),
        ("ކަމާއެކު", "ކަމާ އެކު", Rule::ParticleApart),
        ("ބީލަމާއިއެކު", "ބީލަމާއި އެކު", Rule::ParticleApart),
        ("ސަރުކާރުނުވަތަ", "ސަރުކާރު ނުވަތަ", Rule::ParticleApart),
        // word division §5(ށ): each number word apart; ވަނަ stays joined
        ("ދެހާސް", "ދެ ހާސް", Rule::NumberApart),
        ("އެއްހާސް", "އެއް ހާސް", Rule::NumberApart),
        ("ދެހާސްވަނަ", "ދެ ހާސްވަނަ", Rule::NumberApart),
        ("ހަތަރުލައްކަ", "ހަތަރު ލައްކަ", Rule::NumberApart),
        ("ހަތަރުސަތޭކަ", "ހަތަރު ސަތޭކަ", Rule::NumberApart),
        // house number spelling: 200 is ދުއިސައްތަ (also inflected); ދުވިސައްތަ is not in Radheef
        ("ދުވިސައްތަ", "ދުއިސައްތަ", Rule::HouseNumber),
        ("ދުވިސައްތައަށް", "ދުއިސައްތައަށް", Rule::HouseNumber),
        ("ދުވިސައްތަވަނަ", "ދުއިސައްތަވަނަ", Rule::HouseNumber),
        // rule 9: plain where Radheef gives the word plain and the plain spelling is far more common
        ("ޢަދަދު", "އަދަދު", Rule::PlainStandard),
        ("ޢަދަދުތައް", "އަދަދުތައް", Rule::PlainStandard),
        ("ޢަދަދަށް", "އަދަދަށް", Rule::PlainStandard),
        ("ޢާންމު", "އާންމު", Rule::PlainStandard),
        ("ޝަޢުޤުވެރިކަން", "ޝައުގުވެރިކަން", Rule::PlainStandard),
    ] {
        assert_eq!(fix(w), Some((want.to_string(), rule)), "{w}");
        assert!(!dv.known(&u(w)), "{w} should be flagged");
        assert_eq!(first(w), want, "{w}: first suggestion");
    }
    // Not flagged: protected and exception words, Radheef one-word forms, words written plain by default.
    for w in ["ގައުމު", "ހަގީގަތް", "ޚިޔާލު", "ހަބަރު", "ޚަބަރު", "ޑިސެންބަރު", "މެއި", "އެއްވެސް", "ނަމަވެސް", "ގާނޫނު", "ޤާނޫނު", "ހައްގު", "ޙައްޤު", "ނާޡިމް", "ރަމަޟާން", "އިޝޫ",
        // new in 2024: single-word numbers stay whole; Radheef one-word forms; rule 8's two words;
        // އެކު only after the comitative; a sukun headword; ޝ and ޒ spellings as the book writes them
        "ދުއިސައްތަ", "އަށްޑިހަ", "ހާހާ", "ފަސްދޮޅަސް", "ހަތްދިހަ", "ހާސް", "ސަތޭކަ", "އެހެންނަމަވެސް", "އަދިވެސް", "ނުވަތަ", "އެކަމަކު", "ނަމަ",
        "ވަސީލަތް", "ވަޞީލަތް", "ވަޢްޟު", "ޑިވިޝަން", "ޓެލެވިޒަން", "މަޢުލޫމާތު",
        // rule 9 only where the plain spelling is far more common: both spellings in common use stay
        "ޝަރީޢަތް", "ޝަރީއަތް", "ޤާނޫނުތަކާއި", "ފުރުޞަތު", "އަދަދު", "އަދަދުތައް"] {
        assert_eq!(fix(w), None, "{w} should not break a rule");
    }
    // An Arabic name after a title keeps its letters (rule 5 is not applied to it).
    assert!(spell_issues(&u("ޢަދަދު"), dv, &none).len() == 1, "ޢަދަދު flagged in text");
    assert!(spell_issues(&u("ރައީސް ޛާކިރު"), dv, &none).iter().all(|i| dv.rule_fix(&i.word).map(|(_, r)| r) != Some(Rule::AlwaysPlain)));
}

#[test]
fn radheef_wins() {
    use dvspell::thaana::{is_cons, is_mark, skeleton_len};
    let dv = dvspell::shipped();
    let data = dvspell::shipped_data();
    // Every Radheef headword is accepted, as a word and as a paragraph in Word:
    // no Academy rule and no suspect test overrides the dictionary.
    let flagged: Vec<&String> = data.heads.iter().filter(|h| !dv.known(&u(h)) || !spell_issues(&u(h), dv, &none).is_empty()).collect();
    assert!(flagged.is_empty(), "{} Radheef headwords flagged, e.g. {:?}", flagged.len(), &flagged[..flagged.len().min(20)]);
    // Radheef headwords the rules used to flag: dotted ones (rules 5 and 9, both
    // ways), ޜ, numbers Radheef lists, a month spelling Radheef lists.
    for w in [
        "ޤައުމު", "ޙަޤީޤަތް", "މަޤްޞަދު", "ތަޙުޤީޤު", "ހަދީޘް", "އުސްތާޛު", "ވާރިޘު", "ކައުޘަރު", "ނަޞޭޙަތްތެރިވުން", "އިސްތިޢުފާ", "ބަޠަލު",
        "ރަފީގު", "ފައިސަލާ", "ސައުދަ", "އަހުން", "އައްޑިހަ", "ފަސްސަތޭކަ", "ސެޕްޓެމްބަރު",
    ] {
        assert!(dv.known(&u(w)), "{w}: a Radheef headword");
        assert_eq!(dv.rule_fix(&u(w)), None, "{w}: no rule overrides Radheef");
    }
    // ... and with an ending (a suffix chain after a headword), or the ordinal ވަނަ after a number.
    for w in ["ޤައުމަށް", "ޤައުމުގެ", "ހަދީޘްތައް", "އުސްތާޛުގެ", "އައްޑިހަވަނަ", "ފަސްސަތޭކައަށް"] {
        assert_eq!(dv.rule_fix(&u(w)), None, "{w}: no rule overrides Radheef + ending");
        assert!(dv.known(&u(w)), "{w}: a Radheef headword with an ending");
    }
    // The rules still apply to words that are not in Radheef.
    for w in ["ގައުމު", "ހަގީގަތް", "ތަހުގީގު"] {
        assert!(dv.known(&u(w)), "{w}: plain spelling stays correct");
    }
    // (ހިޔާރު is not ހިޔާ + ރު, nor ހަހާސް ހަސް + ާސް: a one-letter chain counts only as a case ending.)
    for w in ["ދުވިސައްތަ", "ޑިސެމްބަރު", "ރަމަޒާން", "ޢަދަދު", "ދެހާސް", "އަހަރުވެސް", "ވާނަމަ", "ހިޔާރު", "ހަހާސް"] {
        assert!(!dv.known(&u(w)) && dv.rule_fix(&u(w)).is_some(), "{w}: not in Radheef, the rule stands");
    }
    // A sample of headword + suffix chain: never flagged by a rule (one headword in 25, every chain).
    let particles = ["ވެސް", "ނަމަ", "ފަދަ", "ޓަކައި", "ފިޔަވައި", "މެނުވީ", "ކަހަލަ", "ނުވަތަ", "އެކަމަކު", "އެކު"].map(u);
    let short: Vec<Vec<u16>> = dvspell::dv::SHORT_ENDINGS.iter().map(|e| u(e)).collect();
    let tails: Vec<Vec<u16>> =
        data.tails.iter().map(|t| u(t)).filter(|t| !particles.iter().any(|p| t.ends_with(p)) && (skeleton_len(t) >= 2 || short.contains(t))).collect();
    let mut bad = Vec::new();
    for h in data.heads.iter().step_by(25) {
        let w = u(h);
        if skeleton_len(&w) < 2 || !is_mark(*w.last().unwrap()) {
            continue;
        }
        for t in &tails {
            // A sign-initial ending replaces a final ު or sukun only (ގައުމު -> ގައުމަށް).
            let l = *w.last().unwrap();
            let form = if is_cons(t[0]) {
                [w.as_slice(), t].concat()
            } else if l == 0x07AA || l == 0x07B0 {
                [&w[..w.len() - 1], t.as_slice()].concat()
            } else {
                continue;
            };
            if let Some((_, r)) = dv.rule_fix(&form) {
                bad.push((s(&form), r));
            }
        }
    }
    assert!(bad.is_empty(), "{} headword + ending forms flagged by a rule, e.g. {:?}", bad.len(), &bad[..bad.len().min(20)]);
}
