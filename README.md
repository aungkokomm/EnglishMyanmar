# English ⇄ Myanmar Dictionary

[![Downloads](https://img.shields.io/github/downloads/aungkokomm/EnglishMyanmar/total?label=Downloads&logo=github)](https://github.com/aungkokomm/EnglishMyanmar/releases)

An offline English–Myanmar dictionary for Windows and Android. Type a word in English or in
Myanmar and see its meanings, pronunciation and examples. No internet, no ads,
no account.
<img width="1600" height="900" alt="englishmyanmar" src="https://github.com/user-attachments/assets/b5234892-0053-4ec2-ae4c-b2d48c3b0597" />


## Features

- Looks up in both directions: English headwords and Myanmar words, in one box.
- Meanings with usage patterns, notes and examples, numbered under each part of
  speech as the dictionary numbers them.
- IPA pronunciation for English headwords, and a button that reads the word
  aloud with Windows' own voice.
- Synonyms and opposites, and how common a word is, which orders the English
  results.
- Star words with Ctrl+D, keep recent lookups, and press F1 for the sources.
- Ctrl+Alt+D brings the window up from any app.
- Copy the word (Enter), the whole entry (the copy button), or one meaning
  (right-click).
- Back to the last word with Alt+Left or the mouse's back button.
- Runs from a single `.exe`. Settings live in
  `%APPDATA%\EnglishMyanmarDictionary`.

## Download

Windows 10 or 11, 64-bit. Take `EnglishMyanmar-<version>.exe` from
[Releases](https://github.com/aungkokomm/EnglishMyanmar/releases) and run it.
There is no installer: the file is the app.

Android 8.0+. Take `EnglishMyanmar-<version>.apk` from the same [Releases](https://github.com/aungkokomm/EnglishMyanmar/releases) page and install it. Same dictionary, same search — no internet, no ads, no account.

## Keyboard Shortcuts

English ⇄ Myanmar Dictionary includes convenient keyboard shortcuts to make everyday use faster and easier.

| Shortcut | Action |
|---|---|
| `Ctrl + T` | Toggle Always on Top |
| `Ctrl + +` | Increase Text Size |
| `Ctrl + -` | Decrease Text Size |
| `Ctrl + Alt + D` | Bring Application to Foreground |
| `F1` | Open About |


## Sources 

| Source | What it gives |
|---|---|
| [AKK English-Myanmar Dictionary](https://github.com/aungkokomm/English-Myanmar-Dictionary-) | The main English to Myanmar meanings and usage patterns |
| [MyOrdbok](https://github.com/khensolomon/myordbok) | Myanmar words and their English meanings |
| [English Wiktionary](https://kaikki.org/dictionary/Burmese/) | More English meanings of Myanmar words, with pronunciations |
| SaiDict | More English meanings of Myanmar words, in the mymr-lang-resources list |
| [WordNet 3.0](https://wordnet.princeton.edu) | English definitions with examples, synonyms and opposites |
| CMU Pronouncing Dictionary | US pronunciations of English words, as IPA |
| wordfreq | How common each English word is |
| mymr-lang-resources | The Myanmar word list |

Each source keeps its own licence; the app's About page (F1) lists them in full.

## Building from source

Needs a Rust toolchain and the word data. `data/dictionary.txt` is not in the
repository: `tools/build_data.py` builds it from the sources above, with the
source files in `data/` and `myordbok/` and `pip install wordfreq`.

```
cargo build --release     # target/release/EnglishMyanmar.exe
cargo test
```

Both need `data/dictionary.txt`; the build embeds it, compressed, into the exe.

## Licence

The app is MIT licensed; see [LICENSE](LICENSE). The dictionary data keeps the
licences of its sources, listed in the app's About page (F1).


<p align="center"><sub>MIT licensed · © 2026 Aung Ko Ko · <a href="https://aungkokomm.github.io/">more of my apps</a></sub></p>
