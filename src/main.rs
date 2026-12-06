#![windows_subsystem = "windows"]

//! English ⇄ Myanmar: type Myanmar or English, see the words and their meanings.

mod speech;
mod store;
mod words;

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETCUEBANNER, EM_SETSEL, LIM_SMALL, LoadIconMetric, ODS_SELECTED, SetScrollInfo, SetScrollPos,
    WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, SetWindowSubclass, ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP,
    NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use store::{Settings, Store, FAVOURITES, RECENT, TEXT_SIZES};
use words::{Entry, Group, Kind};

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

const WHITE: COLORREF = rgb(255, 255, 255);
/// Patterns, notes, examples and synonyms: quieter than the meanings.
const SECONDARY: COLORREF = rgb(95, 94, 90);
const TEXT: COLORREF = rgb(31, 31, 31);
const MUTED: COLORREF = rgb(136, 135, 128);
const LINE: COLORREF = rgb(229, 229, 229);
const BOX: COLORREF = rgb(196, 196, 196);
const SEL_BG: COLORREF = rgb(230, 241, 251);
const SEL_TEXT: COLORREF = rgb(12, 68, 124);
const WARN_BG: COLORREF = rgb(250, 238, 218);
const WARN_TEXT: COLORREF = rgb(133, 79, 11);
const STAR: COLORREF = rgb(186, 117, 23);

const ICON_SEARCH: &str = "\u{E721}";
const ICON_COPY: &str = "\u{E8C8}";
const ICON_STAR: &str = "\u{E734}";
const ICON_STARRED: &str = "\u{E735}";
const ICON_PIN: &str = "\u{E718}";
const ICON_SPEAK: &str = "\u{E767}";

/// The heading over the written senses: AKK's meanings with English definitions and examples.
const WRITTEN: &str = "Definitions";

const CLASS: &str = "EnglishMyanmarDictionary";
const DETAIL_CLASS: &str = "EnglishMyanmarDictionaryDetail";
/// The name was English Myanmar Dictionary until 1.7.0; CLASS, the mutex and the
/// %APPDATA% folder keep it, so an older copy still finds and hands over to a newer one.
const TITLE: &str = "English \u{21C4} Myanmar";
/// Where the app is published, linked at the end of the About.
const HOME: &str = "https://github.com/aungkokomm/EnglishMyanmar";
const WM_APP_FOCUS: u32 = WM_APP + 1;
/// Sent by a second copy of the app: show yourself instead.
const WM_APP_SHOW: u32 = WM_APP + 2;
/// The tray icon's messages.
const WM_APP_TRAY: u32 = WM_APP + 3;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const HOTKEY: i32 = 1;
const HOTKEY_NAME: &str = "Ctrl+Alt+D";
const IDM_ON_TOP: usize = 0x10;
const IDM_LARGER: usize = 0x20;
const IDM_SMALLER: usize = 0x30;
const IDM_DATA: usize = 0x40;
const IDM_ABOUT: usize = 0x50;
const TRAY_SHOW: i32 = 1;
/// The detail pane's right-click menu.
const COPY_MEANING: i32 = 1;
const COPY_ALL: i32 = 2;
const COPY_WORD: i32 = 3;
const TRAY_EXIT: i32 = 2;
const MK_CONTROL_KEY: usize = 0x0008;
const MAX_RECENT: usize = 20;
const MAX_BACK: usize = 100;
/// The mouse's back button, in WM_APPCOMMAND.
const APPCOMMAND_BROWSER_BACKWARD: u32 = 1;
const HINT: &str = "Enter copies  \u{00B7}  Ctrl+D stars  \u{00B7}  F1 about";
/// Bumped when the window layout changes, so a size saved for the old one isn't
/// restored: 2 is the list and the definition side by side.
const LAYOUT: u32 = 2;

/// The About's sources: name, what it gives, its credit, and its page.
const SOURCES: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "AKK English-Myanmar Dictionary",
        "The main English to Myanmar meanings and usage patterns.",
        "MIT licence. Copyright (c) 2024 AKK Dictionary Team.",
        Some("https://github.com/aungkokomm/English-Myanmar-Dictionary-"),
    ),
    (
        WRITTEN,
        "AKK's meanings written out as senses, each with an English definition and an example in English and Myanmar, from the AKK dictionary's new work.",
        "",
        None,
    ),
    (
        "MyOrdbok",
        "Myanmar words and their English meanings.",
        "By khensolomon. MIT licence. Copyright (c) 2018.",
        Some("https://github.com/khensolomon/myordbok"),
    ),
    (
        "mymr-lang-resources",
        "The Myanmar word list, migrated from my-l10n.",
        "Freely reusable language resources for Myanmar.",
        None,
    ),
    (
        "Wiktionary",
        "More English meanings of Myanmar words, with their pronunciations, from English Wiktionary's Burmese entries as extracted by kaikki.org.",
        "By Wiktionary's contributors. Creative Commons Attribution-ShareAlike licence (CC BY-SA 4.0).",
        Some("https://kaikki.org/dictionary/Burmese/"),
    ),
    (
        "SaiDict",
        "More English meanings of Myanmar words, from the SaiDict Myanmar to English list in mymr-lang-resources, converted from Zawgyi with Rabbit.",
        "Rabbit converter by Rabbit-Converter, WTFPL.",
        Some("https://github.com/Rabbit-Converter/Rabbit"),
    ),
    (
        "WordNet 3.0",
        "English definitions with examples, synonyms and opposites.",
        "WordNet 3.0 Copyright 2006 by Princeton University. All rights reserved.",
        Some("https://wordnet.princeton.edu"),
    ),
    (
        "wordfreq",
        "How common each English word is, which also orders the English search results.",
        "By Robyn Speer. Apache licence; its word data Creative Commons Attribution-ShareAlike licence (CC BY-SA 4.0).",
        Some("https://github.com/rspeer/wordfreq"),
    ),
    (
        "The CMU Pronouncing Dictionary",
        "US pronunciations of English words, shown in IPA.",
        "Copyright (C) 1993-2015 Carnegie Mellon University. All rights reserved.",
        Some("https://github.com/cmusphinx/cmudict"),
    ),
];

/// The CMU Pronouncing Dictionary's licence asks for this in the documentation of every copy.
const CMUDICT_LICENCE: &[&str] = &[
    "Copyright (C) 1993-2015 Carnegie Mellon University. All rights reserved.",
    "Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:",
    "1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer. The contents of this file are deemed to be source code.",
    "2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.",
    "This work was supported in part by funding from the Defense Advanced Research Projects Agency, the Office of Naval Research and the National Science Foundation of the United States of America, and by member companies of the Carnegie Mellon Sphinx Speech Consortium. We acknowledge the contributions of many volunteers to the expansion and improvement of this dictionary.",
    "THIS SOFTWARE IS PROVIDED BY CARNEGIE MELLON UNIVERSITY ``AS IS'' AND ANY EXPRESSED OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL CARNEGIE MELLON UNIVERSITY NOR ITS EMPLOYEES BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.",
];

const MIT_LICENCE: &[&str] = &[
    "Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:",
    "The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.",
    "THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.",
];

/// WordNet's licence asks for this to appear on every copy, documentation included.
const WORDNET_LICENCE: &[&str] = &[
    "This software and database is being provided to you, the LICENSEE, by Princeton University under the following license. By obtaining, using and/or copying this software and database, you agree that you have read, understood, and will comply with these terms and conditions.:",
    "Permission to use, copy, modify and distribute this software and database and its documentation for any purpose and without fee or royalty is hereby granted, provided that you agree to comply with the following copyright notice and statements, including the disclaimer, and that the same appear on ALL copies of the software, database and documentation, including modifications that you make for internal use or for distribution.",
    "WordNet 3.0 Copyright 2006 by Princeton University. All rights reserved.",
    "THIS SOFTWARE AND DATABASE IS PROVIDED \"AS IS\" AND PRINCETON UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES, EXPRESS OR IMPLIED. BY WAY OF EXAMPLE, BUT NOT LIMITATION, PRINCETON UNIVERSITY MAKES NO REPRESENTATIONS OR WARRANTIES OF MERCHANTABILITY OR FITNESS FOR ANY PARTICULAR PURPOSE OR THAT THE USE OF THE LICENSED SOFTWARE, DATABASE OR DOCUMENTATION WILL NOT INFRINGE ANY THIRD PARTY PATENTS, COPYRIGHTS, TRADEMARKS OR OTHER RIGHTS.",
    "The name of Princeton University or Princeton may not be used in advertising or publicity pertaining to distribution of the software and/or database. Title to copyright in this software, database and any associated documentation shall at all times remain with Princeton University and LICENSEE agrees to preserve same.",
];

/// Whether the tray icon is up; without it, minimizing goes to the taskbar.
static TRAY: AtomicBool = AtomicBool::new(false);
/// Explorer sends this after it restarts, when tray icons must be added again.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// The user's lists that the home view shows and can clear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Saved {
    Favourites,
    Recent,
}

enum Row {
    /// A heading; one over a saved list has a Clear button.
    Header(String, Option<Saved>),
    Banner(&'static str),
    Hint(&'static str),
    Word { entry: usize, marks: Vec<(usize, usize)> },
}

/// What clicking something in the detail pane does.
enum Action {
    /// Look up this meaning or synonym, as written in the dictionary.
    Search(String),
    /// Open a web page.
    Open(&'static str),
}

/// Something clickable in the detail pane.
struct Span {
    /// Where it is drawn, before scrolling; a long one wraps onto more than one line.
    rects: Vec<RECT>,
    action: Action,
}

/// The status bar's left side: a label, then a word in the Myanmar font.
struct Status {
    text: String,
    word: Option<String>,
}

fn say(text: impl Into<String>) -> Status {
    Status { text: text.into(), word: None }
}

fn say_word(text: &str, word: &str) -> Status {
    Status { text: text.into(), word: Some(word.into()) }
}

struct Fonts {
    edit: HFONT,
    /// Myanmar words in the list.
    word: HFONT,
    /// English headwords in the list.
    eng: HFONT,
    /// Notes in brackets among English meanings.
    note: HFONT,
    /// Notes in brackets among Myanmar meanings.
    note_mm: HFONT,
    title: HFONT,
    title_en: HFONT,
    body: HFONT,
    body_mm: HFONT,
    /// Usage patterns and examples, in italics.
    label: HFONT,
    ui: HFONT,
    small: HFONT,
    /// Parts of speech and sense numbers in the detail pane.
    caption: HFONT,
    icon: HFONT,
    icon_small: HFONT,
    status: HFONT,
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in [
            self.edit, self.word, self.eng, self.note, self.note_mm, self.title, self.title_en, self.body,
            self.body_mm, self.label, self.ui, self.small, self.caption, self.icon, self.icon_small, self.status,
        ] {
            unsafe { DeleteObject(f) };
        }
    }
}

/// Font heights the layout depends on, in pixels.
struct Metrics {
    edit_h: i32,
    word_h: i32,
    word_ascent: i32,
    word_descent: i32,
    title_h: i32,
    title_en_h: i32,
    body_h: i32,
    body_mm_h: i32,
    label_h: i32,
    status_h: i32,
    status_ascent: i32,
}

struct App {
    main: HWND,
    edit: HWND,
    list: HWND,
    /// The detail pane: its own window, so it can scroll.
    detail: HWND,
    detail_scroll: i32,
    detail_height: i32,
    /// The detail pane shows the About instead of a word.
    about: bool,
    /// The detail pane's clickable things, as last drawn.
    spans: RefCell<Vec<Span>>,
    /// Where each sense was last drawn, before scrolling: top, bottom and its index in the
    /// entry's senses, for the right-click menu's "Copy this meaning".
    sense_rows: RefCell<Vec<(i32, i32, usize)>>,
    /// The span under the pointer, underlined.
    hover: Option<usize>,
    /// Where each look-up from the detail pane came from: the search and the
    /// entry that was selected, newest last, for Back.
    back: Vec<(String, Option<usize>)>,
    dpi: u32,
    /// In percent; the words, meanings and row icons follow it.
    text_size: i32,
    on_top: bool,
    myanmar_face: &'static str,
    icon_face: &'static str,
    fonts: Fonts,
    m: Metrics,
    store: Store,
    entries: Vec<Entry>,
    /// Entry index by word, the form the saved lists use.
    by_word: HashMap<&'static str, usize>,
    /// Words, newest first.
    favourites: Vec<String>,
    /// Words, newest first.
    recent: Vec<String>,
    query: String,
    rows: Vec<Row>,
    /// The selected row, mirrored from the list for the detail pane.
    selected: i32,
    status: Status,
    /// Windows' voice, made the first time a word is read aloud.
    voice: Option<speech::Voice>,
}

struct Layout {
    search: RECT,
    edit: RECT,
    list: RECT,
    detail: RECT,
    status: RECT,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state. Never send messages to our own windows inside `f`:
/// they come straight back into the window procedures.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn scale(v: i32, dpi: u32) -> i32 {
    v * dpi as i32 / 96
}

fn loword(v: usize) -> usize {
    v & 0xFFFF
}

fn hiword(v: usize) -> usize {
    (v >> 16) & 0xFFFF
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), if n == 1 { one } else { many })
}

unsafe fn font_installed(face: &str) -> bool {
    unsafe extern "system" fn found(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, flag: LPARAM) -> i32 {
        unsafe { *(flag as *mut bool) = true };
        0
    }
    let mut lf: LOGFONTW = zeroed();
    lf.lfCharSet = DEFAULT_CHARSET;
    for (d, s) in lf.lfFaceName.iter_mut().zip(face.encode_utf16()) {
        *d = s;
    }
    let mut ok = false;
    let hdc = GetDC(null_mut());
    EnumFontFamiliesExW(hdc, &lf, Some(found), &mut ok as *mut bool as LPARAM, 0);
    ReleaseDC(null_mut(), hdc);
    ok
}

unsafe fn font(face: &str, px: i32) -> HFONT {
    styled(face, px, 400, false)
}

unsafe fn styled(face: &str, px: i32, weight: i32, italic: bool) -> HFONT {
    let mut lf: LOGFONTW = zeroed();
    lf.lfHeight = -px;
    lf.lfWeight = weight;
    lf.lfItalic = italic as u8;
    lf.lfCharSet = DEFAULT_CHARSET;
    lf.lfQuality = CLEARTYPE_QUALITY;
    for (d, s) in lf.lfFaceName.iter_mut().take(31).zip(face.encode_utf16()) {
        *d = s;
    }
    CreateFontIndirectW(&lf)
}

unsafe fn metrics_of(hdc: HDC, f: HFONT) -> TEXTMETRICW {
    let old = SelectObject(hdc, f);
    let mut tm: TEXTMETRICW = zeroed();
    GetTextMetricsW(hdc, &mut tm);
    SelectObject(hdc, old);
    tm
}

unsafe fn extent(hdc: HDC, s: &[u16]) -> i32 {
    let mut size: SIZE = zeroed();
    GetTextExtentPoint32W(hdc, s.as_ptr(), s.len() as i32, &mut size);
    size.cx
}

unsafe fn fill(hdc: HDC, r: &RECT, color: COLORREF) {
    let b = CreateSolidBrush(color);
    FillRect(hdc, r, b);
    DeleteObject(b);
}

unsafe fn round_rect(hdc: HDC, r: &RECT, radius: i32, border: COLORREF, inside: COLORREF) {
    let pen = CreatePen(PS_SOLID, 1, border);
    let brush = CreateSolidBrush(inside);
    let old_pen = SelectObject(hdc, pen);
    let old_brush = SelectObject(hdc, brush);
    RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    DeleteObject(pen);
    DeleteObject(brush);
}

