//! dvspell-tool: accuracy report (false positives on clean text, recall and
//! suggestion accuracy on planted typos), parity dumps, and a latency benchmark.
//!
//!   dvspell-tool eval <clean1.txt> [clean2.txt ...] [--json out.json]   (one paragraph per line)
//!   dvspell-tool words <words.txt> <out.jsonl>     known + suggestions per word
//!   dvspell-tool para <paras.txt> <out.jsonl>      issues per paragraph
//!   dvspell-tool bench <text.txt> [...]
//!   dvspell-tool check <text>
use dvspell::eval::{USER_CASES, load_fixture, run_eval};
use dvspell::issues::spell_issues;
use dvspell::thaana::u;
use serde_json::json;
use std::io::Write;
use std::time::Instant;

mod winspell;

fn s(w: &[u16]) -> String {
    String::from_utf16_lossy(w)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let t0 = Instant::now();
    let dv = dvspell::shipped();
    eprintln!("load: {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
    let none = |_: &[u16]| false;
    match cmd {
        "eval" => {
            let files: Vec<&String> = args[2..].iter().take_while(|a| *a != "--json").collect();
            let names: Vec<String> = files.iter().map(|f| std::path::Path::new(f.as_str()).file_stem().unwrap().to_string_lossy().into_owned()).collect();
            let sources: Vec<(&str, Vec<Vec<u16>>)> =
                files.iter().zip(&names).map(|(f, n)| (n.as_str(), load_fixture(&std::fs::read_to_string(f).expect("text file")))).collect();
            for (typo, meant) in USER_CASES {
                let text = u(&format!("ތިޔަ {typo} ވާހަކަ"));
                let f = spell_issues(&text, dv, &none);
                let got: Vec<String> =
                    f.iter().map(|i| format!("{}: {}", s(&i.word), i.suggestions.iter().map(|x| s(x)).collect::<Vec<_>>().join(" / "))).collect();
                println!("{typo} -> {}  [want {meant}]", if got.is_empty() { "(not flagged)".into() } else { got.join("; ") });
            }
            let r = run_eval(&sources, dv, 20261127);
            let pct = |a: usize, b: usize| format!("{:.1}%", 100.0 * a as f64 / b.max(1) as f64);
            println!("\n{} paragraphs, {} words", r.paragraphs, r.words);
            println!("clean text: {} flags = {:.2} per 1,000 words", r.clean_flags.len(), 1000.0 * r.clean_flags.len() as f64 / r.words as f64);
            println!("planted non-word typos: {} (plus {} that made another real word)", r.planted, r.real_word);
            println!("recall {}  top-1 {}  top-3 {}", pct(r.caught, r.planted), pct(r.top1, r.planted), pct(r.top3, r.planted));
            println!("precision on planted text {}", pct(r.caught, r.caught + r.other_flags));
            for (k, b) in &r.by_kind {
                println!("  {:13} planted {:3}  recall {:>6}  top-3 {:>6}  real-word {}", k.name(), b.planted, pct(b.caught, b.planted), pct(b.top3, b.planted), b.real_word);
            }
            println!("speed: {:.3} ms per paragraph", r.ms_per_paragraph);
            if let Some(i) = args.iter().position(|a| a == "--json") {
                let j = json!({
                    "words": r.words, "paragraphs": r.paragraphs, "planted": r.planted, "realWord": r.real_word,
                    "caught": r.caught, "top1": r.top1, "top3": r.top3, "otherFlags": r.other_flags,
                    "cleanFlags": r.clean_flags.iter().map(|(w, sg, src)| json!({"word": w, "suggestions": sg, "source": src})).collect::<Vec<_>>(),
                    "misses": r.misses.iter().map(|(t, tg, k)| json!({"typo": t, "target": tg, "kind": k.name()})).collect::<Vec<_>>(),
                    "byKind": r.by_kind.iter().map(|(k, b)| (k.name().to_string(), json!({"planted": b.planted, "caught": b.caught, "top3": b.top3, "realWord": b.real_word}))).collect::<serde_json::Map<_, _>>(),
                });
                std::fs::write(&args[i + 1], serde_json::to_string_pretty(&j).unwrap()).unwrap();
            }
        }
        "words" => {
            let text = std::fs::read_to_string(&args[2]).unwrap();
            let mut out = std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap());
            for w in text.lines().filter(|l| !l.is_empty()) {
                let w16 = u(w);
                let sg = dv.suggest_scored(&w16, 3);
                let j = json!({"w": w, "k": dv.known(&w16), "s": sg.iter().map(|x| s(&x.word)).collect::<Vec<_>>(), "d": sg.iter().map(|x| x.distance).collect::<Vec<_>>()});
                writeln!(out, "{j}").unwrap();
            }
        }
        "para" => {
            let text = std::fs::read_to_string(&args[2]).unwrap();
            let mut out = std::io::BufWriter::new(std::fs::File::create(&args[3]).unwrap());
            for p in load_fixture(&text) {
                let f = spell_issues(&p, dv, &none);
                let j: Vec<_> = f.iter().map(|i| json!([i.start, s(&i.word), i.suggestions.iter().map(|x| s(x)).collect::<Vec<_>>()])).collect();
                writeln!(out, "{}", serde_json::Value::Array(j)).unwrap();
            }
        }
        "bench" => {
            let mut words: Vec<Vec<u16>> = Vec::new();
            for f in &args[2..] {
                for p in load_fixture(&std::fs::read_to_string(f).unwrap()) {
                    for t in p.split(|&c| dvspell::issues::js_space(c)) {
                        if !t.is_empty() {
                            words.push(t.to_vec());
                        }
                    }
                }
            }
            let e = dvspell::Engine::new();
            for pass in ["cold", "warm"] {
                let t = Instant::now();
                let mut flagged = 0;
                for w in &words {
                    if e.answer(&format!("0 {}", s(w))).as_deref() != Some("*") {
                        flagged += 1;
                    }
                }
                let el = t.elapsed().as_secs_f64();
                println!("{pass}: {} tokens in {:.1} ms = {:.2} us/token ({} flagged)", words.len(), el * 1000.0, el * 1e6 / words.len() as f64, flagged);
            }
        }
        "check" => {
            let text = u(&args[2..].join(" "));
            for i in spell_issues(&text, dv, &none) {
                let rule = dv.rule_fix(&i.word).map(|(_, r)| r.id()).unwrap_or("dictionary");
                println!("{} @{} [{rule}]: {}", s(&i.word), i.start, i.suggestions.iter().map(|x| s(x)).collect::<Vec<_>>().join(" / "));
            }
        }
        "rules" => {
            // Which rule (if any) flags each word of a file: `rules <words.txt>` -> counts per rule.
            let text = std::fs::read_to_string(&args[2]).unwrap();
            for p in load_fixture(&text) {
                for i in spell_issues(&p, dv, &none) {
                    let r = dv.rule_fix(&i.word).map(|(_, r)| r.id()).unwrap_or("dictionary");
                    println!("{r}\t{}\t{}", s(&i.word), i.suggestions.first().map(|x| s(x)).unwrap_or_default());
                }
            }
        }
        "dll" => dll_test(&args[2]),
        // Through the Windows Spell Checking API (what apps use): `winspell [text]`.
        "winspell" => winspell::run(&args[2..].join(" ")),
        // Our provider DLL directly, no registration: `winspell-direct <dll> [text]`.
        "winspell-direct" => winspell::direct(&args[2], &args[3..].join(" ")),
        _ => eprintln!("usage: dvspell-tool eval|words|para|bench|check ..."),
    }
}

