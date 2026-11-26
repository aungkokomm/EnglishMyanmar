"""Builds data/dictionary.txt, the word data the app embeds, from the sources in
data/ and myordbok/.

Usage, from the project folder:

    python tools/build_data.py

Sources:
    myordbok/docs/orth/common.csv          Myanmar word list (MyOrdbok)
    myordbok/assets/task/define/*/*.json   English senses of Myanmar words (MyOrdbok)
    data/mymr/words                        Myanmar word list (mymr-lang-resources)
    data/akk/dictionary.db                 English to Myanmar (AKK)
    data/ornagai/ornagai-v4.dsl            English to Myanmar with pronunciation and examples
                                           (Ornagai V4, GoldenDict DSL)
    data/wordnet/dict/                     WordNet 3.0 database, for definitions and synonyms
    data/kaikki.org-dictionary-Burmese.jsonl
                                           English Wiktionary's Burmese entries, as
                                           extracted by kaikki.org (Wiktextract)
    data/saidict/mm-eng-saidict.tsv        Myanmar to English (SaiDict, from
                                           mymr-lang-resources), in Zawgyi: tools/zawgyi.py
    data/new_work.txt                      AKK's meanings written out as senses with an English
                                           definition and examples (optional): copy it from
                                           New Dictionary Work, app_data/new_work.txt, which its
                                           tools/export_app_data.py writes

The output is UTF-8 text, one record per line:

    M <tab> word                                       starts a Myanmar entry
    E <tab> headword                                   starts an English entry
    P <tab> /pronunciation/                            of the entry above
    S <tab> pos <tab> label <tab> item|item [<tab> example|example]
                                                       a sense of the entry above
    D <tab> pos <tab> pattern <tab> labels <tab> item|item <tab> definition <tab> example <tab> Myanmar example
                                                       a written sense of the English entry above:
                                                       its Myanmar meanings with an English definition,
                                                       labels such as "informal", and an example in
                                                       English and Myanmar (data/new_work.txt as it is)
    Y <tab> pos <tab> word|word                        WordNet synonyms of the English entry above
    C <tab> part <tab> meaning|meaning                 a word the Myanmar entry above, which has
                                                       no English, is made of, with its first meanings

A Myanmar entry's items are English; an English entry's items are Myanmar.
label is a usage pattern such as "at sth/doing sth", or the source on the
other sources' lines ("Ornagai", "WordNet", "Wiktionary", "SaiDict"), or empty.
AKK's senses come first: it is the main source; then the written senses (D), then
Ornagai's, then WordNet's English definitions, one line each, with their examples.
A written sense's headword the other sources lack starts an English entry of its own. On Myanmar entries,
MyOrdbok's come first, then Wiktionary's, one line a gloss, then what SaiDict
adds.

Myanmar words also get English from the English entries turned around: when
AKK or Ornagai gives a Myanmar word (or its base without the adjective, verb
or adverb ending) as a meaning, that word gets the English headword.
"""

import collections
import json
import re
import sqlite3
import sys
from pathlib import Path

from zawgyi import zg2uni

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "data" / "dictionary.txt"
NEW_WORK = ROOT / "data" / "new_work.txt"

ZERO_WIDTH = {chr(0x200B), chr(0x200C), chr(0x200D), chr(0xFEFF)}
DIGIT_ZERO, LETTER_WA = chr(0x1040), chr(0x101D)
OTHER_DIGITS = {chr(c) for c in range(0x1041, 0x104A)}
MYANMAR_COMMA, MYANMAR_STOP = chr(0x104A), chr(0x104B)
# Endings the AKK and Ornagai meanings put on adjectives, verbs and adverbs.
ENDINGS = ["သော", "သည်", "စွာ"]
MAX_SYNONYMS = 24
MAX_REVERSED = 40
MAX_EXAMPLES = 2
# WordNet's definitions for one part of speech: "set" has 45 as a verb.
MAX_DEFINITIONS = 12
# A word with no English shows the two words it is made of, each with its first meanings.
PART_MEANINGS = 4