unsafe fn draw_text(hdc: HDC, s: &str, mut r: RECT, format: u32) {
    let s = utf16(s);
    DrawTextW(hdc, s.as_ptr(), s.len() as i32, &mut r, format | DT_SINGLELINE | DT_NOPREFIX);
}

const SPACE: u16 = b' ' as u16;

/// Where a word too long for a line may break: before a Myanmar syllable (a letter
/// not stacked under the one before and not closed by asat), or between other letters.
fn can_break_inside(s: &[u16], p: usize) -> bool {
    let c = s[p] as u32;
    if matches!(c, 0x1000..=0x102A | 0x103F..=0x1049 | 0x104C..=0x104F) {
        let closed = s[p + 1..].iter().take_while(|&&m| words::is_mark(m as u32)).any(|&m| m == 0x103A);
        s[p - 1] != 0x1039 && !closed
    } else {
        !(0x1000..=0x109F).contains(&c) && !(0xDC00..=0xDFFF).contains(&c)
    }
}

/// Lines of `s` no wider than `width` in the selected font, as UTF-16 ranges.
/// They break at spaces, else inside a word only where `can_break_inside` allows:
/// DrawText's own wrapping cuts Myanmar syllables, ကောင်း into ကော and င်း.
unsafe fn wrap(hdc: HDC, s: &[u16], width: i32) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0;
    loop {
        while start < s.len() && s[start] == SPACE {
            start += 1;
        }
        if start == s.len() {
            return lines;
        }
        let rest = &s[start..];
        let (mut fit, mut size) = (0, zeroed::<SIZE>());
        GetTextExtentExPointW(hdc, rest.as_ptr(), rest.len() as i32, width.max(1), &mut fit, null_mut(), &mut size);
        let fit = fit.max(0) as usize;
        let end = if fit >= rest.len() {
            s.len()
        } else {
            // A line ending before `p` holds start..p.
            let ends = start + 1..=start + fit;
            ends.clone().rev().find(|&p| s[p] == SPACE).or_else(|| ends.rev().find(|&p| can_break_inside(s, p))).unwrap_or_else(|| {
                // Not even one syllable fits: take one anyway.
                let mut p = start + 1;
                while p < s.len() && !(s[p] == SPACE || can_break_inside(s, p)) {
                    p += 1;
                }
                p
            })
        };
        lines.push((start, end));
        start = end;
    }
}

/// Text wrapped by `wrap` between `x` and `right`, drawn from `y`; returns its height.
unsafe fn paragraph(hdc: HDC, s: &str, x: i32, y: i32, right: i32) -> i32 {
    let s = utf16(s);
    let mut tm: TEXTMETRICW = zeroed();
    GetTextMetricsW(hdc, &mut tm);
    let lines = wrap(hdc, &s, right - x);
    for (i, &(a, b)) in lines.iter().enumerate() {
        TextOutW(hdc, x, y + i as i32 * tm.tmHeight, s[a..].as_ptr(), (b - a) as i32);
    }
    lines.len() as i32 * tm.tmHeight
}

/// A note such as "(ချီးကျူးစကား)": one bracket from the start to the end.
/// "(colloquial) inner parts (of clock, radio, etc.)" is a meaning with notes in it.
fn is_note(item: &str) -> bool {
    let mut depth = 0;
    for (n, c) in item.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && n + 1 < item.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    item.starts_with('(') && item.ends_with(')')
}

/// How common an English word is, from wordfreq's Zipf frequency times ten.
fn how_common(common: u8) -> &'static str {
    match common {
        40.. => "very common",
        30..=39 => "common",
        20..=29 => "less common",
        _ => "rare",
    }
}

/// The source a sense is labelled with, shown above it; empty for the main source,
/// whose label is a usage pattern.
fn source(sense: &words::Sense) -> &'static str {
    if sense.written.is_some() {
        WRITTEN
    } else if matches!(sense.label, "WordNet" | "Wiktionary" | "SaiDict") {
        sense.label
    } else {
        ""
    }
}

/// The caption over a run of senses: their source and part of speech.
fn group_name(from: &str, pos: &str) -> String {
    match (from, pos) {
        ("", pos) => pos.to_string(),
        (from, "") => from.to_string(),
        (from, pos) => format!("{from}  \u{00B7}  {pos}"),
    }
}

/// A sense's usage pattern and labels, which share its first line: "at sth  ·  informal".
fn sense_pattern(sense: &words::Sense) -> String {
    match &sense.written {
        Some(w) => [sense.label, w.labels].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  \u{00B7}  "),
        None if source(sense).is_empty() => sense.label.to_string(),
        None => String::new(),
    }
}