// ---------------------------------------------------------------- dll-test
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(p: *const u16) -> *mut std::ffi::c_void;
    fn GetProcAddress(h: *mut std::ffi::c_void, n: *const u8) -> *mut std::ffi::c_void;
}
#[repr(C)]
struct Wsib { pwsz: *const u16, prglex: *const usize, cch: usize, clex: usize, sstate: u32, ich_start: u32, cch_use: usize }
#[repr(C)]
#[derive(Clone, Copy)]
struct Sugg { pwsz: *mut u16, ich: u32, cch: u32, rating: u32 }
#[repr(C)]
struct Wsrb { pwsz: *mut u16, prgsugg: *mut Sugg, ich_error: u32, cch_error: u32, ich_process: u32, cch_process: u32, sstat: u32, csz: u32, csz_alloc: u32, cch_mac: u32, cch_alloc: u32 }
#[repr(C)]
struct LexIn { p: *const u16, create: i32, lxt: u32, lid: u16 }
#[repr(C)]
struct LexOut { copy: *mut u16, lex: usize, cch: u32, ver: u32, ro: i32, lid: u16 }

/// Drive the DLL the way StyleCop's SpellChecker.cs does, then with bad input.
fn dll_test(path: &str) {
    type Init = unsafe extern "system" fn(*mut usize, *const u32) -> u32;
    type Open = unsafe extern "system" fn(usize, *const LexIn, *mut LexOut) -> u32;
    type Check = unsafe extern "system" fn(usize, u32, *const Wsib, *mut Wsrb) -> u32;
    let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let h = unsafe { LoadLibraryW(w.as_ptr()) };
    assert!(!h.is_null(), "LoadLibrary failed");
    let f = |n: &str| { let c = format!("{n}\0"); let p = unsafe { GetProcAddress(h, c.as_ptr()) }; assert!(!p.is_null(), "{n} missing"); p };
    let init: Init = unsafe { std::mem::transmute(f("SpellerInit")) };
    let open: Open = unsafe { std::mem::transmute(f("SpellerOpenLex")) };
    let check: Check = unsafe { std::mem::transmute(f("SpellerCheck")) };
    let mut id = 0usize;
    let api = 0x0300_0000u32;
    assert_eq!(unsafe { init(&mut id, &api) }, 0);
    let lexp: Vec<u16> = r"C:\nonexistent\dv-MV.lex".encode_utf16().chain([0]).collect();
    let lin = LexIn { p: lexp.as_ptr(), create: 0, lxt: 4, lid: 0x465 };
    let mut cbuf = [0u16; 128];
    let mut lout = LexOut { copy: cbuf.as_mut_ptr(), lex: 0, cch: 128, ver: 0, ro: 0, lid: 0 };
    assert_eq!(unsafe { open(id, &lin, &mut lout) }, 0);
    println!("OpenLex: lex={:#x} lid={:#x} copyright=\"{}\"", lout.lex, lout.lid, String::from_utf16_lossy(&cbuf[..lout.cch as usize]));
    let lexes = [lout.lex];
    let verify = |text: &str, cmd: u32| -> (u32, u32, u32, Vec<String>) {
        let t: Vec<u16> = text.encode_utf16().collect();
        let sib = Wsib { pwsz: t.as_ptr(), prglex: lexes.as_ptr(), cch: t.len(), clex: 1, sstate: 2, ich_start: 0, cch_use: t.len() };
        let mut buf = [0u16; 256];
        let mut sg = [Sugg { pwsz: std::ptr::null_mut(), ich: 0, cch: 0, rating: 0 }; 8];
        let mut srb = Wsrb { pwsz: buf.as_mut_ptr(), prgsugg: sg.as_mut_ptr(), ich_error: 0, cch_error: 0, ich_process: 0, cch_process: 0, sstat: 99, csz: 0, csz_alloc: 8, cch_mac: 0, cch_alloc: 256 };
        let r = unsafe { check(id, cmd, &sib, &mut srb) };
        assert_eq!(r, 0);
        let s = (0..srb.csz as usize).map(|i| String::from_utf16_lossy(&buf[sg[i].ich as usize..(sg[i].ich + sg[i].cch) as usize])).collect();
        (srb.sstat, srb.ich_error, srb.cch_error, s)
    };
    let t = std::time::Instant::now();
    println!("verify clean: {:?}", verify("ދިވެހިރާއްޖޭގެ ރައްޔިތުންގެ މަޖިލީހުގެ ޖަލްސާ، 2026 ވަނަ އަހަރު.", 2));
    println!("verify typo:  {:?}", verify("ތިޔަ މިކސން ވާހަކަ", 2));
    for (typo, _) in dvspell::eval::USER_CASES {
        println!("suggest {typo}: {:?}", verify(typo, 3));
    }
    println!("suggest with ?: {:?}", verify("މިކސން؟", 3));
    println!("{:.2} ms incl. engine load", t.elapsed().as_secs_f64() * 1000.0);
    // Bad input: must not crash, must answer.
    let r1 = unsafe { check(id, 2, std::ptr::null(), std::ptr::null_mut()) };
    let t: Vec<u16> = "ދިވެހި".encode_utf16().collect();
    let sib = Wsib { pwsz: t.as_ptr(), prglex: std::ptr::null(), cch: t.len(), clex: 0, sstate: 0, ich_start: 1000, cch_use: usize::MAX };
    let mut srb = Wsrb { pwsz: std::ptr::null_mut(), prgsugg: std::ptr::null_mut(), ich_error: 0, cch_error: 0, ich_process: 0, cch_process: 0, sstat: 99, csz: 0, csz_alloc: 0, cch_mac: 0, cch_alloc: 0 };
    let r2 = unsafe { check(id, 3, &sib, &mut srb) };
    let r3 = unsafe { check(0xdead, 77, &sib, &mut srb) };
    let r4 = unsafe { init(std::ptr::null_mut(), std::ptr::null()) };
    println!("bad input: null={r1:#x} out-of-range={r2:#x} bad-id/cmd={r3:#x} init(null)={r4:#x} -> survived");
}
