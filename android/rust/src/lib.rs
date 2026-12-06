//! The dictionary as Android sees it: `src/words.rs`, the very same file the Windows
//! app uses, compiled into `libenglishmyanmar.so`, behind five JNI calls that speak
//! JSON. There is no second parser and no second ranking rule, so a search here finds
//! what a search on Windows finds.

#[path = "../../../src/words.rs"]
mod words;

use std::fmt::Write;
use std::sync::OnceLock;

use jni::objects::{JClass, JString};
use jni::sys::{jint, jstring};
use jni::JNIEnv;

/// Parsed once, on whichever thread calls first; `embedded()` decompresses the same
/// dictionary.bin the Windows exe carries.
fn entries() -> &'static [words::Entry] {
    static ENTRIES: OnceLock<Vec<words::Entry>> = OnceLock::new();
    ENTRIES.get_or_init(words::embedded)
}

fn text(env: &mut JNIEnv, value: JString) -> String {
    env.get_string(&value).map(String::from).unwrap_or_default()
}

fn reply(env: &mut JNIEnv, json: String) -> jstring {
    match env.new_string(json) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JSON string escaping: the dictionary holds tabs as separators only, but examples
/// can carry quotes, and Myanmar text is passed through as UTF-8.
fn quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn list(out: &mut String, items: &[&str]) {
    out.push('[');
    for (n, item) in items.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        quoted(out, item);
    }
    out.push(']');
}

fn groups(out: &mut String, pairs: &[(&str, Vec<&str>)]) {
    out.push('[');
    for (n, (pos, words)) in pairs.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push('[');
        quoted(out, pos);
        out.push(',');
        list(out, words);
        out.push(']');
    }
    out.push(']');
}

/// How many words the app has, for the empty screen and for warming the parse on a
/// background thread while the splash is up.
#[no_mangle]
pub extern "system" fn Java_com_aungkokomm_englishmyanmar_Dictionary_nativeCount(_env: JNIEnv, _class: JClass) -> jint {
    entries().len() as jint
}

#[no_mangle]
pub extern "system" fn Java_com_aungkokomm_englishmyanmar_Dictionary_nativeFind(env: JNIEnv, _class: JClass, value: JString) -> jint {
    let mut env = env;
    let q = text(&mut env, value);
    words::find(entries(), &q).map_or(-1, |i| i as jint)
}

/// `{"n": total, "hits": [...]}`, in the order the Windows list shows them.
#[no_mangle]
pub extern "system" fn Java_com_aungkokomm_englishmyanmar_Dictionary_nativeSearch(
    env: JNIEnv,
    _class: JClass,
    query: JString,
    limit: jint,
) -> jstring {
    let mut env = env;
    let q = text(&mut env, query);
    let hits = words::search(entries(), &q);
    let mut out = String::new();
    let _ = write!(out, "{{\"n\":{},\"hits\":[", hits.len());
    for (n, hit) in hits.iter().take(limit.max(0) as usize).enumerate() {
        if n > 0 {
            out.push(',');
        }
        let e = &entries()[hit.entry];
        let _ = write!(out, "{{\"i\":{},\"w\":", hit.entry);
        quoted(&mut out, e.word);
        let _ = write!(out, ",\"k\":\"{}\",\"g\":\"{}\",\"c\":{},\"m\":[", kind(e.kind), group(hit.group), e.common());
        for (n, &(a, b)) in hit.marks.iter().enumerate() {
            if n > 0 {
                out.push(',');
            }
            let _ = write!(out, "[{a},{b}]");
        }
        out.push_str("]}");
    }
    out.push_str("]}");
    reply(&mut env, out)
}