/// A sense as plain text, a line for each thing the detail pane shows of it: its pattern,
/// meanings, notes, definition and examples.
fn sense_lines(sense: &words::Sense, english: bool) -> Vec<String> {
    let comma = if english { "\u{104A} " } else { ", " };
    let (notes, meanings): (Vec<&str>, Vec<&str>) = sense.items.iter().partition(|i| is_note(i));
    let mut lines = vec![sense_pattern(sense), meanings.join(if source(sense) == "WordNet" { "; " } else { comma }), notes.join(comma)];
    match &sense.written {
        Some(w) => lines.extend([w.definition, sense.examples.first().copied().unwrap_or(""), w.example_mm].map(String::from)),
        None => lines.extend(sense.examples.iter().map(|s| s.to_string())),
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// An entry as plain text for the clipboard, laid out as the detail pane shows it: the word and
/// its pronunciation, its word forms, its senses numbered under each part of speech, then its
/// opposites and synonyms.
fn entry_text(word: &str, english: bool, d: &words::Details) -> String {
    let comma = if english { "\u{104A} " } else { ", " };
    let mut out = vec![if d.pron.is_empty() { word.to_string() } else { format!("{word}  {}", d.pron) }];
    for form in &d.forms {
        out.push(String::new());
        if !form.pos.is_empty() {
            out.push(form.pos.to_string());
        }
        out.push(format!("{} of {}", form.kind, form.headword));
        if !form.items.is_empty() {
            out.push(form.items.join(comma));
        }
    }
    let mut group = None;
    let (mut number, mut numbered) = (0, false);
    for (k, sense) in d.senses.iter().enumerate() {
        let from = source(sense);
        if group != Some((from, sense.pos)) {
            let same = |s: &&words::Sense| (source(s), s.pos) == (from, sense.pos);
            numbered = d.senses[k..].iter().take_while(same).count() > 1;
            out.push(String::new());
            let name = group_name(from, sense.pos);
            if !name.is_empty() {
                out.push(name);
            }
            group = Some((from, sense.pos));
            number = 0;
        }
        number += 1;
        for (n, line) in sense_lines(sense, english).into_iter().enumerate() {
            out.push(match (numbered, n) {
                (true, 0) => format!("{number}. {line}"),
                (true, _) => format!("   {line}"),
                (false, _) => line,
            });
        }
    }
    for (name, groups) in [("Opposites", &d.antonyms), ("Synonyms", &d.synonyms)] {
        if !groups.is_empty() {
            out.push(String::new());
            out.push(name.to_string());
            out.extend(groups.iter().map(|(pos, words)| format!("{pos}: {}", words.join(", "))));
        }
    }
    out.join("\r\n")
}

/// Shaped text on a baseline, clipped to `clip`.
unsafe fn text_at(hdc: HDC, x: i32, baseline: i32, s: &[u16], clip: &RECT) {
    SetTextAlign(hdc, TA_BASELINE | TA_LEFT);
    ExtTextOutW(hdc, x, baseline, ETO_CLIPPED, clip, s.as_ptr(), s.len() as u32, null());
    SetTextAlign(hdc, TA_TOP | TA_LEFT);
}

impl App {
    fn s(&self, v: i32) -> i32 {
        scale(v, self.dpi)
    }

    /// Scaled for the screen and the chosen text size.
    fn z(&self, v: i32) -> i32 {
        self.s(v) * self.text_size / 100
    }

    unsafe fn make_fonts(dpi: u32, text_size: i32, myanmar: &str, icons: &str) -> (Fonts, Metrics) {
        let s = |v| scale(v, dpi);
        let z = |v| scale(v, dpi) * text_size / 100;
        let fonts = Fonts {
            edit: font(myanmar, z(20)),
            word: font(myanmar, z(19)),
            eng: font("Segoe UI", z(16)),
            note: font("Segoe UI", z(13)),
            note_mm: font(myanmar, z(13)),
            title: font(myanmar, z(26)),
            title_en: styled("Segoe UI", z(24), 600, false),
            body: font("Segoe UI", z(15)),
            body_mm: font(myanmar, z(15)),
            label: styled("Segoe UI", z(14), 400, true),
            ui: font("Segoe UI", s(13)),
            small: font("Segoe UI", s(12)),
            caption: font("Segoe UI", z(12)),
            icon: font(icons, z(15)),
            icon_small: font(icons, s(12)),
            status: font(myanmar, s(13)),
        };
        let hdc = GetDC(null_mut());
        let edit = metrics_of(hdc, fonts.edit);
        let word = metrics_of(hdc, fonts.word);
        let title = metrics_of(hdc, fonts.title);
        let title_en = metrics_of(hdc, fonts.title_en);
        let body = metrics_of(hdc, fonts.body);
        let body_mm = metrics_of(hdc, fonts.body_mm);
        let label = metrics_of(hdc, fonts.label);
        let status = metrics_of(hdc, fonts.status);
        ReleaseDC(null_mut(), hdc);
        let m = Metrics {
            edit_h: edit.tmHeight,
            word_h: word.tmHeight,
            word_ascent: word.tmAscent,
            word_descent: word.tmDescent,
            title_h: title.tmHeight,
            title_en_h: title_en.tmHeight,
            body_h: body.tmHeight,
            body_mm_h: body_mm.tmHeight,
            label_h: label.tmHeight,
            status_h: status.tmHeight,
            status_ascent: status.tmAscent,
        };
        (fonts, m)
    }

    unsafe fn refont(&mut self) {
        let (fonts, m) = App::make_fonts(self.dpi, self.text_size, self.myanmar_face, self.icon_face);
        self.fonts = fonts;
        self.m = m;
    }

    fn row_height(&self) -> i32 {
        self.m.word_h + self.s(2)
    }

    unsafe fn layout(&self) -> Layout {
        let mut c: RECT = zeroed();
        GetClientRect(self.main, &mut c);
        let pad = self.s(12);
        let box_h = self.m.edit_h + self.s(12);
        let search = rect(pad, pad, c.right - pad, pad + box_h);
        let edit_top = search.top + (box_h - self.m.edit_h) / 2;
        let edit = rect(search.left + self.z(38), edit_top, search.right - self.s(10), edit_top + self.m.edit_h);
        let status_h = self.s(30).max(self.m.status_h + self.s(4));
        let status = rect(0, c.bottom - status_h, c.right, c.bottom);
        // The panes sit below a line, with a line between them, which `paint` draws.
        let top = search.bottom + self.s(12) + 1;
        let (list, detail) = if self.side_by_side(c.right) {
            // The definition gets the window's full height.
            let list_w = (c.right * 32 / 100).clamp(self.s(200), self.s(320));
            (rect(0, top, list_w, status.top), rect(list_w + 1, top, c.right, status.top))
        } else {
            // Room for the word and a few lines of meaning, more on a tall window; the rest scrolls.
            let want = self.m.title_h + self.m.body_mm_h * 3 + self.s(28);
            let detail_h = want.max(c.bottom * 40 / 100).min(c.bottom * 50 / 100);
            (rect(0, top, c.right, status.top - detail_h - 1), rect(0, status.top - detail_h, c.right, status.top))
        };
        Layout { search, edit, list, detail, status }
    }

    /// Wide enough for the list and the definition side by side; else the list sits above.
    fn side_by_side(&self, width: i32) -> bool {
        width >= self.s(600)
    }

    fn index_words(&mut self) {
        self.by_word.clear();
        for (i, e) in self.entries.iter().enumerate() {
            self.by_word.entry(e.word).or_insert(i);
        }
    }

    /// Saved words as the list spells them, so a word typed into a file by hand
    /// with other invisible characters or mark order still finds its entry.
    fn canonical(&self, lines: Vec<String>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in lines {
            let word = if self.by_word.contains_key(l.as_str()) {
                l
            } else {
                words::find(&self.entries, &l).map_or(l, |i| self.entries[i].word.to_string())
            };
            if !out.contains(&word) {
                out.push(word);
            }
        }
        out
    }

    fn is_favourite(&self, entry: usize) -> bool {
        self.favourites.iter().any(|w| w == self.entries[entry].word)
    }

    /// Entries for saved words, skipping those in `skip` and any the list doesn't have.
    fn resolve(&self, lines: &[String], skip: &[String]) -> Vec<usize> {
        lines.iter().filter(|l| !skip.contains(l)).filter_map(|l| self.by_word.get(l.as_str()).copied()).collect()
    }

    fn update(&mut self, query: &str) {
        self.query = query.to_string();
        self.rows.clear();
        if query.trim().is_empty() {
            self.home();
            return;
        }
        let hits = words::search(&self.entries, query);
        let myanmar = words::is_myanmar(query);
        let suggesting = hits.first().is_some_and(|h| h.group == Group::Suggest);
        if hits.is_empty() {
            self.rows.push(Row::Banner(if myanmar { "Not in the word list" } else { "No word with that meaning" }));
            self.status = say("No match");
        } else if suggesting {
            self.rows.push(Row::Banner("Not in the word list. Did you mean"));
            self.status = say(plural(hits.len(), "suggestion", "suggestions"));
        } else {
            self.status = say(plural(hits.len(), "match", "matches"));
        }
        let mut group = None;
        for (i, hit) in hits.iter().enumerate() {
            if group != Some(hit.group) {
                group = Some(hit.group);
                let name = match hit.group {
                    Group::Starts => "Starts with",
                    Group::Contains => "Contains",
                    Group::English => "English",
                    Group::Meaning => "Myanmar",
                    Group::Suggest => "",
                };
                if !name.is_empty() {
                    let count = hits[i..].iter().take_while(|h| h.group == hit.group).count();
                    self.rows.push(Row::Header(format!("{name}  \u{00B7}  {}", thousands(count)), None));
                }
            }
            self.rows.push(Row::Word { entry: hit.entry, marks: hit.marks.clone() });
        }
    }

    /// What an empty search box shows: favourites, then recent copies.
    fn home(&mut self) {
        let favourites = self.resolve(&self.favourites, &[]);
        let recent = self.resolve(&self.recent, &self.favourites);
        let word = |entry| Row::Word { entry, marks: Vec::new() };
        if !favourites.is_empty() {
            self.rows.push(Row::Header("Favourites".into(), Some(Saved::Favourites)));
            self.rows.extend(favourites.iter().map(|&e| word(e)));
        }
        if !recent.is_empty() {
            self.rows.push(Row::Header("Recent".into(), Some(Saved::Recent)));
            self.rows.extend(recent.iter().map(|&e| word(e)));
        }
        if favourites.is_empty() && recent.is_empty() {
            self.rows.push(Row::Hint("Star words with Ctrl+D to keep them here."));
            self.rows.push(Row::Hint("Ctrl+Alt+D brings this window up from any app."));
        }
        let mut text = plural(self.entries.len(), "word", "words");
        if !favourites.is_empty() {
            text += &format!("  \u{00B7}  {}", plural(favourites.len(), "favourite", "favourites"));
        }
        self.status = say(text);
    }

    fn selectable(&self, i: i32) -> bool {
        i >= 0 && matches!(self.rows.get(i as usize), Some(Row::Word { .. }))
    }

    fn first_selectable(&self) -> Option<i32> {
        (0..self.rows.len() as i32).find(|&i| self.selectable(i))
    }

    /// The row spelled exactly as typed, else the first one that can be picked.
    fn preferred(&self) -> Option<i32> {
        let exact = words::find(&self.entries, &self.query);
        let at = self.rows.iter().position(|r| matches!(r, Row::Word { entry, .. } if Some(*entry) == exact));
        at.map(|i| i as i32).or_else(|| self.first_selectable())
    }

    fn nearest_selectable(&self, i: i32) -> Option<i32> {
        let n = self.rows.len() as i32;
        let i = i.clamp(0, (n - 1).max(0));
        (i..n).find(|&p| self.selectable(p)).or_else(|| (0..i).rev().find(|&p| self.selectable(p)))
    }

    /// Where the selection lands after moving `delta` rows, skipping headers.
    fn target(&self, current: i32, delta: i32) -> Option<i32> {
        let n = self.rows.len() as i32;
        if n == 0 {
            return None;
        }
        if current < 0 {
            return self.first_selectable();
        }
        let from = (current + delta).clamp(0, n - 1);
        let dir = delta.signum();
        let mut found = None;
        for d in [dir, -dir] {
            let mut p = from;
            while (0..n).contains(&p) && !self.selectable(p) {
                p += d;
            }
            if self.selectable(p) {
                found = Some(p);
                break;
            }
        }
        found.filter(|&p| p != current)
    }

    fn entry_at(&self, row: i32) -> Option<usize> {
        match self.rows.get(usize::try_from(row).ok()?) {
            Some(Row::Word { entry, .. }) => Some(*entry),
            _ => None,
        }
    }

    /// Rows show a star only on favourites; the detail pane has the button to star.
    fn star_visible(&self, row: i32) -> bool {
        self.entry_at(row).is_some_and(|e| self.is_favourite(e))
    }

    fn star_slot(&self, rc: &RECT) -> RECT {
        let right = rc.right - self.s(10);
        rect(right - self.z(22), rc.top, right, rc.bottom)
    }

    /// The Clear button at the right of a saved list's heading.
    fn clear_slot(&self, rc: &RECT) -> RECT {
        let right = rc.right - self.s(14);
        rect(right - self.s(60), rc.top, right, rc.bottom)
    }

    fn clear(&mut self, saved: Saved) -> Status {
        let (words, file, name) = match saved {
            Saved::Favourites => (&mut self.favourites, FAVOURITES, "favourites"),
            Saved::Recent => (&mut self.recent, RECENT, "recent words"),
        };
        words.clear();
        match self.store.save(file, &[]) {
            Ok(()) => say(format!("Cleared your {name}")),
            Err(_) => say(format!("Couldn't clear your {name}")),
        }
    }

    /// The span at `at` in the detail pane's client area.
    fn span_at(&self, at: POINT) -> Option<usize> {
        let y = at.y + self.detail_scroll;
        let inside = |r: &RECT| (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&y);
        self.spans.borrow().iter().position(|s| s.rects.iter().any(inside))
    }

    /// The sense drawn at `at` in the detail pane's client area: its index in the entry's senses.
    fn sense_at(&self, at: POINT) -> Option<usize> {
        let y = at.y + self.detail_scroll;
        self.sense_rows.borrow().iter().find(|&&(a, b, _)| (a..b).contains(&y)).map(|&(_, _, k)| k)
    }

    fn toggle_favourite(&mut self, entry: usize) -> Status {
        let word = self.entries[entry].word.to_string();
        let starred = match self.favourites.iter().position(|w| *w == word) {
            Some(p) => {
                self.favourites.remove(p);
                false
            }
            None => {
                self.favourites.insert(0, word.clone());
                true
            }
        };
        match self.store.save(FAVOURITES, &self.favourites) {
            Ok(()) => say_word(if starred { "Starred " } else { "Unstarred " }, &word),
            Err(_) => say("Couldn't save your favourites"),
        }
    }

    fn record_recent(&mut self, entry: usize) -> std::io::Result<()> {
        let word = self.entries[entry].word.to_string();
        self.recent.retain(|w| *w != word);
        self.recent.insert(0, word);
        self.recent.truncate(MAX_RECENT);
        self.store.save(RECENT, &self.recent)
    }

    unsafe fn settings(&self) -> Settings {
        let mut wp: WINDOWPLACEMENT = zeroed();
        wp.length = size_of::<WINDOWPLACEMENT>() as u32;
        GetWindowPlacement(self.main, &mut wp);
        let r = wp.rcNormalPosition;
        Settings { window: Some([r.left, r.top, r.right, r.bottom]), on_top: self.on_top, text_size: self.text_size, layout: LAYOUT }
    }

    unsafe fn paint(&self, hdc: HDC) {
        let mut c: RECT = zeroed();
        GetClientRect(self.main, &mut c);
        let l = self.layout();
        fill(hdc, &rect(0, 0, c.right, l.list.top - 1), WHITE);
        // The panes cover this but for the lines above and between them.
        fill(hdc, &rect(0, l.list.top - 1, c.right, l.status.top), LINE);
        fill(hdc, &l.status, WHITE);
        SetBkMode(hdc, TRANSPARENT as _);

        round_rect(hdc, &l.search, self.s(10), BOX, WHITE);
        SelectObject(hdc, self.fonts.icon);
        SetTextColor(hdc, MUTED);
        let icon_left = l.search.left + self.s(13);
        draw_text(hdc, ICON_SEARCH, rect(icon_left, l.search.top, icon_left + self.z(24), l.search.bottom), DT_LEFT | DT_VCENTER);

        fill(hdc, &rect(0, l.status.top, c.right, l.status.top + 1), LINE);
        let inner = rect(self.s(12), l.status.top, c.right - self.s(12), l.status.bottom);
        SelectObject(hdc, self.fonts.small);
        SetTextColor(hdc, MUTED);
        let hint_w = extent(hdc, &utf16(HINT));
        draw_text(hdc, HINT, inner, DT_RIGHT | DT_VCENTER);
        let mut right = inner.right - hint_w - self.s(10);
        if self.on_top {
            SelectObject(hdc, self.fonts.icon_small);
            draw_text(hdc, ICON_PIN, rect(right - self.s(16), inner.top, right, inner.bottom), DT_RIGHT | DT_VCENTER);
            right -= self.s(24);
        }

        let clip = rect(inner.left, inner.top, right, inner.bottom);
        let baseline = l.status.top + (l.status.bottom - l.status.top - self.m.status_h) / 2 + self.m.status_ascent;
        SelectObject(hdc, self.fonts.small);
        let label = utf16(&self.status.text);
        text_at(hdc, inner.left, baseline, &label, &clip);
        if let Some(word) = &self.status.word {
            let x = inner.left + extent(hdc, &label);
            SelectObject(hdc, self.fonts.status);
            SetTextColor(hdc, TEXT);
            text_at(hdc, x, baseline, &utf16(word), &clip);
        }
    }

    /// The detail pane's client area `c`, scrolled.
    unsafe fn paint_detail(&self, hdc: HDC, c: RECT) {
        fill(hdc, &c, WHITE);
        self.render_detail(hdc, c.right, -self.detail_scroll);
    }

    /// Where the detail pane's content starts below `top`.
    fn detail_top(&self) -> i32 {
        self.s(14)
    }

    /// The copy and star buttons beside the headword, in a detail pane `width`
    /// wide whose content starts at `top`.
    /// The copy and star buttons beside the word, and on an English word the one that reads it aloud
    /// (empty on a Myanmar word, so nothing is there to click).
    fn detail_icons(&self, width: i32, top: i32) -> [RECT; 3] {
        let english = self.entry_at(self.selected).is_some_and(|i| self.entries[i].kind == Kind::English);
        let line_h = if english { self.m.title_en_h } else { self.m.title_h };
        let (mid, size, right) = (top + self.detail_top() + line_h / 2, self.z(30), width - self.s(14));
        let star = rect(right - size, mid - size / 2, right, mid + size / 2);
        let copy = rect(star.left - self.s(4) - size, star.top, star.left - self.s(4), star.bottom);
        let speak = if english { rect(copy.left - self.s(4) - size, star.top, copy.left - self.s(4), star.bottom) } else { rect(copy.left, star.top, copy.left, star.bottom) };
        [copy, star, speak]
    }

    /// `items` joined by `sep`, wrapped between `x` and `right` from `y`, each one a
    /// span doing `action(item)` and underlined while the pointer is on it. `top` is
    /// where the content starts, so spans are kept unscrolled. Returns the height.
    #[allow(clippy::too_many_arguments)]
    unsafe fn links(&self, hdc: HDC, items: &[&str], sep: &str, x: i32, y: i32, right: i32, top: i32, action: impl Fn(&str) -> Action) -> i32 {
        let mut text: Vec<u16> = Vec::new();
        let mut ranges = Vec::new();
        for (n, item) in items.iter().enumerate() {
            if n > 0 {
                text.extend(sep.encode_utf16());
            }
            let start = text.len();
            text.extend(item.encode_utf16());
            ranges.push((start, text.len()));
        }
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(hdc, &mut tm);
        let lines = wrap(hdc, &text, right - x);
        let line_top = |n: usize| y + n as i32 * tm.tmHeight;
        for (n, &(a, b)) in lines.iter().enumerate() {
            TextOutW(hdc, x, line_top(n), text[a..].as_ptr(), (b - a) as i32);
        }
        let mut spans = self.spans.borrow_mut();
        for (item, &(start, end)) in items.iter().zip(&ranges) {
            let hovered = self.hover == Some(spans.len());
            let mut rects = Vec::new();
            for (n, &(a, b)) in lines.iter().enumerate() {
                let (s, e) = (start.max(a), end.min(b));
                if s >= e {
                    continue;
                }
                let (x1, x2) = (x + extent(hdc, &text[a..s]), x + extent(hdc, &text[a..e]));
                if hovered {
                    let under = line_top(n) + tm.tmAscent + self.s(2);
                    fill(hdc, &rect(x1, under, x2, under + self.s(1).max(1)), GetTextColor(hdc));
                }
                rects.push(rect(x1, line_top(n) - top, x2, line_top(n) + tm.tmHeight - top));
            }
            spans.push(Span { rects, action: action(item) });
        }
        lines.len() as i32 * tm.tmHeight
    }

    /// Where the words come from, with links to their pages, and their licences.
    unsafe fn render_about(&self, hdc: HDC, width: i32, top: i32) -> i32 {
        let (left, right) = (self.s(20), width - self.s(20));
        let mut y = top + self.detail_top();
        let text = |font: HFONT, color: COLORREF, s: &str, y: i32| {
            SelectObject(hdc, font);
            SetTextColor(hdc, color);
            paragraph(hdc, s, left, y, right)
        };
        let section = |name: &str, y: i32| {
            fill(hdc, &rect(left, y + self.s(10), right, y + self.s(11)), LINE);
            self.s(24) + text(self.fonts.caption, MUTED, name, y + self.s(24)) + self.s(6)
        };
        y += text(self.fonts.title_en, TEXT, TITLE, y);
        y += text(self.fonts.body, MUTED, &format!("Version {}", env!("CARGO_PKG_VERSION")), y) + self.s(8);
        let help = "Type English or Myanmar. Click a meaning or a synonym to look it up, and Alt+Left to go back. Enter copies the word, the copy button the whole entry, and a right-click one meaning. Ctrl+D stars the word.";
        y += text(self.fonts.body, SECONDARY, help, y);

        y += section("Sources", y);
        for &(name, gives, credit, page) in SOURCES {
            SelectObject(hdc, self.fonts.body);
            y += match page {
                Some(url) => {
                    SetTextColor(hdc, SEL_TEXT);
                    self.links(hdc, &[name], "", left, y, right, top, |_| Action::Open(url))
                }
                None => text(self.fonts.body, TEXT, name, y),
            };
            y += text(self.fonts.body, SECONDARY, gives, y);
            if !credit.is_empty() {
                y += text(self.fonts.note, MUTED, credit, y);
            }
            y += self.s(12);
        }

        y += section("Licences", y);
        for (heading, licence) in [
            ("AKK English-Myanmar Dictionary and MyOrdbok: MIT licence", MIT_LICENCE),
            ("WordNet 3.0 licence", WORDNET_LICENCE),
            ("The CMU Pronouncing Dictionary licence", CMUDICT_LICENCE),
        ] {
            y += text(self.fonts.body, TEXT, heading, y) + self.s(4);
            for p in licence {
                y += text(self.fonts.note, SECONDARY, p, y) + self.s(8);
            }
            y += self.s(8);
        }

        y += section("This app", y);
        y += self.links(hdc, &["github.com/aungkokomm/EnglishMyanmar"], "", left, y, right, top, |_| Action::Open(HOME));
        y += text(self.fonts.body, SECONDARY, "Made by Aung Ko Ko. MIT licence.", y);
        y + self.s(16) - top
    }

    /// The selected word in large type with its pronunciation and the copy and star
    /// buttons, then its meanings, numbered under each part of speech, each with its
    /// usage pattern, notes and examples: AKK's or MyOrdbok's, then the written senses
    /// with their definitions and examples, then WordNet's or Wiktionary's, then synonyms.
    /// Drawn from `top` for a pane `width` wide; returns the height it takes.
    unsafe fn render_detail(&self, hdc: HDC, width: i32, top: i32) -> i32 {
        SetBkMode(hdc, TRANSPARENT as _);
        self.spans.borrow_mut().clear();
        self.sense_rows.borrow_mut().clear();
        if self.about {
            return self.render_about(hdc, width, top);
        }
        let (left, right) = (self.s(20), width - self.s(20));
        let mut y = top + self.detail_top();
        let Some(i) = self.entry_at(self.selected) else {
            SelectObject(hdc, self.fonts.small);
            SetTextColor(hdc, MUTED);
            draw_text(hdc, "Pick a word to see its meaning.", rect(left, y, right, y + self.s(24)), DT_LEFT | DT_VCENTER);
            return self.s(44);
        };
        let e = &self.entries[i];
        let d = e.details();
        let english = e.kind == Kind::English;
        let para = |s: &str, x: i32, y: i32| paragraph(hdc, s, x, y, right);

        let [copy, star, speak] = self.detail_icons(width, top);
        SelectObject(hdc, self.fonts.icon);
        SetTextColor(hdc, MUTED);
        draw_text(hdc, ICON_COPY, copy, DT_CENTER | DT_VCENTER);
        if english {
            draw_text(hdc, ICON_SPEAK, speak, DT_CENTER | DT_VCENTER);
        }
        let starred = self.is_favourite(i);
        SetTextColor(hdc, if starred { STAR } else { MUTED });
        draw_text(hdc, if starred { ICON_STARRED } else { ICON_STAR }, star, DT_CENTER | DT_VCENTER);

        // The word, and its pronunciation after it when that fits on the line.
        let title_right = speak.left - self.s(12);
        SelectObject(hdc, if english { self.fonts.title_en } else { self.fonts.title });
        SetTextColor(hdc, TEXT);
        let mut tm: TEXTMETRICW = zeroed();
        GetTextMetricsW(hdc, &mut tm);
        let word = utf16(e.word);
        let lines = wrap(hdc, &word, title_right - left);
        for &(a, b) in &lines {
            TextOutW(hdc, left, y, word[a..].as_ptr(), (b - a) as i32);
            y += tm.tmHeight;
        }
        // After the word: its pronunciation, and how common an English word is.
        let common = if english && !e.word.contains(' ') { how_common(e.common()) } else { "" };
        let after = match (d.pron, common) {
            ("", c) => c.to_string(),
            (p, "") => p.to_string(),
            (p, c) => format!("{p}  \u{00B7}  {c}"),
        };
        let after = after.as_str();
        if !after.is_empty() {
            let last_w = lines.last().map_or(0, |&(a, b)| extent(hdc, &word[a..b]));
            SelectObject(hdc, self.fonts.body);
            SetTextColor(hdc, MUTED);
            let pron = utf16(after);
            let x = left + last_w + self.s(12);
            if x + extent(hdc, &pron) <= title_right {
                text_at(hdc, x, y - tm.tmHeight + tm.tmAscent, &pron, &rect(x, y - tm.tmHeight, title_right, y));
            } else {
                y += para(after, left, y);
            }
        }

        let caption = |s: &str, y: i32| {
            SelectObject(hdc, self.fonts.caption);
            SetTextColor(hdc, MUTED);
            para(s, left, y)
        };
        let divider = |y: i32| fill(hdc, &rect(left, y, right, y + 1), LINE);
        let (items_font, items_h, note_font, comma) = if english {
            (self.fonts.body_mm, self.m.body_mm_h, self.fonts.note_mm, "\u{104A} ")
        } else {
            (self.fonts.body, self.m.body_h, self.fonts.note, ", ")
        };
        // Sense numbers sit in a column of their own.
        let x = left + self.z(24);
        // A word form first: "past tense of go", go a link, then the form's own Myanmar.
        for form in &d.forms {
            y += self.s(14);
            if !form.pos.is_empty() {
                y += caption(form.pos, y) + self.s(4);
            }
            SelectObject(hdc, self.fonts.body);
            SetTextColor(hdc, SECONDARY);
            let prefix = utf16(&format!("{} of ", form.kind));
            TextOutW(hdc, x, y, prefix.as_ptr(), prefix.len() as i32);
            SetTextColor(hdc, TEXT);
            let w = extent(hdc, &prefix);
            y += self.links(hdc, &[form.headword], "", x + w, y, right, top, |h| Action::Search(h.to_string())).max(self.m.body_h);
            if !form.items.is_empty() {
                SelectObject(hdc, items_font);
                y += self.links(hdc, &form.items, comma, x, y, right, top, |m| Action::Search(m.to_string()));
            }
            y += self.s(8);
        }
        if d.senses.is_empty() && d.forms.is_empty() {
            SelectObject(hdc, self.fonts.body);
            SetTextColor(hdc, MUTED);
            y += self.s(14) + para("No English meaning for this word yet.", left, y + self.s(14));
            if !d.parts.is_empty() {
                y += self.s(10);
                divider(y);
                y += self.s(14);
                y += caption("Made of", y) + self.s(4);
                // The parts in a column, links to look them up, their first meanings beside them.
                SelectObject(hdc, self.fonts.body_mm);
                let widest = d.parts.iter().map(|(p, _)| extent(hdc, &utf16(p))).max().unwrap_or(0);
                let col = (widest + self.s(16)).min((right - left) / 2);
                // The meanings' smaller English line centred on the Myanmar one.
                let dy = (self.m.body_mm_h - self.m.body_h) / 2;
                for (part, meanings) in &d.parts {
                    SelectObject(hdc, self.fonts.body_mm);
                    SetTextColor(hdc, TEXT);
                    let h = self.links(hdc, &[*part], "", left, y, left + col, top, |p| Action::Search(p.to_string()));
                    SelectObject(hdc, self.fonts.body);
                    SetTextColor(hdc, SECONDARY);
                    let m = dy + para(&meanings.join(", "), left + col, y + dy);
                    y += h.max(m) + self.s(6);
                }
            }
        }
        let mut group: Option<(&str, &str)> = None;
        let (mut number, mut numbered) = (0, false);
        for (k, sense) in d.senses.iter().enumerate() {
            // The main source's senses come first and unlabelled: AKK's, or MyOrdbok's.
            let from = source(sense);
            if group != Some((from, sense.pos)) {
                // Numbers only where a part of speech has more than one meaning.
                let same = |s: &&words::Sense| (source(s), s.pos) == (from, sense.pos);
                numbered = d.senses[k..].iter().take_while(same).count() > 1;
                if !from.is_empty() && group.is_some_and(|(f, _)| f != from) {
                    y += self.s(10);
                    divider(y);
                }
                y += self.s(14);
                let name = group_name(from, sense.pos);
                if !name.is_empty() {
                    y += caption(&name, y) + self.s(4);
                }
                group = Some((from, sense.pos));
                number = 0;
            }
            number += 1;
            let sense_top = y;
            let pattern = sense_pattern(sense);
            if numbered {
                let first_h = if !pattern.is_empty() {
                    self.m.label_h
                } else if from == "WordNet" || sense.items.is_empty() {
                    self.m.body_h
                } else {
                    items_h
                };
                SelectObject(hdc, self.fonts.caption);
                SetTextColor(hdc, MUTED);
                draw_text(hdc, &number.to_string(), rect(left, y, x, y + first_h), DT_LEFT | DT_VCENTER);
            }
            let mut ty = y;
            if !pattern.is_empty() {
                SelectObject(hdc, self.fonts.label);
                SetTextColor(hdc, SECONDARY);
                ty += para(&pattern, x, ty);
            }
            // Notes in brackets, such as where a word is used, go after the meanings.
            let (notes, meanings): (Vec<&str>, Vec<&str>) = sense.items.iter().partition(|i| is_note(i));
            // English quoting Myanmar, as Wiktionary's glosses do, takes the Myanmar font:
            // Segoe UI's fallback draws the Myanmar too small.
            let mixed = |list: &[&str]| !english && list.iter().any(|i| words::is_myanmar(i));
            if from == "WordNet" {
                // An English definition, a sentence rather than a word to look up.
                SelectObject(hdc, self.fonts.body);
                SetTextColor(hdc, TEXT);
                ty += para(&meanings.join("; "), x, ty);
            } else if !meanings.is_empty() {
                SelectObject(hdc, if mixed(&meanings) { self.fonts.body_mm } else { items_font });
                SetTextColor(hdc, TEXT);
                ty += self.links(hdc, &meanings, comma, x, ty, right, top, |m| Action::Search(m.to_string()));
            }
            if !notes.is_empty() {
                SelectObject(hdc, if mixed(&notes) { self.fonts.note_mm } else { note_font });
                SetTextColor(hdc, SECONDARY);
                ty += para(&notes.join(comma), x, ty);
            }
            if let Some(w) = &sense.written {
                // The English definition, then the example in English with its Myanmar under it.
                SelectObject(hdc, self.fonts.body);
                SetTextColor(hdc, TEXT);
                if !w.definition.is_empty() {
                    ty += para(w.definition, x, ty);
                }
                let en = sense.examples.first().copied().unwrap_or("");
                if !en.is_empty() || !w.example_mm.is_empty() {
                    let mut h = 0;
                    SetTextColor(hdc, SECONDARY);
                    if !en.is_empty() {
                        SelectObject(hdc, self.fonts.label);
                        h += para(en, x + self.s(12), ty + self.s(2));
                    }
                    if !w.example_mm.is_empty() {
                        // at the meanings' size: any smaller, it reads smaller than the English above it
                        SelectObject(hdc, self.fonts.body_mm);
                        h += para(w.example_mm, x + self.s(12), ty + self.s(2) + h);
                    }
                    fill(hdc, &rect(x, ty + self.s(4), x + self.s(2), ty + self.s(2) + h), BOX);
                    ty += h + self.s(2);
                }
            } else {
                SelectObject(hdc, self.fonts.label);
                SetTextColor(hdc, SECONDARY);
                for example in &sense.examples {
                    let h = para(example, x + self.s(12), ty + self.s(2));
                    fill(hdc, &rect(x, ty + self.s(4), x + self.s(2), ty + self.s(2) + h), BOX);
                    ty += h + self.s(2);
                }
            }
            self.sense_rows.borrow_mut().push((sense_top - top, ty + self.s(8) - top, k));
            y = ty + self.s(8);
        }

        for (name, groups) in [("Opposites", &d.antonyms), ("Synonyms", &d.synonyms)] {
            if groups.is_empty() {
                continue;
            }
            y += self.s(10);
            divider(y);
            y += self.s(14);
            y += caption(name, y) + self.s(4);
            // The parts of speech in a column, the words beside them.
            SelectObject(hdc, self.fonts.caption);
            let col = groups.iter().map(|(pos, _)| extent(hdc, &utf16(pos))).max().unwrap_or(0) + self.s(14);
            for (pos, words) in groups {
                SelectObject(hdc, self.fonts.caption);
                SetTextColor(hdc, MUTED);
                draw_text(hdc, pos, rect(left, y, left + col, y + self.m.body_h), DT_LEFT | DT_VCENTER);
                SelectObject(hdc, self.fonts.body);
                SetTextColor(hdc, SECONDARY);
                y += self.links(hdc, words, ", ", left + col, y, right, top, |w| Action::Search(w.to_string())) + self.s(6);
            }
        }
        if !d.phrases.is_empty() {
            y += self.s(10);
            divider(y);
            y += self.s(14);
            y += caption("Phrases", y) + self.s(4);
            SelectObject(hdc, self.fonts.body);
            SetTextColor(hdc, SECONDARY);
            // a dot between them: a phrase may have commas of its own (as good, well, etc as the next man)
            y += self.links(hdc, &d.phrases, "  \u{00B7}  ", left, y, right, top, |p| Action::Search(p.to_string()));
        }
        y + self.s(16) - top
    }

    unsafe fn draw_item(&self, d: &DRAWITEMSTRUCT) {
        let hdc = d.hDC;
        let rc = d.rcItem;
        let row = self.rows.get(d.itemID as usize);
        let selected = d.itemState & ODS_SELECTED != 0 && matches!(row, Some(Row::Word { .. }));
        fill(hdc, &rc, if selected { SEL_BG } else { WHITE });
        SetBkMode(hdc, TRANSPARENT as _);
        match row {
            None => {}
            Some(Row::Header(t, clear)) => {
                SelectObject(hdc, self.fonts.small);
                SetTextColor(hdc, MUTED);
                draw_text(hdc, t, rect(rc.left + self.s(14), rc.top, rc.right, rc.bottom - self.s(5)), DT_LEFT | DT_BOTTOM);
                if clear.is_some() {
                    let slot = self.clear_slot(&rc);
                    SetTextColor(hdc, SEL_TEXT);
                    draw_text(hdc, "Clear", rect(slot.left, rc.top, slot.right, rc.bottom - self.s(5)), DT_RIGHT | DT_BOTTOM);
                }
            }
            Some(Row::Banner(t)) => {
                let band = rect(rc.left + self.s(12), rc.top + self.s(5), rc.right - self.s(12), rc.bottom - self.s(5));
                round_rect(hdc, &band, self.s(8), WARN_BG, WARN_BG);
                SelectObject(hdc, self.fonts.ui);
                SetTextColor(hdc, WARN_TEXT);
                draw_text(hdc, t, rect(band.left + self.s(10), band.top, band.right, band.bottom), DT_LEFT | DT_VCENTER);
            }
            Some(Row::Hint(t)) => {
                SelectObject(hdc, self.fonts.small);
                SetTextColor(hdc, MUTED);
                let r = rect(rc.left + self.s(14), rc.top, rc.right - self.s(14), rc.bottom);
                draw_text(hdc, t, r, DT_LEFT | DT_VCENTER | DT_END_ELLIPSIS);
            }
            Some(Row::Word { entry, marks }) => self.draw_word(hdc, rc, *entry, marks, selected),
        }
    }

    /// The word alone, with a star when it's a favourite; its meanings are in the detail pane.
    unsafe fn draw_word(&self, hdc: HDC, rc: RECT, entry: usize, marks: &[(usize, usize)], selected: bool) {
        let e = &self.entries[entry];
        let fg = if selected { SEL_TEXT } else { TEXT };

        let star = self.star_slot(&rc);
        if self.is_favourite(entry) {
            SelectObject(hdc, self.fonts.icon);
            SetTextColor(hdc, STAR);
            draw_text(hdc, ICON_STARRED, star, DT_CENTER | DT_VCENTER);
        }
        let right = star.left - self.s(6);

        let english = e.kind == Kind::English;
        let clip = rect(rc.left, rc.top, right, rc.bottom);
        let x = rc.left + self.s(14);
        let baseline = rc.top + (rc.bottom - rc.top - self.m.word_h) / 2 + self.m.word_ascent;
        let word = utf16(e.word);
        SelectObject(hdc, if english { self.fonts.eng } else { self.fonts.word });
        SetTextColor(hdc, fg);
        text_at(hdc, x, baseline, &word, &clip);
        for &(start, end) in marks {
            let x1 = x + extent(hdc, &word[..start]);
            let x2 = x + extent(hdc, &word[..end]);
            let y = baseline + self.m.word_descent / 2;
            fill(hdc, &rect(x1, y, x2.min(right), y + self.s(1).max(1)), fg);
        }
    }
}

unsafe fn app_hwnds() -> Option<(HWND, HWND, HWND)> {
    with(|a| (a.main, a.edit, a.list))
}

unsafe fn apply_fonts() {
    let Some((edit, list, edit_font, row_h)) = with(|a| (a.edit, a.list, a.fonts.edit, a.row_height())) else {
        return;
    };
    SendMessageW(edit, WM_SETFONT, edit_font as WPARAM, 1);
    SendMessageW(list, LB_SETITEMHEIGHT, 0, row_h as LPARAM);
}

unsafe fn relayout() {
    let Some((l, main, edit, list)) = with(|a| (a.layout(), a.main, a.edit, a.list)) else {
        return;
    };
    let place = |h: HWND, r: RECT| MoveWindow(h, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
    place(edit, l.edit);
    place(list, l.list);
    if let Some(detail) = with(|a| a.detail) {
        place(detail, l.detail);
    }
    update_detail(false);
    InvalidateRect(main, null(), 0);
}

/// Measures the detail pane's content at its width and sets its scroll bar.
/// `reset` scrolls back to the top, for a new word.
unsafe fn update_detail(reset: bool) {
    let Some((detail, height, view, pos)) = with(|a| {
        let mut r: RECT = zeroed();
        GetWindowRect(a.detail, &mut r);
        let (w, view) = (r.right - r.left, r.bottom - r.top);
        let hdc = GetDC(a.detail);
        // Measured, not drawn.
        IntersectClipRect(hdc, 0, 0, 0, 0);
        let mut height = a.render_detail(hdc, w, 0);
        if height > view {
            // The scroll bar takes its width, and the text wraps again.
            height = a.render_detail(hdc, w - GetSystemMetricsForDpi(SM_CXVSCROLL, a.dpi), 0);
        }
        ReleaseDC(a.detail, hdc);
        a.detail_height = height;
        a.detail_scroll = if reset { 0 } else { a.detail_scroll.clamp(0, (height - view).max(0)) };
        (a.detail, height, view, a.detail_scroll)
    }) else {
        return;
    };
    let si = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: height - 1,
        nPage: view.max(0) as u32,
        nPos: pos,
        nTrackPos: 0,
    };
    // Shows the scroll bar only when the content is taller than the pane.
    SetScrollInfo(detail, SB_VERT, &si, 1);
    InvalidateRect(detail, null(), 0);
}

unsafe fn scroll_detail(to: i32) {
    let Some((detail, pos)) = with(|a| {
        let mut c: RECT = zeroed();
        GetClientRect(a.detail, &mut c);
        a.detail_scroll = to.clamp(0, (a.detail_height - c.bottom).max(0));
        (a.detail, a.detail_scroll)
    }) else {
        return;
    };
    SetScrollPos(detail, SB_VERT, pos, 1);
    InvalidateRect(detail, null(), 0);
}

unsafe fn invalidate_status() {
    if let Some((main, status)) = with(|a| (a.main, a.layout().status)) {
        InvalidateRect(main, &status, 0);
    }
}

unsafe fn tell(status: Status) {
    with(|a| a.status = status);
    invalidate_status();
}

unsafe fn text_of(h: HWND) -> String {
    let len = GetWindowTextLengthW(h);
    let mut buf = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe fn selection() -> i32 {
    match app_hwnds() {
        Some((_, _, list)) => SendMessageW(list, LB_GETCURSEL, 0, 0) as i32,
        None => -1,
    }
}

/// Selects a row, or none, and shows it in the detail pane from the top.
unsafe fn set_selection(row: Option<i32>) {
    let Some((_, _, list)) = app_hwnds() else { return };
    SendMessageW(list, LB_SETCURSEL, row.map_or(usize::MAX, |i| i as usize), 0);
    with(|a| {
        a.selected = row.unwrap_or(-1);
        a.about = false;
        a.hover = None;
    });
    update_detail(true);
}

/// The detail pane shows where the words come from and their licences.
unsafe fn show_about() {
    let Some((_, _, list)) = app_hwnds() else { return };
    SendMessageW(list, LB_SETCURSEL, usize::MAX, 0);
    with(|a| {
        a.selected = -1;
        a.about = true;
        a.hover = None;
    });
    update_detail(true);
}

/// Searches `text` as if it were typed.
unsafe fn look_up(text: &str) {
    let Some((_, edit, _)) = app_hwnds() else { return };
    SetWindowTextW(edit, wide(text).as_ptr());
    let end = GetWindowTextLengthW(edit) as usize;
    SendMessageW(edit, EM_SETSEL, end, end as LPARAM);
}

/// Follows what was clicked in the detail pane: a meaning or synonym is looked up,
/// a page opened.
unsafe fn follow(at: POINT) {
    let action = with(|a| {
        let i = a.span_at(at)?;
        Some(match &a.spans.borrow()[i].action {
            Action::Search(item) => Action::Search(words::lookup_form(&a.entries, item)),
            Action::Open(url) => Action::Open(url),
        })
    });
    match action.flatten() {
        Some(Action::Search(text)) => {
            with(|a| {
                a.back.push((a.query.clone(), a.entry_at(a.selected)));
                if a.back.len() > MAX_BACK {
                    a.back.remove(0);
                }
            });
            look_up(&text);
        }
        Some(Action::Open(url)) => {
            ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL);
        }
        None => {}
    }
}

/// Alt+Left or the mouse's back button: the search and word before the last look-up.
unsafe fn go_back() {
    let Some(Some((query, entry))) = with(|a| a.back.pop()) else { return };
    look_up(&query);
    let row = with(|a| a.rows.iter().position(|r| matches!(r, Row::Word { entry: e, .. } if Some(*e) == entry))).flatten();
    if let Some(row) = row {
        select(row as i32);
    }
}

/// Empties the favourites or the recent words, after asking.
unsafe fn clear_saved(saved: Saved) {
    let Some((main, favourites)) = with(|a| (a.main, a.favourites.len())) else { return };
    let question = match saved {
        Saved::Favourites => format!("Remove {} from your favourites?", plural(favourites, "word", "words")),
        Saved::Recent => "Clear the list of recent words?".to_string(),
    };
    if MessageBoxW(main, wide(&question).as_ptr(), wide(TITLE).as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
        return;
    }
    let Some(status) = with(|a| a.clear(saved)) else { return };
    refresh(false);
    tell(status);
}

/// Rebuilds the rows for what's typed. `keep` holds the selection and scroll
/// position, for changes made from the list itself.
unsafe fn refresh(keep: bool) {
    let Some((_, edit, list)) = app_hwnds() else { return };
    let query = text_of(edit);
    let previous = SendMessageW(list, LB_GETCURSEL, 0, 0) as i32;
    let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0) as usize;
    let Some((count, sel)) = with(|a| {
        a.update(&query);
        let sel = if keep { a.nearest_selectable(previous) } else { a.preferred() };
        (a.rows.len(), sel)
    }) else {
        return;
    };
    SendMessageW(list, LB_SETCOUNT, count, 0);
    SendMessageW(list, LB_SETTOPINDEX, if keep { top } else { 0 }, 0);
    set_selection(sel);
    InvalidateRect(list, null(), 1);
    invalidate_status();
}

unsafe fn select(index: i32) {
    let Some((_, _, list)) = app_hwnds() else { return };
    set_selection(Some(index));
    // Keep the group heading in view when landing on the first word.
    if with(|a| a.first_selectable() == Some(index)) == Some(true) {
        SendMessageW(list, LB_SETTOPINDEX, 0, 0);
    }
}

unsafe fn step(delta: i32) {
    let current = selection();
    if let Some(Some(t)) = with(|a| a.target(current, delta)) {
        select(t);
    }
}

unsafe fn page_rows() -> i32 {
    with(|a| {
        let l = a.layout();
        ((l.list.bottom - l.list.top) / a.row_height().max(1) - 1).max(1)
    })
    .unwrap_or(1)
}

unsafe fn set_clipboard(owner: HWND, text: &str) -> bool {
    let w = wide(text);
    if OpenClipboard(owner) == 0 {
        return false;
    }
    EmptyClipboard();
    let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    let mut ok = false;
    if !mem.is_null() {
        let p = GlobalLock(mem) as *mut u16;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            GlobalUnlock(mem);
            ok = !SetClipboardData(CF_UNICODETEXT as u32, mem).is_null();
        }
    }
    CloseClipboard();
    ok
}