# Part-of-speech codes in the sources, by their first code: AKK writes "det;n;pron".
POS = {
    "n": "noun", "ns": "noun", "pl": "noun",
    "v": "verb", "vs": "verb", "vt": "verb", "vi": "verb",
    "adj": "adjective", "adjs": "adjective",
    "adv": "adverb", "advs": "adverb", "advpart": "adverb", "indefadv": "adverb",
    "prep": "preposition", "conj": "conjunction",
    "pron": "pronoun", "indefpron": "pronoun", "pers": "pronoun", "possess": "pronoun",
    "interj": "interjection", "int": "interjection",
    "det": "determiner", "indefdet": "determiner", "art": "determiner", "indefart": "determiner",
    "suff": "suffix", "pref": "prefix", "abbr": "abbreviation", "symb": "symbol",
    "phrv": "phrasal verb", "idm": "idiom", "modal": "modal verb",
}
NAMES = {
    "noun", "verb", "adjective", "adverb", "pronoun", "preposition", "conjunction", "interjection",
    "determiner", "particle", "suffix", "prefix", "abbreviation", "symbol", "idiom", "phrasal verb",
    "modal verb", "auxiliary verb", "exclamation", "number", "article", "proper noun", "phrase", "contraction",
}
# Wiktionary's parts of speech that aren't written out; the rest (noun, verb,
# particle, classifier, proverb and so on) are.
WIKTIONARY_POS = {
    "name": "proper noun", "num": "number", "adj": "adjective", "adv": "adverb", "pron": "pronoun",
    "intj": "interjection", "conj": "conjunction", "det": "determiner", "prep": "preposition",
    "postp": "postposition", "character": "letter", "punct": "punctuation",
}


def is_myanmar(s):
    return any(0x1000 <= ord(c) <= 0x109F for c in s)


MYANMAR_RUN = re.compile("[က-႟]+")
# ခ ဂ င ဒ ပ ဝ take the tall aa ါ, the other letters the short ာ. A letter stacked
# under another, after ္, keeps what the source wrote (သိက္ခာ).
TALL_AA_LETTERS = "ခဂငဒပဝ"
AA = re.compile("(?<!္)([က-အ])(ေ?)[ါာ]")
# Zawgyi, the old encoding, writes ေ and medials before their letter and ္ for
# asat; its ပ sits right before ာ in ေျပာ, so the aa rule leaves such text alone.
ZAWGYI = re.compile("^[ေျြ]|[^က-ဪါ-ှ][ေျြ]|္(?![က-အ])|[ၠ-႗]")


def fix_aa(s):
    """ါ and ာ as the letter before them takes: older text, typed in the Zawgyi
    days, mixes them up, ဓါး for ဓား and ဒါပော့ for ဒါပေါ့."""
    def run(m):
        r = m.group(0)
        if ZAWGYI.search(r):
            return r
        return AA.sub(lambda a: a.group(1) + a.group(2) + ("ါ" if a.group(1) in TALL_AA_LETTERS else "ာ"), r)
    return MYANMAR_RUN.sub(run, s)


def clean(s):
    """Invisible characters dropped, the digit ၀ typed for ဝ repaired, ါ and ာ
    put right, spaces tidied."""
    s = "".join(c for c in s if c not in ZERO_WIDTH)
    if not any(c in OTHER_DIGITS for c in s):
        s = s.replace(DIGIT_ZERO, LETTER_WA)
    return " ".join(fix_aa(s).split())


def clean_word(s):
    return clean(s).rstrip("-").strip()


def field(s):
    """Safe inside the output's tab and | separated fields."""
    return " ".join(s.replace("|", "/").split())


def pos_name(p):
    p = p.strip().lower().split(";")[0].split(",")[0]
    p = re.sub(r"[\[(].*$", "", p).strip()
    # "adverb/adjective" and "adjective or adverb": the first one.
    p = re.split(r"/| or ", p)[0].strip()
    if p in NAMES:
        return p
    return POS.get(p, "")


def split_headword(h):
    """'good (at sth/doing sth)' -> ('good', 'at sth/doing sth')."""
    h = " ".join(h.split())
    i = h.find("(")
    if i > 0:
        base, label = h[:i].strip(), h[i:].strip()
        if label.startswith("(") and label.endswith(")") and label.count("(") == 1:
            label = label[1:-1].strip()
        if base:
            return base, label
    return h, ""


