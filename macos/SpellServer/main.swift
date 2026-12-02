// Dhivehi spell server: an NSSpellServer that offers the "dv" language to
// every app using the macOS spell checker (NSSpellChecker), backed by the
// Rust engine in ../dvspell-ffi.

import AppKit
import os

/// Request counts only (never text): `log show --predicate 'subsystem == "io.github.alee-ibrahim.dhivehi-speller"'`.
let logger = Logger(subsystem: "io.github.alee-ibrahim.dhivehi-speller", category: "server")

let vendor = "Dhivehi Speller"  // must match NSSpellChecker in Info.plist
let language = "dv"

/// ~/Library/Application Support/Dhivehi Speller/user-words.txt (Learn Spelling).
let userWords: URL = {
    let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
    return base.appendingPathComponent("Dhivehi Speller/user-words.txt")
}()

func utf16(_ s: String) -> [UInt16] { Array(s.utf16) }

func issues(_ s: String) -> [NSRange] {
    let u = utf16(s)
    if u.isEmpty { return [] }
    var out = [UInt32](repeating: 0, count: 512)
    let n = u.withUnsafeBufferPointer { p in dvs_issues(p.baseAddress, p.count, &out, 256) }
    return (0..<min(n, 256)).map { NSRange(location: Int(out[2 * $0]), length: Int(out[2 * $0 + 1])) }
}

func suggestions(_ word: String) -> [String] {
    let u = utf16(word)
    var buf = [UInt16](repeating: 0, count: 4096)
    let n = u.withUnsafeBufferPointer { p in dvs_suggest(p.baseAddress, p.count, &buf, buf.count) }
    if n == 0 { return [] }
    return String(decoding: buf[0..<n], as: UTF16.self).components(separatedBy: "\n")
}

func countWords(_ s: String) -> Int {
    s.split(whereSeparator: { $0.isWhitespace }).count
}

func persist(_ word: String, add: Bool) {
    var words = (try? String(contentsOf: userWords, encoding: .utf8))?.components(separatedBy: "\n").filter { !$0.isEmpty } ?? []
    words.removeAll { $0 == word }
    if add { words.append(word) }
    try? FileManager.default.createDirectory(at: userWords.deletingLastPathComponent(), withIntermediateDirectories: true)
    try? (words.joined(separator: "\n") + "\n").write(to: userWords, atomically: true, encoding: .utf8)
}

final class Delegate: NSObject, NSSpellServerDelegate {
    // Classic API: the first misspelling in `stringToCheck`.
    func spellServer(_ sender: NSSpellServer, findMisspelledWordIn stringToCheck: String, language: String,
                     wordCount: UnsafeMutablePointer<Int>, countOnly: Bool) -> NSRange {
        logger.notice("find lang=\(language, privacy: .public) len=\(stringToCheck.utf16.count)")
        wordCount.pointee = countWords(stringToCheck)
        if countOnly { return NSRange(location: NSNotFound, length: 0) }
        let ns = stringToCheck as NSString
        for r in issues(stringToCheck) {
            let w = ns.substring(with: r)
            if sender.isWord(inUserDictionaries: w, caseSensitive: true) { continue }
            return r
        }
        return NSRange(location: NSNotFound, length: 0)
    }

    func spellServer(_ sender: NSSpellServer, suggestGuessesForWord word: String, inLanguage language: String) -> [String]? {
        logger.notice("suggest lang=\(language, privacy: .public)")
        return suggestions(word)
    }

    // Unified checking (NSTextCheckingResult), used by NSTextView / WebKit.
    func spellServer(_ sender: NSSpellServer, check stringToCheck: String, offset: Int, types checkingTypes: NSTextCheckingTypes,
                     options: [String: Any]? = nil, orthography: NSOrthography?, wordCount: UnsafeMutablePointer<Int>) -> [NSTextCheckingResult]? {
        logger.notice("check len=\(stringToCheck.utf16.count) types=\(checkingTypes)")
        wordCount.pointee = countWords(stringToCheck)
        guard checkingTypes & NSTextCheckingResult.CheckingType.spelling.rawValue != 0 else { return [] }
        let ns = stringToCheck as NSString
        return issues(stringToCheck).compactMap { r in
            if sender.isWord(inUserDictionaries: ns.substring(with: r), caseSensitive: true) { return nil }
            return NSTextCheckingResult.spellCheckingResult(range: NSRange(location: r.location + offset, length: r.length))
        }
    }

    func spellServer(_ sender: NSSpellServer, didLearnWord word: String, inLanguage language: String) {
        utf16(word).withUnsafeBufferPointer { dvs_learn($0.baseAddress, $0.count, true) }
        persist(word, add: true)
    }

    func spellServer(_ sender: NSSpellServer, didForgetWord word: String, inLanguage language: String) {
        utf16(word).withUnsafeBufferPointer { dvs_learn($0.baseAddress, $0.count, false) }
        persist(word, add: false)
    }
}

// Self-test: `DhivehiSpeller --check "<text>"` prints issues and suggestions.
if CommandLine.arguments.count >= 3 && CommandLine.arguments[1] == "--check" {
    dvs_init()
    let text = CommandLine.arguments[2]
    let ns = text as NSString
    for r in issues(text) {
        let w = ns.substring(with: r)
        print("\(r.location)+\(r.length) \(w) -> \(suggestions(w).joined(separator: ", "))")
    }
    exit(0)
}

dvs_init()
let path = Array(userWords.path.utf8)
_ = path.withUnsafeBufferPointer { dvs_load_words($0.baseAddress, $0.count) }

let delegate = Delegate()
let server = NSSpellServer()
server.delegate = delegate
guard server.registerLanguage(language, byVendor: vendor) else {
    FileHandle.standardError.write("Dhivehi Speller: could not register \(language)\n".data(using: .utf8)!)
    exit(1)
}
server.run()