/// The speaker button: read the selected English word aloud with Windows' voice.
unsafe fn speak_selected() {
    let current = selection();
    let Some(word) = with(|a| a.entry_at(current).map(|e| a.entries[e].word)).flatten() else { return };
    let spoken = with(|a| {
        if a.voice.is_none() {
            a.voice = speech::Voice::new();
        }
        a.voice.as_ref().is_some_and(|v| v.speak(word))
    });
    if spoken != Some(true) {
        tell(say("Windows has no voice to read it with"));
    }
}

/// Enter, or the right-click menu: copy the selected word.
unsafe fn copy_selected() {
    let Some((main, _, _)) = app_hwnds() else { return };
    let current = selection();
    let Some(Some((entry, word))) = with(|a| a.entry_at(current).map(|e| (e, a.entries[e].word))) else {
        return;
    };
    if set_clipboard(main, &word) {
        let saved = with(|a| a.record_recent(entry).is_ok()).unwrap_or(false);
        tell(if saved { say_word("Copied ", &word) } else { say("Copied, but couldn't save recent words") });
    }
}

/// The copy button: the selected word's whole entry as text. With `only`, one of its senses
/// (from the right-click menu).
unsafe fn copy_entry(only: Option<usize>) {
    let Some((main, _, _)) = app_hwnds() else { return };
    let current = selection();
    let Some(Some((entry, word, text))) = with(|a| {
        a.entry_at(current).map(|i| {
            let e = &a.entries[i];
            let (d, english) = (e.details(), e.kind == Kind::English);
            let text = match only {
                Some(k) => d.senses.get(k).map_or(String::new(), |s| sense_lines(s, english).join("\r\n")),
                None => entry_text(e.word, english, &d),
            };
            (i, e.word, text)
        })
    }) else {
        return;
    };
    if !text.is_empty() && set_clipboard(main, &text) {
        let saved = with(|a| a.record_recent(entry).is_ok()).unwrap_or(false);
        tell(match (saved, only) {
            (false, _) => say("Copied, but couldn't save recent words"),
            (true, Some(_)) => say_word("Copied a meaning of ", word),
            (true, None) => say_word("Copied all of ", word),
        });
    }
}