def myanmar_words():
    seen, words = set(), []
    for path in [ROOT / "myordbok/docs/orth/common.csv", ROOT / "data/mymr/words"]:
        for line in path.read_text(encoding="utf-8-sig").splitlines():
            w = clean_word(line)
            if w and is_myanmar(w) and w not in seen:
                seen.add(w)
                words.append(w)
    return words


def myordbok_senses():
    senses = collections.OrderedDict()
    for path in sorted((ROOT / "myordbok/assets/task/define").glob("*/*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (ValueError, OSError):
            continue
        word = clean_word(path.stem)
        for g in data.get("dict") or []:
            terms = []
            for t in g.get("terms") or []:
                t = field(t)
                if t and t not in terms:
                    terms.append(t)
            if terms:
                senses.setdefault(word, []).append((pos_name(g.get("pos") or ""), "", terms))
    return senses


def ornagai_cards():
    """(headwords, body lines) for each card of the GoldenDict DSL file. A blank
    line ends a card, and a card with no body gives nothing: the file has empty
    cards such as "Buenos Aires" right before full ones."""
    heads, body = [], []
    for line in (ROOT / "data/ornagai/ornagai-v4.dsl").read_text(encoding="utf-8-sig").splitlines():
        if line.startswith("#"):
            continue
        if not line.strip():
            if heads and body:
                yield heads, body
            heads, body = [], []
        elif line[0].isspace():
            body.append(line.strip())
        elif not body:
            heads.append(line.strip())
        # An unindented line inside a body is a meaning that lost its indent: dropped.
    if heads and body:
        yield heads, body


POS_LINE = re.compile(r"^([A-Za-z][A-Za-z ,/()]*?)(?:\s+(/.*/))?$")
MEANING = re.compile(r"^\d+\.\s*(.*)$")


def ornagai_senses(body):
    """[{pos, ipa, items, examples}] from a card's lines: a part-of-speech line with
    a pronunciation, a numbered meaning, then examples."""
    senses = []
    pos, ipa = "", ""
    for line in body:
        if line.startswith("Example:"):
            if senses:
                senses[-1]["examples"].append(field(line[len("Example:"):].strip()))
            continue
        m = MEANING.match(line)
        if m:
            meaning = field(clean(m.group(1))).rstrip(MYANMAR_STOP).strip()
            if is_myanmar(meaning):
                senses.append({"pos": pos, "ipa": ipa, "items": [meaning], "examples": []})
            continue
        m = POS_LINE.match(line)
        if m:
            pos = pos_name(m.group(1))
            ipa = "/" + m.group(2).strip("/").strip() + "/" if m.group(2) else ""
        else:
            pos, ipa = "", ""
    return senses


def english_entries():
    """Headword -> display form, pronunciation and senses: AKK's first, then Ornagai's."""
    entries = collections.OrderedDict()

    def same(item):
        return re.sub(r"\s+", "", item).rstrip(MYANMAR_STOP)

    def add(headword, pos, label, items, examples=()):
        base, pattern = split_headword(headword)
        key = base.lower()
        e = entries.setdefault(key, {"word": base, "pron": "", "senses": collections.OrderedDict()})
        # Ornagai only adds what AKK doesn't already say; AKK's own patterns may repeat.
        if label == "Ornagai":
            have = {same(i) for sense in e["senses"].values() for i in sense["items"]}
            items = [i for i in items if same(i) not in have]
        items = [i for i in items if i]
        if not items:
            return None
        sense = e["senses"].setdefault((pos, label or pattern), {"items": [], "examples": []})
        for item in items:
            if item not in sense["items"]:
                sense["items"].append(item)
        for x in examples:
            if x and x not in sense["examples"] and len(sense["examples"]) < MAX_EXAMPLES * 2:
                sense["examples"].append(x)
        return e

    db = sqlite3.connect(f"file:{ROOT / 'data/akk/dictionary.db'}?mode=ro", uri=True)
    for headword, pos, definition in db.execute("select display_headword, pos, definition from entries order by id"):
        if headword and definition:
            add(headword, pos_name(pos or ""), "", [field(clean(definition))])
    akk = len(entries)

    for heads, body in ornagai_cards():
        for sense in ornagai_senses(body):
            for h in heads:
                add(h, sense["pos"], "Ornagai", sense["items"], sense["examples"][:MAX_EXAMPLES])
                key = split_headword(h)[0].lower()
                if key in entries and not entries[key]["pron"] and sense["ipa"]:
                    entries[key]["pron"] = sense["ipa"]
    print(f"English entries: {akk} from AKK, {len(entries) - akk} more from Ornagai V4")
    return entries


def wordnet_synonyms(dict_dir):
    """lemma -> [(pos, [synonyms])], synsets in WordNet's frequency order."""
    out = collections.defaultdict(list)
    for name, file in [("noun", "noun"), ("verb", "verb"), ("adjective", "adj"), ("adverb", "adv")]:
        lemmas_of = {}
        for line in (dict_dir / f"data.{file}").read_text(encoding="latin-1").splitlines():
            if line.startswith(" "):
                continue
            t = line.split()
            count = int(t[3], 16)
            words = [re.sub(r"\([a-z]+\)$", "", w).replace("_", " ") for w in t[4:4 + 2 * count:2]]
            lemmas_of[t[0]] = words
        for line in (dict_dir / f"index.{file}").read_text(encoding="latin-1").splitlines():
            if line.startswith(" "):
                continue
            t = line.split()
            lemma = t[0].replace("_", " ")
            found = []
            for offset in t[-int(t[2]):]:
                for w in lemmas_of.get(offset, []):
                    if w.lower() != lemma and w not in found:
                        found.append(w)
            if found:
                out[lemma].append((name, found[:MAX_SYNONYMS]))
    return out


def wordnet_definitions(dict_dir):
    """lemma -> [(pos, definition, [examples])], senses in WordNet's frequency
    order. A gloss is 'benefit; "for your own good"': the definition, then
    examples in quotes."""
    out = collections.defaultdict(list)
    for name, file in [("noun", "noun"), ("verb", "verb"), ("adjective", "adj"), ("adverb", "adv")]:
        glosses = {}
        for line in (dict_dir / f"data.{file}").read_text(encoding="latin-1").splitlines():
            if not line.startswith(" ") and " | " in line:
                gloss = line.split(" | ", 1)[1].strip()
                definition = gloss.split('; "', 1)[0].strip().rstrip(";")
                examples = [field(x) for x in re.findall(r'"([^"]+)"', gloss[len(definition):])]
                glosses[line.split()[0]] = (field(definition), examples[:MAX_EXAMPLES])
        for line in (dict_dir / f"index.{file}").read_text(encoding="latin-1").splitlines():
            if line.startswith(" "):
                continue
            t = line.split()
            lemma = t[0].replace("_", " ")
            for offset in t[-int(t[2]):][:MAX_DEFINITIONS]:
                definition, examples = glosses[offset]
                out[lemma].append((name, definition, examples))
    return out


def gloss_items(gloss):
    """A Wiktionary gloss as meanings: "truck, lorry" gives two, so each can be
    looked up. A gloss with a longer part, such as "1 × 10⁷, a number with 15
    digits", stays whole, and so do commas inside brackets or numbers."""
    parts, depth, start = [], 0, 0
    for i, c in enumerate(gloss):
        if c in "([":
            depth += 1
        elif c in ")]":
            depth = max(0, depth - 1)
        elif c in ",;" and depth == 0 and gloss[i + 1:i + 2] == " ":
            parts.append(gloss[start:i].strip())
            start = i + 1
    parts.append(gloss[start:].strip())
    if all(p and len(p.split()) <= 3 for p in parts):
        return parts
    return [gloss]


def wiktionary():
    """Burmese word -> {"ipa", "senses": [(pos, items)]}, a sense for each gloss,
    from English Wiktionary. "-တို့" is a suffix and goes under တို့."""
    out = collections.OrderedDict()
    path = ROOT / "data/kaikki.org-dictionary-Burmese.jsonl"
    for line in path.read_text(encoding="utf-8").splitlines():
        e = json.loads(line)
        word = "".join(c for c in e["word"] if c not in ZERO_WIDTH)
        word = " ".join(fix_aa(word).split()).strip("-").strip()
        if not is_myanmar(word):
            continue
        w = out.setdefault(word, {"ipa": "", "senses": []})
        if not w["ipa"]:
            w["ipa"] = field(next((s["ipa"] for s in e.get("sounds") or [] if s.get("ipa")), ""))
        pos = WIKTIONARY_POS.get(e.get("pos"), e.get("pos") or "")
        for s in e.get("senses") or []:
            # The raw gloss keeps qualifiers such as "(old spelling)"; a sub-sense's
            # gloss is the last.
            gloss = field(fix_aa((s.get("raw_glosses") or s.get("glosses") or [""])[-1]))
            sense = (pos, gloss_items(gloss)) if gloss else None
            if sense and sense not in w["senses"]:
                w["senses"].append(sense)
    # Wiktionary lists senses by etymology, verb, noun, then verb again; the app
    # shows them under each part of speech, in the order they first come.
    for v in out.values():
        order = list(dict.fromkeys(pos for pos, _ in v["senses"]))
        v["senses"].sort(key=lambda s: order.index(s[0]))
    return collections.OrderedDict((w, v) for w, v in out.items() if v["senses"])


SAIDICT_POS = {"part": "particle", "p": "particle", "pro": "pronoun", "exp": "phrase"}
SAIDICT_SWITCH = re.compile(r"\((n|v|adj|adv|part|conj|pron|int)\)|^(n|v|adj|adv)\.-?")
SAIDICT_NUMBER = re.compile(r"(?:^|(?<=[-\s.]))\d{1,2}[.\-](?=\D)|\([a-d]\)")
SUFFIXES = ["s", "es", "ed", "d", "ing", "ly", "er"]


def english_enough(item, english):
    """English words, so a romanization such as "sein na ban" left in SaiDict's
    meanings is no meaning: all of a short meaning, two thirds of a longer one,
    which may name a plant or a treatise."""
    tokens = re.findall(r"[a-z’']+", item.lower())
    known = sum((len(t) > 1 or t in "ai") and (t in english or any(t.endswith(x) and t[: -len(x)] in english for x in SUFFIXES))
                for t in tokens)
    return tokens and (known == len(tokens) if len(tokens) <= 3 else known * 3 >= len(tokens) * 2)


def saidict_senses(pos, text, english):
    """[(pos, items)] from a SaiDict meaning such as "/pyon-the/throng;-flock" or
    "1-accept;-receive./2-accommodate-or-harbour-sb.(n)counterfoil": hyphens
    for spaces, a romanization in slashes or before "|n.", numbered senses, and
    "(n)" for a noun after a verb."""
    senses = []
    for part in text.split("./"):
        # The romanization comes before the last slash or bar.
        part = re.split(r"[/|]", part)[-1]
        bits = SAIDICT_SWITCH.split(part)
        here = pos
        for i, bit in enumerate(bits):
            if i % 3:
                if bit:
                    here = SAIDICT_POS.get(bit, pos_name(bit))
                continue
            for sense in SAIDICT_NUMBER.split(bit):
                items = []
                for item in sense.replace("-", " ").split(";"):
                    words = item.split()
                    # "well fed" back to "well-fed" where that is the English word.
                    k = 0
                    while k < len(words) - 1:
                        pair = f"{words[k]}-{words[k + 1]}".lower()
                        if min(len(words[k]), len(words[k + 1])) > 1 and pair in english and pair.replace("-", " ") not in english:
                            words[k:k + 2] = [f"{words[k]}-{words[k + 1]}"]
                        k += 1
                    item = field(" ".join(words)).strip(" .,-")
                    if item and not is_myanmar(item) and english_enough(item, english) and item not in items:
                        items.append(item)
                if items:
                    senses.append((here, items))
    return senses


def saidict(words, english):
    """Myanmar word -> [(pos, items)] from SaiDict, a Myanmar to English
    dictionary written in Zawgyi. A word given with its verb, adjective or
    adverb ending, ခုခံသည် or ကောင်းသော, goes under its base word when that is
    in the list."""
    out = collections.OrderedDict()
    path = ROOT / "data/saidict/mm-eng-saidict.tsv"
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        t = line.split("\t")
        if len(t) < 3:
            continue
        # "ခဲ(သတ္ထု)": the note in brackets is no part of the word.
        word = clean_word(re.sub(r"\(.*", "", zg2uni(t[0])))
        if not word or ZAWGYI.search(word) or not all(0x1000 <= ord(c) <= 0x109F or c == " " for c in word):
            continue
        for ending in ENDINGS:
            if word.endswith(ending) and word[: -len(ending)] in words:
                word = word[: -len(ending)]
                break
        pos = SAIDICT_POS.get(t[1].strip(), pos_name(t[1]))
        senses = out.setdefault(word, [])
        for sense in saidict_senses(pos, t[2], english):
            if sense not in senses:
                senses.append(sense)
    for senses in out.values():
        order = list(dict.fromkeys(pos for pos, _ in senses))
        senses.sort(key=lambda s: order.index(s[0]))
    return collections.OrderedDict((w, s) for w, s in out.items() if s)


def syllable_starts(w):
    """Where Myanmar syllables start in w: at a letter that isn't stacked under
    the one before (after ္) and isn't closed by asat or by ္, which stacks the
    next letter under it: သက္ကရာဇ် is သက္က and ရာဇ်."""
    starts = []
    for i, c in enumerate(w):
        if not ("က" <= c <= "ဪ" or c == "ဿ") or (i and w[i - 1] == "္"):
            continue
        marks = re.match("[ါ-ှ]*", w[i + 1:]).group(0)
        if "်" not in marks and "္" not in marks:
            starts.append(i)
    return starts


def parts_of(w, defined):
    """The two words with English that w is made of, cut between syllables,
    the longer first part first: ပန်းရည် is ပန်း and ရည်. None when there are
    none. Three or more parts read as nonsense (မဲဇာရွှေလီ, a place, as vote,
    lace, gold), and a single letter such as the prefix အ is no part."""
    for i in reversed(syllable_starts(w)[1:]):
        a, b = w[:i], w[i:]
        if len(a) > 1 and len(b) > 1 and a in defined and b in defined:
            return [a, b]
    return None


def written_senses():
    """English headword in lower case -> (spelling, D lines), from data/new_work.txt when it is there."""
    out = collections.OrderedDict()
    if not NEW_WORK.exists():
        return out
    key = None
    for line in NEW_WORK.read_text(encoding="utf-8").splitlines():
        t = line.split("\t")
        if t[0] == "E":
            key = t[1].lower()
            out.setdefault(key, (t[1], []))
        elif t[0] == "D" and key is not None:
            out[key][1].append(line)
    return out


def reverse(entries, wordset):
    """Myanmar word -> [(pos, English headword)] from the English entries' meanings."""
    found = collections.defaultdict(list)
    for e in entries.values():
        for (pos, _label), sense in e["senses"].items():
            for item in sense["items"]:
                bare = re.sub(r"\([^)]*\)|\[[^\]]*\]|_", "", item)
                whole = re.sub(r"\s+", "", bare)
                for part in re.split(f"[{MYANMAR_COMMA}{MYANMAR_STOP},;]", bare):
                    part = re.sub(r"\s+", "", part)
                    if not part:
                        continue
                    candidates = [part] + [part[: -len(x)] for x in ENDINGS if part.endswith(x) and len(part) > len(x) + 1]
                    for rank, c in enumerate(candidates):
                        if c in wordset:
                            score = 0 if c == whole else 1 if rank == 0 else 2
                            found[c].append((score, pos, e["word"]))
                            break
    result = {}
    for word, hits in found.items():
        hits.sort(key=lambda h: h[0])
        seen, keep = set(), []
        for _score, pos, english in hits:
            if english.lower() not in seen:
                seen.add(english.lower())
                keep.append((pos, english))
        result[word] = keep[:MAX_REVERSED]
    return result


def main():
    words = myanmar_words()
    myordbok = myordbok_senses()
    known = set(words)
    for w in myordbok:
        if w not in known:
            known.add(w)
            words.append(w)
    wiki = wiktionary()
    new_words = 0
    for w in wiki:
        if w not in known:
            known.add(w)
            words.append(w)
            new_words += 1
    entries = english_entries()
    sai = saidict(known, set(entries))
    sai_new = 0
    for w in sai:
        if w not in known:
            known.add(w)
            words.append(w)
            sai_new += 1
    reversed_ = reverse(entries, known)
    synonyms = wordnet_synonyms(ROOT / "data/wordnet/dict")
    definitions = wordnet_definitions(ROOT / "data/wordnet/dict")
    written = written_senses()
    written_lines = sum(len(d) for _, d in written.values())

    lines, first = [], {}
    with_english = wiki_only = sai_only = with_parts = 0
    blocks = []
    for w in words:
        block = []
        senses = collections.OrderedDict()
        for pos, _label, terms in myordbok.get(w, []):
            have = senses.setdefault(pos, [])
            have.extend(t for t in terms if t not in have)
        for pos, english in reversed_.get(w, []):
            have = senses.setdefault(pos, [])
            if english.lower() not in {t.lower() for t in have}:
                have.append(english)
        block.append(f"M\t{field(w)}")
        if w in wiki and wiki[w]["ipa"]:
            block.append(f"P\t{wiki[w]['ipa']}")
        shown = []
        for pos, items in senses.items():
            block.append(f"S\t{pos}\t\t{'|'.join(field(i) for i in items)}")
            shown += items
        for pos, items in wiki.get(w, {"senses": []})["senses"]:
            block.append(f"S\t{pos}\tWiktionary\t{'|'.join(items)}")
            shown += items
        # SaiDict only adds what the others don't already say.
        have = {i.lower() for items in senses.values() for i in items}
        have |= {i.lower() for _, items in wiki.get(w, {"senses": []})["senses"] for i in items}
        added = False
        for pos, items in sai.get(w, []):
            items = [i for i in items if i.lower() not in have]
            if items:
                block.append(f"S\t{pos}\tSaiDict\t{'|'.join(items)}")
                shown += items
                added = True
        blocks.append((w, block))
        if shown:
            notes = lambda i: i.startswith("(") and i.endswith(")")
            first[w] = [field(i) for i in dict.fromkeys(shown) if not notes(i)][:PART_MEANINGS]
        with_english += bool(senses) or w in wiki or added
        wiki_only += not senses and w in wiki
        sai_only += not senses and w not in wiki and added
    # A word with no English: the words with English it is made of.
    for w, block in blocks:
        lines += block
        parts = None if w in first else parts_of(w, first)
        if parts:
            lines += [f"C\t{p}\t{'|'.join(first[p])}" for p in parts]
            with_parts += 1
    with_synonyms = with_examples = with_pron = with_definitions = 0
    for key, e in entries.items():
        lines.append(f"E\t{field(e['word'])}")
        if e["pron"]:
            lines.append(f"P\t{field(e['pron'])}")
            with_pron += 1
        has_examples = False
        # the written senses go after AKK's, before Ornagai's
        mine = written.pop(key, (None, []))[1]
        for (pos, label), sense in e["senses"].items():
            if mine and label == "Ornagai":
                lines += mine
                mine = []
            examples = "|".join(sense["examples"])
            has_examples |= bool(examples)
            lines.append(f"S\t{pos}\t{field(label)}\t{'|'.join(sense['items'])}" + (f"\t{examples}" if examples else ""))
        lines += mine
        with_examples += has_examples
        for pos, definition, examples in definitions.get(key, []):
            lines.append(f"S\t{pos}\tWordNet\t{definition}" + (f"\t{'|'.join(examples)}" if examples else ""))
        with_definitions += key in definitions
        syn = synonyms.get(key, [])
        for pos, found in syn:
            lines.append(f"Y\t{pos}\t{'|'.join(field(x) for x in found)}")
        with_synonyms += bool(syn)
    # written senses of headwords no other source has: entries of their own
    new_entries = len(written)
    for word, mine in written.values():
        lines.append(f"E\t{word}")
        lines += mine
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"Myanmar words: {len(words)}, {with_english} with English "
          f"({len(myordbok)} from MyOrdbok, {len(reversed_)} from AKK and Ornagai turned around, "
          f"{len(wiki)} from Wiktionary)")
    print(f"Wiktionary: {wiki_only} words have no other English, {new_words} words are new")
    print(f"SaiDict: {len(sai)} words, {sai_only} have no other English, {sai_new} words are new")
    print(f"Made of: {with_parts} of the {len(words) - with_english} words with no English show their parts")
    print(f"English entries: {len(entries)}, {with_pron} with pronunciation, "
          f"{with_examples} with examples, {with_definitions} with WordNet definitions, "
          f"{with_synonyms} with WordNet synonyms")
    if written_lines:
        print(f"Written senses: {written_lines} from {NEW_WORK.name}, {new_entries} of their headwords are new entries")
    print(f"Wrote {OUT} ({OUT.stat().st_size:,} bytes)")


if __name__ == "__main__":
    sys.exit(main())
