# macOS spell server (prototype)

A macOS system spell checker for Dhivehi (`dv`): an `NSSpellServer` in Swift
(`SpellServer/main.swift`) over the same Rust engine as the Windows speller,
linked as a static library (`dvspell-ffi/`). Apps that use the macOS spell
checker (TextEdit, Mail, Notes, Safari, Pages and other AppKit/WebKit apps)
can use it. **Word for Mac cannot**: Office for Mac uses only its own proofing
tools and does not use the macOS spell checker.

Status: prototype, not released, ad-hoc signed.

## Build and install (for testing)

Needs the Xcode Command Line Tools and rustup.

```sh
./build.sh      # build/DhivehiSpeller.service (universal arm64 + x86_64)
./install.sh    # copies it to ~/Library/Services; ./install.sh uninstall removes it
```

Then restart the app and pick **Dhivehi** in **Edit > Spelling and Grammar >
Show Spelling and Grammar** (or as the spelling language in **System Settings >
Keyboard > Text Input > Edit**). *Automatic by Language* does not route text
to third-party spell servers.

Self-test without the GUI: `build/DhivehiSpeller.service/Contents/MacOS/DhivehiSpeller --check "<text>"`.

Learned words are kept in `~/Library/Application Support/Dhivehi Speller/user-words.txt`.
The server logs request sizes only, never text:
`log show --predicate 'subsystem == "io.github.alee-ibrahim.dhivehi-speller"'`.