/// A right-click in the detail pane at `screen`: a menu to copy the meaning there, the whole
/// entry or the word.
unsafe fn copy_menu(h: HWND, screen: POINT) {
    let mut at = screen;
    ScreenToClient(h, &mut at);
    let Some(Some(sense)) = with(|a| (!a.about && a.entry_at(a.selected).is_some()).then(|| a.sense_at(at))) else { return };
    let menu = CreatePopupMenu();
    if sense.is_some() {
        AppendMenuW(menu, MF_STRING, COPY_MEANING as usize, wide("Copy this meaning").as_ptr());
    }
    AppendMenuW(menu, MF_STRING, COPY_ALL as usize, wide("Copy all").as_ptr());
    AppendMenuW(menu, MF_STRING, COPY_WORD as usize, wide("Copy the word\tEnter").as_ptr());
    let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, screen.x, screen.y, 0, h, null());
    DestroyMenu(menu);
    match picked {
        COPY_MEANING => copy_entry(sense),
        COPY_ALL => copy_entry(None),
        COPY_WORD => copy_selected(),
        _ => {}
    }
}

unsafe fn toggle_star(row: i32) {
    let Some(Some(status)) = with(|a| a.entry_at(row).map(|e| a.toggle_favourite(e))) else { return };
    let home = with(|a| a.query.trim().is_empty()).unwrap_or(false);
    if home {
        refresh(true);
    } else if let Some((_, _, list)) = app_hwnds() {
        InvalidateRect(list, null(), 0);
    }
    // The star beside the headword.
    if let Some(detail) = with(|a| a.detail) {
        InvalidateRect(detail, null(), 0);
    }
    tell(status);
}

/// `change` is +1 or -1 for a step, 0 to go back to 100%.
unsafe fn set_text_size(change: i32) {
    let Some(size) = with(|a| {
        let size = if change == 0 { 100 } else { (a.text_size + change * 10).clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end()) };
        if size != a.text_size {
            a.text_size = size;
            a.refont();
        }
        size
    }) else {
        return;
    };
    apply_fonts();
    relayout();
    if let Some((_, _, list)) = app_hwnds() {
        InvalidateRect(list, null(), 1);
    }
    tell(say(format!("Text size {size}%")));
}

unsafe fn apply_on_top(main: HWND, on: bool) {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    SetWindowPos(main, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    CheckMenuItem(GetSystemMenu(main, 0), IDM_ON_TOP as u32, if on { MF_CHECKED } else { MF_UNCHECKED });
}

unsafe fn toggle_on_top() {
    let Some((main, on)) = with(|a| {
        a.on_top = !a.on_top;
        (a.main, a.on_top)
    }) else {
        return;
    };
    apply_on_top(main, on);
    tell(say(if on { "Always on top" } else { "No longer on top" }));
}

unsafe fn bring_up(main: HWND) {
    ShowWindow(main, if IsIconic(main) != 0 { SW_RESTORE } else { SW_SHOW });
    SetForegroundWindow(main);
    if let Some((_, edit, _)) = app_hwnds() {
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1);
    }
}

unsafe fn tray_data(main: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = main;
    nid.uID = 1;
    nid
}

/// The notification-area icon: click to show the window, right-click for Show and Exit.
unsafe fn add_tray(main: HWND) {
    let mut nid = tray_data(main);
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    LoadIconMetric(GetModuleHandleW(null()), 1 as _, LIM_SMALL, &mut nid.hIcon);
    for (d, s) in nid.szTip.iter_mut().take(127).zip(format!("{TITLE} ({HOTKEY_NAME})").encode_utf16()) {
        *d = s;
    }
    let added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &nid);
    DestroyIcon(nid.hIcon);
    TRAY.store(added, Relaxed);
}

unsafe fn remove_tray(main: HWND) {
    if TRAY.swap(false, Relaxed) {
        Shell_NotifyIconW(NIM_DELETE, &tray_data(main));
    }
}

/// Into the tray when its icon is up, else down to the taskbar.
unsafe fn minimize(main: HWND) {
    ShowWindow(main, if TRAY.load(Relaxed) { SW_HIDE } else { SW_MINIMIZE });
}

unsafe fn tray_menu(main: HWND, x: i32, y: i32) {
    let menu = CreatePopupMenu();
    AppendMenuW(menu, MF_STRING, TRAY_SHOW as usize, wide(&format!("Show\t{HOTKEY_NAME}")).as_ptr());
    AppendMenuW(menu, MF_STRING, TRAY_EXIT as usize, wide("Exit").as_ptr());
    SetMenuDefaultItem(menu, TRAY_SHOW as u32, 0);
    // Without this the menu stays open when clicking elsewhere.
    SetForegroundWindow(main);
    let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, x, y, 0, main, null());
    DestroyMenu(menu);
    PostMessageW(main, WM_NULL, 0, 0);
    match picked {
        TRAY_SHOW => bring_up(main),
        TRAY_EXIT => {
            DestroyWindow(main);
        }
        _ => {}
    }
}

unsafe fn open_data_folder() {
    let Some(dir) = with(|a| a.store.dir.clone()) else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = wide(&dir.to_string_lossy());
    ShellExecuteW(null_mut(), wide("open").as_ptr(), path.as_ptr(), null(), null(), SW_SHOWNORMAL);
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            // AltGr is Ctrl+Alt: leave it to type characters.
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0;
            let handled = match (wp as u16, ctrl) {
                (VK_DOWN, _) => {
                    step(1);
                    true
                }
                (VK_UP, _) => {
                    step(-1);
                    true
                }
                (VK_NEXT, _) => {
                    step(page_rows());
                    true
                }
                (VK_PRIOR, _) => {
                    step(-page_rows());
                    true
                }
                (VK_RETURN, _) => {
                    copy_selected();
                    true
                }
                (VK_F1, _) => {
                    show_about();
                    true
                }
                (VK_ESCAPE, _) => {
                    if GetWindowTextLengthW(h) > 0 {
                        SetWindowTextW(h, wide("").as_ptr());
                    } else if let Some((main, _, _)) = app_hwnds() {
                        // Minimize rather than close, so Ctrl+Alt+D can bring it back.
                        minimize(main);
                    }
                    true
                }
                (0x41, true) => {
                    SendMessageW(h, EM_SETSEL, 0, -1);
                    true
                }
                (0x44, true) => {
                    toggle_star(selection());
                    true
                }
                (0x54, true) => {
                    toggle_on_top();
                    true
                }
                (VK_OEM_PLUS | VK_ADD, true) => {
                    set_text_size(1);
                    true
                }
                (VK_OEM_MINUS | VK_SUBTRACT, true) => {
                    set_text_size(-1);
                    true
                }
                (0x30 | VK_NUMPAD0, true) => {
                    set_text_size(0);
                    true
                }
                _ => false,
            };
            if handled { 0 } else { DefSubclassProc(h, msg, wp, lp) }
        }
        // Control characters from the shortcuts above would beep or type a box.
        WM_CHAR if matches!(wp, 0x01 | 0x04 | 0x0D | 0x14 | 0x1B | 0x1F | 0x7F) => 0,
        // Alt+Left comes as a system key.
        WM_SYSKEYDOWN if wp as u16 == VK_LEFT => {
            go_back();
            0
        }
        // The wheel scrolls whichever of the list and the detail pane is under the pointer.
        WM_MOUSEWHEEL => match with(|a| (a.list, a.detail)) {
            Some((list, detail)) => {
                let at = POINT { x: loword(lp as usize) as i16 as i32, y: hiword(lp as usize) as i16 as i32 };
                SendMessageW(if WindowFromPoint(at) == detail { detail } else { list }, msg, wp, lp)
            }
            None => 0,
        },
        _ => DefSubclassProc(h, msg, wp, lp),
    }
}