/// One entry as the detail screen shows it, with the captions already worded by the
/// same helpers the Windows app uses.
#[no_mangle]
pub extern "system" fn Java_com_aungkokomm_englishmyanmar_Dictionary_nativeDetails(
    env: JNIEnv,
    _class: JClass,
    index: jint,
) -> jstring {
    let mut env = env;
    let Some(e) = entries().get(index.max(0) as usize) else { return reply(&mut env, "null".into()) };
    let d = e.details();
    let english = e.kind == words::Kind::English;
    let mut out = String::new();
    let _ = write!(out, "{{\"i\":{},\"w\":", index);
    quoted(&mut out, e.word);
    let _ = write!(out, ",\"k\":\"{}\"", kind(e.kind));
    let _ = write!(out, ",\"pron\":");
    quoted(&mut out, d.pron);
    let common = if english && !e.word.contains(' ') { words::how_common(e.common()) } else { "" };
    let _ = write!(out, ",\"common\":");
    quoted(&mut out, common);
    let _ = write!(out, ",\"copy\":");
    quoted(&mut out, &words::entry_text(e.word, english, &d));

    out.push_str(",\"forms\":[");
    for (n, f) in d.forms.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push_str("{\"pos\":");
        quoted(&mut out, f.pos);
        out.push_str(",\"kind\":");
        quoted(&mut out, f.kind);
        out.push_str(",\"headword\":");
        quoted(&mut out, f.headword);
        out.push_str(",\"items\":");
        list(&mut out, &f.items);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"parts\":[");
    for (n, (part, meanings)) in d.parts.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push('[');
        quoted(&mut out, part);
        out.push(',');
        list(&mut out, meanings);
        out.push(']');
    }
    out.push(']');

    // Senses grouped as the desktop groups them: a run per source and part of speech,
    // numbered only where that run holds more than one.
    out.push_str(",\"groups\":[");
    let (mut start, mut n) = (0, 0);
    while start < d.senses.len() {
        let from = words::source(&d.senses[start]);
        let pos = d.senses[start].pos;
        let mut end = start + 1;
        while end < d.senses.len() && words::source(&d.senses[end]) == from && d.senses[end].pos == pos {
            end += 1;
        }
        if n > 0 {
            out.push(',');
        }
        n += 1;
        out.push_str("{\"title\":");
        quoted(&mut out, &words::group_name(from, pos));
        let numbered = end - start > 1;
        let _ = write!(out, ",\"numbered\":{},\"senses\":[", numbered);
        for (k, sense) in d.senses[start..end].iter().enumerate() {
            if k > 0 {
                out.push(',');
            }
            let (notes, meanings): (Vec<&str>, Vec<&str>) = sense.items.iter().partition(|i| words::is_note(i));
            out.push('{');
            let _ = write!(out, "\"n\":{}", if numbered { k + 1 } else { 0 });
            out.push_str(",\"pattern\":");
            quoted(&mut out, &words::sense_pattern(sense));
            out.push_str(",\"meanings\":");
            list(&mut out, &meanings);
            out.push_str(",\"notes\":");
            list(&mut out, &notes);
            let _ = write!(out, ",\"definition\":");
            quoted(&mut out, sense.written.as_ref().map_or("", |w| w.definition));
            out.push_str(",\"example\":");
            quoted(&mut out, sense.examples.first().copied().unwrap_or(""));
            out.push_str(",\"exampleMm\":");
            quoted(&mut out, sense.written.as_ref().map_or("", |w| w.example_mm));
            out.push_str(",\"more\":");
            let more = if sense.written.is_some() { &[][..] } else { &sense.examples[1.min(sense.examples.len())..] };
            list(&mut out, more);
            let _ = write!(out, ",\"wordnet\":{}}}", from == "WordNet");
        }
        out.push_str("]}");
        start = end;
    }
    out.push(']');

    out.push_str(",\"opposites\":");
    groups(&mut out, &d.antonyms);
    out.push_str(",\"synonyms\":");
    groups(&mut out, &d.synonyms);
    out.push_str(",\"phrases\":");
    list(&mut out, &d.phrases);
    out.push('}');
    reply(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_com_aungkokomm_englishmyanmar_Dictionary_nativeLookupForm(env: JNIEnv, _class: JClass, value: JString) -> jstring {
    let mut env = env;
    let item = text(&mut env, value);
    reply(&mut env, words::lookup_form(entries(), &item))
}

fn kind(k: words::Kind) -> &'static str {
    match k {
        words::Kind::Myanmar => "mm",
        words::Kind::English => "en",
    }
}

fn group(g: words::Group) -> &'static str {
    match g {
        words::Group::Starts => "starts",
        words::Group::Contains => "contains",
        words::Group::Suggest => "suggest",
        words::Group::English => "english",
        words::Group::Meaning => "meaning",
    }
}