unsafe extern "system" fn detail_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(h, &mut ps);
            let mut c: RECT = zeroed();
            GetClientRect(h, &mut c);
            // Drawn off screen first, so scrolling doesn't flicker.
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, c.right.max(1), c.bottom.max(1));
            let old = SelectObject(mem, bmp);
            with(|a| a.paint_detail(mem, c));
            BitBlt(hdc, 0, 0, c.right, c.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
            EndPaint(h, &ps);
            0
        }
        WM_PRINTCLIENT => {
            let mut c: RECT = zeroed();
            GetClientRect(h, &mut c);
            with(|a| a.paint_detail(wp as HDC, c));
            0
        }
        WM_SIZE => {
            update_detail(false);
            0
        }
        WM_VSCROLL => {
            let mut si: SCROLLINFO = zeroed();
            si.cbSize = size_of::<SCROLLINFO>() as u32;
            si.fMask = SIF_ALL;
            GetScrollInfo(h, SB_VERT, &mut si);
            let line = with(|a| a.m.body_h).unwrap_or(16);
            let to = match loword(wp) as i32 {
                SB_LINEUP => si.nPos - line,
                SB_LINEDOWN => si.nPos + line,
                SB_PAGEUP => si.nPos - si.nPage as i32,
                SB_PAGEDOWN => si.nPos + si.nPage as i32,
                SB_THUMBTRACK | SB_THUMBPOSITION => si.nTrackPos,
                SB_TOP => 0,
                SB_BOTTOM => i32::MAX,
                _ => si.nPos,
            };
            scroll_detail(to);
            0
        }
        WM_MOUSEWHEEL if loword(wp) & MK_CONTROL_KEY != 0 => {
            set_text_size((hiword(wp) as i16).signum() as i32);
            0
        }
        WM_MOUSEWHEEL => {
            let Some((pos, line)) = with(|a| (a.detail_scroll, a.m.body_h)) else { return 0 };
            scroll_detail(pos - hiword(wp) as i16 as i32 * line * 3 / WHEEL_DELTA as i32);
            0
        }
        WM_LBUTTONDOWN => {
            let at = POINT { x: loword(lp as usize) as i16 as i32, y: hiword(lp as usize) as i16 as i32 };
            match detail_button(h, at) {
                Some(0) => copy_entry(None),
                Some(1) => toggle_star(selection()),
                Some(_) => speak_selected(),
                None => follow(at),
            }
            0
        }
        // The second click of a double click: the first one already looked the word up.
        WM_LBUTTONDBLCLK => 0,
        WM_CONTEXTMENU => {
            let mut screen = POINT { x: loword(lp as usize) as i16 as i32, y: hiword(lp as usize) as i16 as i32 };
            if (screen.x, screen.y) == (-1, -1) {
                // from the keyboard: where the pointer is
                GetCursorPos(&mut screen);
            }
            copy_menu(h, screen);
            0
        }
        WM_MOUSEMOVE => {
            let at = POINT { x: loword(lp as usize) as i16 as i32, y: hiword(lp as usize) as i16 as i32 };
            if with(|a| {
                let over = a.span_at(at);
                std::mem::replace(&mut a.hover, over) != over
            }) == Some(true)
            {
                InvalidateRect(h, null(), 0);
            }
            // Ask for WM_MOUSELEAVE, to take the underline off.
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut track);
            0
        }
        WM_MOUSELEAVE => {
            if with(|a| a.hover.take().is_some()) == Some(true) {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_SETCURSOR if loword(lp as usize) as u32 == HTCLIENT => {
            let mut at: POINT = zeroed();
            GetCursorPos(&mut at);
            ScreenToClient(h, &mut at);
            if detail_button(h, at).is_some() || with(|a| a.span_at(at).is_some()) == Some(true) {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                1
            } else {
                DefWindowProcW(h, msg, wp, lp)
            }
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// Which of the detail pane's buttons is at `at`: 0 for copy, 1 for star.
unsafe fn detail_button(h: HWND, at: POINT) -> Option<usize> {
    let mut c: RECT = zeroed();
    GetClientRect(h, &mut c);
    with(|a| {
        a.entry_at(a.selected)?;
        let buttons = a.detail_icons(c.right, -a.detail_scroll);
        buttons.iter().position(|r| (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y))
    })
    .flatten()
}

/// The saved list whose Clear button is at `lp` in the word list, if any.
unsafe fn clear_at(list: HWND, lp: LPARAM) -> Option<Saved> {
    let hit = SendMessageW(list, LB_ITEMFROMPOINT, 0, lp) as usize;
    if hiword(hit) != 0 {
        return None;
    }
    let index = loword(hit);
    let mut r: RECT = zeroed();
    SendMessageW(list, LB_GETITEMRECT, index, &mut r as *mut RECT as LPARAM);
    let x = loword(lp as usize) as i16 as i32;
    with(|a| match a.rows.get(index) {
        Some(Row::Header(_, Some(saved))) if (a.clear_slot(&r).left..a.clear_slot(&r).right).contains(&x) => Some(*saved),
        _ => None,
    })
    .flatten()
}

unsafe extern "system" fn list_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let clear = clear_at(h, lp);
            if let Some(saved) = clear.filter(|_| msg == WM_LBUTTONDOWN) {
                clear_saved(saved);
            }
            let hit = SendMessageW(h, LB_ITEMFROMPOINT, 0, lp) as usize;
            let index = loword(hit) as i32;
            if hiword(hit) == 0 && clear.is_none() {
                let x = loword(lp as usize) as i16 as i32;
                let mut r: RECT = zeroed();
                SendMessageW(h, LB_GETITEMRECT, index as usize, &mut r as *mut RECT as LPARAM);
                let on_star = with(|a| {
                    let star = a.star_slot(&r);
                    a.star_visible(index) && (star.left..star.right).contains(&x)
                }) == Some(true);
                // A double click on a star would undo its first click.
                if on_star && msg == WM_LBUTTONDOWN {
                    toggle_star(index);
                } else if !on_star && with(|a| a.selectable(index)) == Some(true) {
                    // A click shows the word; a double click copies it, as Enter does.
                    set_selection(Some(index));
                    if msg == WM_LBUTTONDBLCLK {
                        copy_selected();
                    }
                }
            }
            if let Some((_, edit, _)) = app_hwnds() {
                SetFocus(edit);
            }
            0
        }
        WM_MOUSEWHEEL if loword(wp) & MK_CONTROL_KEY != 0 => {
            set_text_size((hiword(wp) as i16).signum() as i32);
            0
        }
        WM_SETCURSOR if loword(lp as usize) as u32 == HTCLIENT => {
            let mut at: POINT = zeroed();
            GetCursorPos(&mut at);
            ScreenToClient(h, &mut at);
            let at = ((at.y as u16 as usize) << 16 | at.x as u16 as usize) as LPARAM;
            if clear_at(h, at).is_some() {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                1
            } else {
                DefSubclassProc(h, msg, wp, lp)
            }
        }
        WM_SETFOCUS => {
            // Typing always goes to the search box.
            if let Some((main, _, _)) = app_hwnds() {
                PostMessageW(main, WM_APP_FOCUS, 0, 0);
            }
            DefSubclassProc(h, msg, wp, lp)
        }
        _ => DefSubclassProc(h, msg, wp, lp),
    }
}

unsafe extern "system" fn wnd_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            relayout();
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(h, &mut ps);
            with(|a| a.paint(hdc));
            EndPaint(h, &ps);
            0
        }
        WM_PRINTCLIENT => {
            with(|a| a.paint(wp as HDC));
            0
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            SetBkColor(wp as HDC, WHITE);
            SetTextColor(wp as HDC, TEXT);
            GetStockObject(WHITE_BRUSH) as LRESULT
        }
        WM_DRAWITEM => {
            let d = &*(lp as *const DRAWITEMSTRUCT);
            with(|a| a.draw_item(d));
            1
        }
        WM_COMMAND => {
            if hiword(wp) == EN_CHANGE as usize {
                refresh(false);
            }
            0
        }
        WM_SETFOCUS | WM_APP_FOCUS => {
            if let Some((_, edit, _)) = app_hwnds() {
                SetFocus(edit);
            }
            0
        }
        WM_APP_SHOW => {
            bring_up(h);
            0
        }
        // The mouse's back button, from whichever window was under the pointer.
        WM_APPCOMMAND if (hiword(lp as usize) as u32 & !FAPPCOMMAND_MASK) == APPCOMMAND_BROWSER_BACKWARD => {
            go_back();
            1
        }
        WM_HOTKEY => {
            if IsWindowVisible(h) != 0 && IsIconic(h) == 0 && GetForegroundWindow() == h {
                minimize(h);
            } else {
                bring_up(h);
            }
            0
        }
        WM_APP_TRAY => {
            // Version 4 callbacks: the event in the low word, the anchor point in wParam.
            match loword(lp as usize) as u32 {
                NIN_SELECT | NIN_KEYSELECT => bring_up(h),
                WM_CONTEXTMENU => tray_menu(h, loword(wp) as i16 as i32, hiword(wp) as i16 as i32),
                _ => {}
            }
            0
        }
        WM_SYSCOMMAND => match wp & 0xFFF0 {
            c if c == SC_MINIMIZE as usize && TRAY.load(Relaxed) => {
                minimize(h);
                0
            }
            IDM_ON_TOP => {
                toggle_on_top();
                0
            }
            IDM_LARGER => {
                set_text_size(1);
                0
            }
            IDM_SMALLER => {
                set_text_size(-1);
                0
            }
            IDM_DATA => {
                open_data_folder();
                0
            }
            IDM_ABOUT => {
                show_about();
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        },
        WM_DPICHANGED => {
            let dpi = loword(wp) as u32;
            with(|a| {
                a.dpi = dpi;
                a.refont();
            });
            apply_fonts();
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            relayout();
            0
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(h).max(96);
            let info = &mut *(lp as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT { x: scale(340, dpi), y: scale(420, dpi) };
            0
        }
        WM_DESTROY => {
            with(|a| {
                let _ = a.settings().save(&a.store);
            });
            remove_tray(h);
            APP.with(|a| a.borrow_mut().take());
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(Relaxed) => {
            add_tray(h);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// Creates the window, hidden, with the word list loaded and the user's
/// favourites, recent words and settings read from `store`.
unsafe fn create(entries: Vec<Entry>, store: Store) -> HWND {
    let inst = GetModuleHandleW(null());
    let class = wide(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: inst,
        hIcon: LoadIconW(inst, 1 as _),
        // The small icon is its own frame, not the 32 px one scaled down.
        hIconSm: {
            let mut small = null_mut();
            LoadIconMetric(inst, 1 as _, LIM_SMALL, &mut small);
            small
        },
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    RegisterClassExW(&wc);
    let detail_class = wide(DETAIL_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        // Double clicks arrive as such, so the second click doesn't look up again.
        style: CS_DBLCLKS,
        lpfnWndProc: Some(detail_proc),
        hInstance: inst,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: detail_class.as_ptr(),
        ..zeroed()
    };
    RegisterClassExW(&wc);

    let settings = Settings::read(&store);
    // Only where a screen still is: a monitor may have been unplugged since. A window
    // saved for the old layout opens once at the new default size instead.
    let saved = settings
        .window
        .filter(|_| settings.layout >= LAYOUT)
        .map(|[l, t, r, b]| rect(l, t, r, b))
        .filter(|r| !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_null());
    let style = (WS_OVERLAPPEDWINDOW & !WS_MAXIMIZEBOX) | WS_CLIPCHILDREN;
    // Created where it was, so it starts with that screen's scaling.
    let (x, y, w, h) = match saved {
        Some(r) => (r.left, r.top, r.right - r.left, r.bottom - r.top),
        None => (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT),
    };
    let main = CreateWindowExW(0, class.as_ptr(), wide(TITLE).as_ptr(), style, x, y, w, h, null_mut(), null_mut(), inst, null());
    let child = |class: &str, style: u32, id: isize| {
        CreateWindowExW(0, wide(class).as_ptr(), null(), WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, main, id as HMENU, inst, null())
    };
    let edit = child("EDIT", ES_AUTOHSCROLL as u32, 1);
    let list = child("LISTBOX", WS_VSCROLL | (LBS_OWNERDRAWFIXED | LBS_NODATA | LBS_NOINTEGRALHEIGHT) as u32, 2);
    let detail = child(DETAIL_CLASS, 0, 3);
    SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    SetWindowSubclass(list, Some(list_proc), 1, 0);
    SendMessageW(edit, EM_SETCUEBANNER, 1, wide("Type Myanmar or English").as_ptr() as LPARAM);

    let menu = GetSystemMenu(main, 0);
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, IDM_ON_TOP, wide("Always on top\tCtrl+T").as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_LARGER, wide("Larger text\tCtrl++").as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_SMALLER, wide("Smaller text\tCtrl+-").as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_DATA, wide("Open data folder").as_ptr());
    AppendMenuW(menu, MF_STRING, IDM_ABOUT, wide("About\tF1").as_ptr());

    let dpi = GetDpiForWindow(main).max(96);
    let myanmar_face = if font_installed("Pyidaungsu") { "Pyidaungsu" } else { "Myanmar Text" };
    let icon_face = if font_installed("Segoe Fluent Icons") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" };
    let (fonts, m) = App::make_fonts(dpi, settings.text_size, myanmar_face, icon_face);
    let mut app = App {
        main,
        edit,
        list,
        detail,
        detail_scroll: 0,
        detail_height: 0,
        about: false,
        spans: RefCell::new(Vec::new()),
        sense_rows: RefCell::new(Vec::new()),
        hover: None,
        back: Vec::new(),
        dpi,
        text_size: settings.text_size,
        on_top: settings.on_top,
        myanmar_face,
        icon_face,
        fonts,
        m,
        favourites: store.lines(FAVOURITES),
        recent: store.lines(RECENT),
        store,
        entries,
        by_word: HashMap::new(),
        query: String::new(),
        rows: Vec::new(),
        selected: -1,
        status: say(""),
        voice: None,
    };
    app.index_words();
    let (favourites, recent) = (std::mem::take(&mut app.favourites), std::mem::take(&mut app.recent));
    app.favourites = app.canonical(favourites);
    app.recent = app.canonical(recent);
    APP.with(|a| *a.borrow_mut() = Some(app));
    apply_fonts();

    match saved {
        Some(r) => {
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            wp.showCmd = SW_HIDE as u32;
            wp.rcNormalPosition = r;
            SetWindowPlacement(main, &wp);
        }
        None => {
            let mut r = rect(0, 0, scale(880, dpi), scale(620, dpi));
            AdjustWindowRectExForDpi(&mut r, style, 0, 0, dpi);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let mut work: RECT = zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as _, 0);
            let x = work.left + (work.right - work.left - w) / 2;
            let y = work.top + (work.bottom - work.top - h) / 2;
            SetWindowPos(main, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    relayout();
    apply_on_top(main, settings.on_top);
    refresh(false);
    main
}

fn main() {
    unsafe {
        // One window: opening the app again brings up the one already running.
        let _single = CreateMutexW(null(), 0, wide("Local\\EnglishMyanmarDictionary").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(wide(CLASS).as_ptr(), null());
            if !other.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(other, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(other, WM_APP_SHOW, 0, 0);
            }
            return;
        }

        let main = create(words::embedded(), Store::appdata());
        ShowWindow(main, SW_SHOW);
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
        add_tray(main);
        if RegisterHotKey(main, HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'D' as u32) == 0 {
            tell(say(format!("{HOTKEY_NAME} is taken by another app")));
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn pump() {
        let mut msg: MSG = zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe fn type_text(text: &str) {
        let edit = with(|a| a.edit).unwrap();
        SetWindowTextW(edit, wide(text).as_ptr());
    }

    unsafe fn selected_word() -> Option<String> {
        let row = selection();
        with(|a| a.entry_at(row).map(|e| a.entries[e].word.to_string())).flatten()
    }

    /// Group headings without their counts.
    unsafe fn headers() -> Vec<String> {
        with(|a| {
            let names = a.rows.iter().filter_map(|r| if let Row::Header(h, _) = r { h.split("  \u{00B7}  ").next() } else { None });
            names.map(str::to_string).collect()
        })
        .unwrap()
    }

    unsafe fn resize(main: HWND, width: i32, height: i32) {
        let dpi = with(|a| a.dpi).unwrap();
        SetWindowPos(main, null_mut(), 0, 0, scale(width, dpi), scale(height, dpi), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }

    /// Where `child` sits in the main window.
    unsafe fn placed(main: HWND, child: HWND) -> RECT {
        let mut r: RECT = zeroed();
        GetWindowRect(child, &mut r);
        let mut p = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
        ScreenToClient(main, &mut p[0]);
        ScreenToClient(main, &mut p[1]);
        rect(p[0].x, p[0].y, p[1].x, p[1].y)
    }

    fn lparam(x: i32, y: i32) -> LPARAM {
        ((y as u16 as usize) << 16 | x as u16 as usize) as LPARAM
    }

    /// Draws the hidden window into a bitmap and saves it as a .bmp.
    unsafe fn snapshot(main: HWND, path: &str) {
        let mut c: RECT = zeroed();
        GetClientRect(main, &mut c);
        let (w, h) = (c.right, c.bottom);
        let screen = GetDC(null_mut());
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp);
        SendMessageW(main, WM_PRINTCLIENT, mem as WPARAM, (PRF_CLIENT | PRF_ERASEBKGND) as LPARAM);
        // Children draw themselves at their own position.
        for child in with(|a| [a.edit, a.list, a.detail]).unwrap() {
            let mut r: RECT = zeroed();
            GetWindowRect(child, &mut r);
            let mut p = POINT { x: r.left, y: r.top };
            ScreenToClient(main, &mut p);
            let saved = SaveDC(mem);
            SetViewportOrgEx(mem, p.x, p.y, null_mut());
            IntersectClipRect(mem, 0, 0, r.right - r.left, r.bottom - r.top);
            SendMessageW(child, WM_PRINT, mem as WPARAM, (PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND) as LPARAM);
            RestoreDC(mem, saved);
        }
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        SelectObject(mem, old);
        GetDIBits(mem, bmp, 0, h as u32, pixels.as_mut_ptr() as _, &mut info, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen);

        let mut file = Vec::new();
        let data_at = 14 + 40;
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&((data_at + pixels.len()) as u32).to_le_bytes());
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(&(data_at as u32).to_le_bytes());
        file.extend_from_slice(&40u32.to_le_bytes());
        file.extend_from_slice(&w.to_le_bytes());
        file.extend_from_slice(&(-h).to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&32u16.to_le_bytes());
        file.extend_from_slice(&[0u8; 24]);
        file.extend_from_slice(&pixels);
        std::fs::write(path, file).unwrap();
    }

    #[test]
    #[ignore = "writes pictures of the window for a person to look at"]
    fn snapshots() {
        let dir = std::env::var("SNAPSHOT_DIR").unwrap_or_else(|_| ".".into());
        let store = store::scratch("snapshots");
        store.save(FAVOURITES, &["ဝမ်း".into(), "မျက်နှာပျက်".into(), "ယုံကြည်".into()]).unwrap();
        store.save(RECENT, &["မျက်နှာကြက်".into(), "ဆို့".into()]).unwrap();
        unsafe {
            let main = create(words::embedded(), store);
            for (name, query) in [
                ("1-home", ""),
                ("2-myanmar", "မျက်နှာ"),
                ("3-english", "face"),
                ("4-suggest", "ရုံကြည်"),
                ("5-none", "qwxz"),
                ("8-good", "good"),
                ("9-pattern", "good at"),
            ] {
                type_text(query);
                pump();
                snapshot(main, &format!("{dir}/{name}.bmp"));
            }
            type_text("good");
            let detail = with(|a| a.detail).unwrap();
            SendMessageW(detail, WM_VSCROLL, SB_PAGEDOWN as usize, 0);
            pump();
            snapshot(main, &format!("{dir}/8-good-scrolled.bmp"));
            SendMessageW(detail, WM_VSCROLL, SB_BOTTOM as usize, 0);
            pump();
            snapshot(main, &format!("{dir}/8-good-bottom.bmp"));
            type_text("မျက်နှာ");
            for _ in 0..4 {
                step(1);
            }
            pump();
            snapshot(main, &format!("{dir}/6-stepped.bmp"));
            type_text("face");
            set_text_size(1);
            set_text_size(1);
            set_text_size(1);
            toggle_on_top();
            pump();
            snapshot(main, &format!("{dir}/7-larger-on-top.bmp"));
            set_text_size(0);
            toggle_on_top();
            type_text("good");
            let hovered = with(|a| a.spans.borrow().iter().position(|s| matches!(&s.action, Action::Search(t) if t == "ကျွမ်းကျင်လိမ္မာသော"))).unwrap();
            with(|a| a.hover = hovered);
            InvalidateRect(detail, null(), 0);
            pump();
            snapshot(main, &format!("{dir}/11-hover.bmp"));
            show_about();
            pump();
            snapshot(main, &format!("{dir}/12-about.bmp"));
            SendMessageW(detail, WM_VSCROLL, SB_PAGEDOWN as usize, 0);
            pump();
            snapshot(main, &format!("{dir}/12-about-2.bmp"));
            SendMessageW(detail, WM_VSCROLL, SB_BOTTOM as usize, 0);
            pump();
            snapshot(main, &format!("{dir}/12-about-3.bmp"));
            // Wiktionary: a word it fills, then one it adds to, with Myanmar inside its glosses.
            for (name, query) in [
                ("16-meaning-not-note", "telly"),
                ("17-tall-aa", "သက္ကရာဇ်"),
                ("18-saidict", "ခြေသလုံး"),
                ("19-wordnet", "zinnia"),
                ("21-definitions", "sibilant"),
                ("22-definitions-face", "face"),
                ("23-definitions-only", "this week"),
                ("24-form", "went"),
                ("25-form-and-senses", "better"),
                ("26-myanmar-definitions", "ရုပ်ရှင်ရုံ"),
                ("27-phrases", "bay"),
                ("28-opposites", "far"),
                ("20-made-of", "ပန်းရည်"),
                ("13-wiktionary", "ကုန်ကား"),
                ("14-wiktionary-letter", "က"),
                ("15-wiktionary-more", "မ"),
            ] {
                type_text(query);
                pump();
                snapshot(main, &format!("{dir}/{name}.bmp"));
            }
            for name in ["15-wiktionary-more-2", "15-wiktionary-more-3"] {
                SendMessageW(detail, WM_VSCROLL, SB_PAGEDOWN as usize, 0);
                pump();
                snapshot(main, &format!("{dir}/{name}.bmp"));
            }
            resize(main, 460, 660);
            type_text("good");
            pump();
            snapshot(main, &format!("{dir}/10-narrow.bmp"));
            DestroyWindow(main);
        }
    }

    #[test]
    fn stepping_skips_headings_and_the_detail_follows() {
        unsafe {
            let main = create(words::embedded(), store::scratch("stepping"));
            type_text("မျက်နှာ");
            assert_eq!(headers(), vec!["Starts with", "Contains"]);
            let (rows, words) = with(|a| (a.rows.len(), (0..a.rows.len() as i32).filter(|&i| a.selectable(i)).count())).unwrap();
            let mut seen = vec![selection()];
            for _ in 0..rows {
                step(1);
                assert_eq!(with(|a| a.selected).unwrap(), selection(), "the detail pane shows the selected row");
                if selection() != *seen.last().unwrap() {
                    seen.push(selection());
                }
            }
            assert_eq!(seen.len(), words, "every word reached once, in order");
            assert!(seen.windows(2).all(|p| p[0] < p[1]));
            step(-1000);
            assert_eq!(selection(), seen[0]);
            DestroyWindow(main);
        }
    }

    #[test]
    fn english_search_lists_english_words_then_myanmar_words() {
        unsafe {
            let main = create(words::embedded(), store::scratch("english"));
            type_text("lose face");
            assert_eq!(headers(), vec!["English", "Myanmar"]);
            assert!(with(|a| matches!(&a.rows[0], Row::Header(h, _) if h == "English  \u{00B7}  1")).unwrap(), "headings count their words");
            assert_eq!(selected_word().as_deref(), Some("lose face"), "the English headword spelled as typed");
            let myanmar = with(|a| a.rows.iter().any(|r| matches!(r, Row::Word { entry, .. } if a.entries[*entry].word == "မျက်နှာပျက်")));
            assert_eq!(myanmar, Some(true), "the Myanmar word whose meaning matched");
            type_text("qwxz");
            let banner = with(|a| matches!(a.rows.first(), Some(Row::Banner("No word with that meaning")))).unwrap();
            assert!(banner);
            assert_eq!(with(|a| a.selected).unwrap(), -1, "nothing selected, so the detail pane says so");
            DestroyWindow(main);
        }
    }

    #[test]
    fn myanmar_lines_break_at_spaces_and_never_inside_a_syllable() {
        unsafe {
            let hdc = CreateCompatibleDC(null_mut());
            let face = if font_installed("Pyidaungsu") { "Pyidaungsu" } else { "Myanmar Text" };
            let f = font(face, 20);
            SelectObject(hdc, f);
            // Long words with no spaces, closed syllables (င်း) and a stacked letter (ဏ္ဍ).
            let text = utf16("ကောင်းသော၊ သင့်တော်သော ရင်ဆိုင်ရသည်၊ မျက်နှာပြင်ရင်ဆိုင်ရသည် ကဏ္ဍအလိုက်ခွဲခြားထားသည် good");
            let breaks = |p: usize| text[p] == SPACE || can_break_inside(&text, p);
            for width in (40..500).step_by(3) {
                let lines = wrap(hdc, &text, width);
                assert!(!lines.is_empty());
                let mut covered = 0;
                for &(a, b) in &lines {
                    assert!(text[covered..a].iter().all(|&c| c == SPACE), "nothing dropped between lines at {width}");
                    assert!(a == 0 || text[a - 1] == SPACE || can_break_inside(&text, a), "line at {a} starts inside a syllable at {width}");
                    let start = String::from_utf16_lossy(&text[a..b]);
                    assert!(!words::is_mark(text[a] as u32) && !start.starts_with("င်") && !start.starts_with('ဍ'), "{start} at {width}");
                    assert!(extent(hdc, &text[a..b]) <= width || !(a + 1..b).any(breaks), "line {a}..{b} too wide at {width}");
                    covered = b;
                }
                assert_eq!(covered, text.len());
            }
            // Where two words fit, the break is the space between them, not a syllable.
            let first = utf16("ကောင်းသော၊ သင့်တော်သော");
            let lines = wrap(hdc, &text, extent(hdc, &first) + 4);
            assert_eq!(lines[0], (0, first.len()));
            DeleteObject(f);
            DeleteDC(hdc);
        }
    }

    #[test]
    fn long_meanings_scroll_in_the_detail_pane() {
        unsafe {
            let main = create(words::embedded(), store::scratch("detail"));
            let detail = with(|a| a.detail).unwrap();
            let has_bar = || GetWindowLongW(detail, GWL_STYLE) as u32 & WS_VSCROLL != 0;
            let scroll = || with(|a| a.detail_scroll).unwrap();
            type_text("good");
            assert_eq!(selected_word().as_deref(), Some("good"));
            let mut c: RECT = zeroed();
            GetClientRect(detail, &mut c);
            let height = with(|a| a.detail_height).unwrap();
            assert!(height > c.bottom, "good's meanings, examples and synonyms run long: {height} in {}", c.bottom);
            assert!(has_bar());
            let down = ((-(WHEEL_DELTA as i32)) as u16 as usize) << 16;
            SendMessageW(detail, WM_MOUSEWHEEL, down, 0);
            assert!(scroll() > 0, "the wheel scrolls it");
            SendMessageW(detail, WM_VSCROLL, SB_BOTTOM as usize, 0);
            assert_eq!(scroll(), height - c.bottom, "no further than the end");
            step(1);
            assert_eq!(scroll(), 0, "the next word starts at the top");
            type_text("မျက်နှာကြက်");
            assert!(!has_bar(), "a short meaning needs no scroll bar");
            assert_eq!(scroll(), 0);
            DestroyWindow(main);
        }
    }

    #[test]
    fn list_and_definition_sit_side_by_side_unless_the_window_is_narrow() {
        unsafe {
            let main = create(words::embedded(), store::scratch("layout"));
            let (list, detail) = with(|a| (a.list, a.detail)).unwrap();
            let (l, d) = (placed(main, list), placed(main, detail));
            assert_eq!(d.left, l.right + 1, "a one-pixel line between them");
            assert_eq!((d.top, d.bottom), (l.top, l.bottom), "the definition gets the full height");
            resize(main, 460, 660);
            let (l, d) = (placed(main, list), placed(main, detail));
            assert_eq!(d.top, l.bottom + 1, "narrow: the list sits above");
            assert_eq!((d.left, d.right), (l.left, l.right));
            DestroyWindow(main);
        }
    }

    #[test]
    fn a_click_shows_a_word_without_copying_it() {
        unsafe {
            let main = create(words::embedded(), store::scratch("click"));
            let list = with(|a| a.list).unwrap();
            type_text("good");
            let row = with(|a| (0..a.rows.len() as i32).filter(|&i| a.selectable(i)).nth(2)).unwrap().unwrap();
            let mut r: RECT = zeroed();
            SendMessageW(list, LB_GETITEMRECT, row as usize, &mut r as *mut RECT as LPARAM);
            SendMessageW(list, WM_LBUTTONDOWN, 0, lparam(r.left + 20, (r.top + r.bottom) / 2));
            assert_eq!((selection(), with(|a| a.selected).unwrap()), (row, row), "the definition shows it");
            assert!(with(|a| a.recent.is_empty()).unwrap(), "nothing copied, so nothing in recent");
            DestroyWindow(main);
        }
    }

    /// Where the detail pane drew the span that looks up `item`, in its client area.
    unsafe fn span_rect(item: &str) -> RECT {
        let r = with(|a| a.spans.borrow().iter().find(|s| matches!(&s.action, Action::Search(t) if t == item)).map(|s| s.rects[0]));
        let mut r = r.flatten().unwrap_or_else(|| panic!("no span for {item}"));
        let scroll = with(|a| a.detail_scroll).unwrap();
        r.top -= scroll;
        r.bottom -= scroll;
        r
    }

    fn middle(r: &RECT) -> LPARAM {
        lparam((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    }

    #[test]
    fn clicking_a_meaning_or_a_synonym_looks_it_up() {
        unsafe {
            let main = create(words::embedded(), store::scratch("look-up"));
            let (edit, detail) = with(|a| (a.edit, a.detail)).unwrap();
            type_text("good");
            SendMessageW(detail, WM_LBUTTONDOWN, 0, middle(&span_rect("ကောင်းသော")));
            assert_eq!(text_of(edit), "ကောင်း", "the meaning without its ending");
            assert_eq!(selected_word().as_deref(), Some("ကောင်း"));
            // The second click of a double click lands on the new word's meanings.
            SendMessageW(detail, WM_LBUTTONDBLCLK, 0, middle(&span_rect("fine")));
            assert_eq!(text_of(edit), "ကောင်း", "a double click looks up once");

            type_text("good");
            SendMessageW(detail, WM_VSCROLL, SB_BOTTOM as usize, 0);
            SendMessageW(detail, WM_LBUTTONDOWN, 0, middle(&span_rect("estimable")));
            assert_eq!(selected_word().as_deref(), Some("estimable"), "a synonym, scrolled into view");
            assert_eq!(with(|a| a.detail_scroll).unwrap(), 0, "the new word from its top");
            DestroyWindow(main);
        }
    }

    #[test]
    fn a_word_with_no_english_links_the_words_it_is_made_of() {
        unsafe {
            let main = create(words::embedded(), store::scratch("made-of"));
            let detail = with(|a| a.detail).unwrap();
            type_text("ပန်းရည်");
            assert_eq!(selected_word().as_deref(), Some("ပန်းရည်"));
            SendMessageW(detail, WM_LBUTTONDOWN, 0, middle(&span_rect("ရည်")));
            assert_eq!(selected_word().as_deref(), Some("ရည်"));
            DestroyWindow(main);
        }
    }

    #[test]
    fn copy_gives_the_whole_entry_or_the_meaning_under_the_pointer() {
        unsafe {
            let main = create(words::embedded(), store::scratch("copy"));
            type_text("well-oiled");
            assert_eq!(selected_word().as_deref(), Some("well-oiled"));
            let text = with(|a| a.entry_at(a.selected).map(|i| entry_text(a.entries[i].word, true, &a.entries[i].details())));
            let text = text.flatten().unwrap();
            for line in ["well-oiled", "1. ချောမွေ့စွာ လည်ပတ်နေသော၊ အဆင်ပြေချောမွေ့သော", "   (of an organization or system) running smoothly and efficiently", "3. informal", "   drunk", "   ပါတီပြီးခါနီးမှာ သူ တော်တော် အရက်မူးနေပြီ။"] {
                assert!(text.lines().any(|l| l == line), "{line:?} in {text}");
            }
            // A right-click on a meaning offers to copy its sense.
            let at = middle(&span_rect("ဆီလိမ်းထားသော"));
            let k = with(|a| a.sense_at(POINT { x: loword(at as usize) as i16 as i32, y: hiword(at as usize) as i16 as i32 })).flatten().unwrap();
            let lines = with(|a| sense_lines(&a.entries[a.entry_at(a.selected).unwrap()].details().senses[k], true)).unwrap();
            assert_eq!(lines[0], "ဆီလိမ်းထားသော၊ ဆီထည့်ထားသော");
            assert_eq!(lines[1], "covered or treated with oil so that it moves easily");
            DestroyWindow(main);
        }
    }

    /// Clicks the first meaning in the detail pane and returns what it looked up.
    unsafe fn click_first_meaning() -> String {
        let detail = with(|a| a.detail).unwrap();
        let first = with(|a| a.spans.borrow().iter().find_map(|s| if let Action::Search(t) = &s.action { Some(t.clone()) } else { None }));
        let item = first.flatten().unwrap();
        SendMessageW(detail, WM_LBUTTONDOWN, 0, middle(&span_rect(&item)));
        item
    }

    #[test]
    fn back_returns_to_the_search_and_word_before_each_look_up() {
        unsafe {
            let main = create(words::embedded(), store::scratch("back"));
            let edit = with(|a| a.edit).unwrap();
            let alt_left = || SendMessageW(edit, WM_SYSKEYDOWN, VK_LEFT as usize, 1 << 29);
            type_text("good");
            step(1);
            let picked = selected_word();
            assert!(picked.is_some() && picked.as_deref() != Some("good"), "not the first match");
            click_first_meaning();
            let first = text_of(edit);
            assert_ne!(first, "good");
            click_first_meaning();
            assert_ne!(text_of(edit), first, "two look-ups deep");

            alt_left();
            assert_eq!(text_of(edit), first);
            alt_left();
            assert_eq!((text_of(edit).as_str(), selected_word()), ("good", picked), "the word that was picked, not the first match");
            alt_left();
            assert_eq!(text_of(edit), "good", "nothing further back");

            // The mouse's back button.
            click_first_meaning();
            SendMessageW(main, WM_APPCOMMAND, edit as WPARAM, ((APPCOMMAND_BROWSER_BACKWARD as usize) << 16) as LPARAM);
            assert_eq!(text_of(edit), "good");
            DestroyWindow(main);
        }
    }

    #[test]
    fn the_pointer_underlines_what_it_would_look_up() {
        unsafe {
            let main = create(words::embedded(), store::scratch("hover"));
            let detail = with(|a| a.detail).unwrap();
            type_text("good");
            let r = span_rect("လိမ္မာသော");
            SendMessageW(detail, WM_MOUSEMOVE, 0, middle(&r));
            let over = with(|a| a.hover.map(|i| matches!(&a.spans.borrow()[i].action, Action::Search(t) if t == "လိမ္မာသော"))).unwrap();
            assert_eq!(over, Some(true));
            SendMessageW(detail, WM_MOUSEMOVE, 0, lparam(2, 2));
            assert_eq!(with(|a| a.hover).unwrap(), None, "nothing to look up in the margin");
            DestroyWindow(main);
        }
    }

    #[test]
    fn a_note_is_one_bracket_from_start_to_end() {
        assert!(is_note("(ချီးကျူးစကား)"));
        assert!(is_note("(used with မ (ma.) to form a negative imperative)"));
        assert!(!is_note("(colloquial) inner parts (of clock, radio, etc.)"));
        assert!(!is_note("(ဗြိတိန်) ရုပ်မြင်သံကြား (အတိုကောက်)"));
        assert!(!is_note("face"));
    }

    #[test]
    fn f1_shows_the_sources_and_their_licences() {
        unsafe {
            let main = create(words::embedded(), store::scratch("about"));
            let (edit, detail) = with(|a| (a.edit, a.detail)).unwrap();
            type_text("good");
            SendMessageW(edit, WM_KEYDOWN, VK_F1 as usize, 0);
            assert_eq!(with(|a| (a.about, a.selected)).unwrap(), (true, -1));
            let pages: Vec<&str> =
                with(|a| a.spans.borrow().iter().filter_map(|s| if let Action::Open(u) = s.action { Some(u) } else { None }).collect()).unwrap();
            assert_eq!(pages.len(), 8);
            assert!(pages.iter().any(|p| p.contains("aungkokomm/EnglishMyanmar")));
            assert!(pages.iter().any(|p| p.contains("aungkokomm")) && pages.iter().any(|p| p.contains("myordbok")) && pages.iter().any(|p| p.contains("wordnet")));
            assert!(pages.iter().any(|p| p.contains("wordfreq")) && pages.iter().any(|p| p.contains("cmudict")));
            assert!(pages.iter().any(|p| p.contains("kaikki")) && pages.iter().any(|p| p.contains("Rabbit")));
            for name in ["AKK", "MyOrdbok", "mymr-lang-resources", "WordNet", "wordfreq", "Wiktionary", "SaiDict"] {
                assert!(SOURCES.iter().any(|s| s.0.contains(name)), "{name} is credited");
            }
            assert!(WORDNET_LICENCE.contains(&"WordNet 3.0 Copyright 2006 by Princeton University. All rights reserved."));
            let mut c: RECT = zeroed();
            GetClientRect(detail, &mut c);
            assert!(with(|a| a.detail_height).unwrap() > c.bottom, "the licences scroll");
            type_text("face");
            assert!(!with(|a| a.about).unwrap(), "typing goes back to the words");
            DestroyWindow(main);
        }
    }

    #[test]
    fn recent_words_and_favourites_can_be_cleared() {
        unsafe {
            let store = store::scratch("clear");
            let dir = store.dir.clone();
            store.save(FAVOURITES, &["ဝမ်း".into()]).unwrap();
            store.save(RECENT, &["ဆို့".into()]).unwrap();
            let main = create(words::embedded(), store);
            let list = with(|a| a.list).unwrap();
            assert_eq!(headers(), vec!["Favourites", "Recent"]);
            // Each heading's Clear button is at its right.
            for (row, saved) in [(0, Saved::Favourites), (2, Saved::Recent)] {
                let mut r: RECT = zeroed();
                SendMessageW(list, LB_GETITEMRECT, row, &mut r as *mut RECT as LPARAM);
                let slot = with(|a| a.clear_slot(&r)).unwrap();
                assert_eq!(clear_at(list, lparam(slot.right - 4, (r.top + r.bottom) / 2)), Some(saved));
                assert_eq!(clear_at(list, lparam(r.left + 20, (r.top + r.bottom) / 2)), None, "not on the heading's name");
            }
            with(|a| a.clear(Saved::Recent));
            refresh(false);
            assert_eq!(headers(), vec!["Favourites"]);
            assert_eq!(std::fs::read_to_string(dir.join(RECENT)).unwrap(), "");
            with(|a| a.clear(Saved::Favourites));
            refresh(false);
            assert!(headers().is_empty());
            assert_eq!(std::fs::read_to_string(dir.join(FAVOURITES)).unwrap(), "");
            DestroyWindow(main);
        }
    }

    #[test]
    fn the_star_beside_the_headword_stars_the_word() {
        unsafe {
            let store = store::scratch("detail-star");
            let file = store.dir.join(FAVOURITES);
            let main = create(words::embedded(), store);
            let detail = with(|a| a.detail).unwrap();
            type_text("good");
            let mut c: RECT = zeroed();
            GetClientRect(detail, &mut c);
            let [copy, star, speak] = with(|a| a.detail_icons(c.right, 0)).unwrap();
            assert!(speak.left < speak.right && speak.right <= copy.left && copy.right <= star.left && star.right <= c.right);
            // a Myanmar word has nothing to read aloud: no speaker to click
            type_text("ဝမ်း");
            let [_, _, none] = with(|a| a.detail_icons(c.right, 0)).unwrap();
            assert_eq!(none.left, none.right);
            type_text("good");
            SendMessageW(detail, WM_LBUTTONDOWN, 0, lparam((star.left + star.right) / 2, (star.top + star.bottom) / 2));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "good\n");
            assert!(with(|a| a.is_favourite(a.entry_at(a.selected).unwrap())).unwrap());
            // Below the buttons is the definition, not a button.
            SendMessageW(detail, WM_LBUTTONDOWN, 0, lparam(star.left, star.bottom + 40));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "good\n");
            DestroyWindow(main);
        }
    }

    #[test]
    fn favourites_are_saved_and_shown_when_the_box_is_empty() {
        unsafe {
            let store = store::scratch("favourites");
            let file = store.dir.join(FAVOURITES);
            let main = create(words::embedded(), store);
            assert!(headers().is_empty());
            type_text("ဝမ်း");
            toggle_star(selection());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "ဝမ်း\n");
            type_text("");
            assert_eq!(headers(), vec!["Favourites"]);
            assert_eq!(selected_word().as_deref(), Some("ဝမ်း"));
            assert!(with(|a| a.status.text.contains("1 favourite")).unwrap());
            toggle_star(selection());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
            assert!(headers().is_empty());
            DestroyWindow(main);
        }
    }

    #[test]
    fn recent_copies_show_under_favourites() {
        unsafe {
            let main = create(words::embedded(), store::scratch("recent"));
            for word in ["ဆို့", "ဝမ်း", "ဆို့"] {
                type_text(word);
                let row = selection();
                let entry = with(|a| a.entry_at(row)).unwrap().unwrap();
                with(|a| a.record_recent(entry).unwrap());
            }
            type_text("");
            assert_eq!(headers(), vec!["Recent"]);
            assert_eq!(selected_word().as_deref(), Some("ဆို့"));
            let n = with(|a| a.rows.iter().filter(|r| matches!(r, Row::Word { .. })).count()).unwrap();
            assert_eq!(n, 2, "a word copied twice shows once");
            DestroyWindow(main);
        }
    }

    #[test]
    fn hand_typed_favourites_are_found() {
        unsafe {
            let store = store::scratch("hand-typed");
            store.save(FAVOURITES, &["ဝ\u{200B}မ်း".into(), "ဝမ်း".into(), "မရှိသောစကားလုံး".into()]).unwrap();
            let main = create(words::embedded(), store);
            assert_eq!(selected_word().as_deref(), Some("ဝမ်း"));
            let n = with(|a| a.rows.iter().filter(|r| matches!(r, Row::Word { .. })).count()).unwrap();
            assert_eq!(n, 1, "the same word twice shows once; an unknown word is skipped");
            DestroyWindow(main);
        }
    }

    #[test]
    fn settings_are_restored_and_saved_on_close() {
        unsafe {
            let store = store::scratch("app-settings");
            let dir = store.dir.clone();
            Settings { window: Some([100, 100, 700, 900]), on_top: true, text_size: 130, layout: LAYOUT }.save(&store).unwrap();
            let main = create(words::embedded(), store);
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(main, &mut wp);
            let r = wp.rcNormalPosition;
            assert_eq!([r.left, r.top, r.right, r.bottom], [100, 100, 700, 900]);
            assert_eq!(with(|a| (a.text_size, a.on_top)).unwrap(), (130, true));
            // Not WS_EX_TOPMOST: Windows makes a window topmost only for a process with
            // foreground rights, which an earlier test's hidden window can use up.
            let checked = GetMenuState(GetSystemMenu(main, 0), IDM_ON_TOP as u32, MF_BYCOMMAND) & MF_CHECKED != 0;
            assert!(checked, "Always on top is ticked");
            set_text_size(1);
            toggle_on_top();
            DestroyWindow(main);
            let s = Settings::read(&Store { dir });
            assert_eq!((s.window, s.on_top, s.text_size, s.layout), (Some([100, 100, 700, 900]), false, 140, LAYOUT));
        }
    }

    #[test]
    fn a_window_saved_for_the_old_layout_opens_at_the_new_size() {
        unsafe {
            let store = store::scratch("old-layout");
            // As 1.1.1 saved it: no layout line.
            store.save(store::SETTINGS, &["window=100,100,575,797".into(), "on_top=0".into(), "text_size=110".into()]).unwrap();
            let main = create(words::embedded(), store);
            let mut c: RECT = zeroed();
            GetClientRect(main, &mut c);
            let dpi = with(|a| a.dpi).unwrap();
            assert_eq!((c.right, c.bottom), (scale(880, dpi), scale(620, dpi)));
            assert_eq!(with(|a| a.text_size).unwrap(), 110, "the other settings still apply");
            DestroyWindow(main);
        }
    }

    #[test]
    fn text_size_stays_in_range() {
        unsafe {
            let main = create(words::embedded(), store::scratch("size"));
            for _ in 0..30 {
                set_text_size(1);
            }
            assert_eq!(with(|a| a.text_size).unwrap(), 200);
            for _ in 0..30 {
                set_text_size(-1);
            }
            assert_eq!(with(|a| a.text_size).unwrap(), 80);
            set_text_size(0);
            assert_eq!(with(|a| a.text_size).unwrap(), 100);
            DestroyWindow(main);
        }
    }
}
