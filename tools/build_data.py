"""Builds data/dictionary.txt, the word data the app embeds, from the sources in
data/ and myordbok/.

Usage, from the project folder (needs wordfreq: pip install wordfreq):

    python tools/build_data.py

Sources:
    myordbok/docs/orth/common.csv          Myanmar word list (MyOrdbok)
    myordbok/assets/task/define/*/*.json   English senses of Myanmar words (MyOrdbok)
    data/mymr/words                        Myanmar word list (mymr-lang-resources)
    data/akk/dictionary.db                 English to Myanmar (AKK)
    data/cmudict/cmudict.dict              US pronunciations of English words (the CMU
                                           Pronouncing Dictionary), turned into IPA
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
    P <tab> /pronunciation/                            of the entry above: Myanmar from Wiktionary,
                                                       English from the CMU Pronouncing Dictionary
    S <tab> pos <tab> label <tab> item|item [<tab> example|example]
                                                       a sense of the entry above
    D <tab> pos <tab> pattern <tab> labels <tab> item|item <tab> definition <tab> example <tab> Myanmar example
                                                       a written sense of the English entry above:
                                                       its Myanmar meanings with an English definition,
                                                       labels such as "informal", and an example in
                                                       English and Myanmar (data/new_work.txt as it is)
    F <tab> pos <tab> kind <tab> headword <tab> item|item
                                                       the English entry above is a form of headword
                                                       ("past tense" of go), with its own Myanmar
                                                       (data/new_work.txt as it is)
    R <tab> pos <tab> English headword <tab> definition
                                                       a written sense turned around: the Myanmar entry
                                                       above is one of its Myanmar meanings
    Z <tab> number                                     how common the English entry above is: wordfreq's
                                                       Zipf frequency times ten (0 unknown, 70 "the")
    A <tab> pos <tab> word|word                        WordNet opposites of the English entry above
    W <tab> phrase|phrase                              the headwords of more than one word with the
                                                       English entry above in them, most common first
    Y <tab> pos <tab> word|word                        WordNet synonyms of the English entry above
    C <tab> part <tab> meaning|meaning                 a word the Myanmar entry above, which has
                                                       no English, is made of, with its first meanings

A Myanmar entry's items are English; an English entry's items are Myanmar.
label is a usage pattern such as "at sth/doing sth", or the source on the
other sources' lines ("WordNet", "Wiktionary", "SaiDict"), or empty.
AKK's senses come first: it is the main source; then the written senses (D), then
WordNet's English definitions, one line each, with their examples.
A written sense's headword AKK lacks starts an English entry of its own.
On Myanmar entries, MyOrdbok's come first, then Wiktionary's, one line a gloss,
then what SaiDict adds.

Myanmar words also get English from the English entries turned around: when
AKK gives a Myanmar word (or its base without the adjective, verb or adverb
ending) as a meaning, that word gets the English headword.
"""

import collections
import functools
import json
import re
import sqlite3
import sys
from pathlib import Path

from wordfreq import zipf_frequency
from zawgyi import zg2uni

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "data" / "dictionary.txt"
NEW_WORK = ROOT / "data" / "new_work.txt"

ZERO_WIDTH = {chr(0x200B), chr(0x200C), chr(0x200D), chr(0xFEFF)}
DIGIT_ZERO, LETTER_WA = chr(0x1040), chr(0x101D)
OTHER_DIGITS = {chr(c) for c in range(0x1041, 0x104A)}
MYANMAR_COMMA, MYANMAR_STOP = chr(0x104A), chr(0x104B)
# Endings the AKK meanings put on adjectives, verbs and adverbs.
ENDINGS = ["သော", "သည်", "စွာ"]
MAX_SYNONYMS = 24
# Under a word, the phrases with it: at most this many, the most common first. Small words and stand-ins
# list none (of, up, the, sth): a phrase is listed under its other words.
MAX_PHRASES = 60
PHRASE_SKIP = {"sth", "sb", "sb's", "sth's", "one's", "oneself", "etc", "a", "an", "the", "of", "to", "in", "on", "at",
               "for", "with", "by", "from", "into", "onto", "upon", "about", "over", "under", "off", "out", "up", "down",
               "away", "back", "through", "around", "round", "and", "or", "but", "as", "be", "is", "it", "not", "no", "so"}
MAX_REVERSED = 40
# A Myanmar word's written senses turned around: English headwords with their definitions.
MAX_WRITTEN_REVERSED = 12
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


# misspellings of ကျွန်ုပ် in the sources: ု typed before ် shows a dotted circle
KYUNOK = ("ကျွနု်ပ်", "ကျွနုပ်", "ကျွနိုပ်")
# Text converted badly from Zawgyi left a stacked consonant as ဿ with its ေ moved in front: သကေဿငတ for
# သင်္ကေတ (kinzi), သနေဿဓ for သန္ဓေ, ဣနြေဿဒ for ဣန္ဒြေ, "အန ဿတရာယ်" for အန္တရာယ်. Real words keep their ဿ
# (ပြဿနာ, ဝိပဿနာ): none has ဿင, ေ before ဿ (but ဝေဿ), or ဿ starting a word.
KINZI_GARBLED = re.compile("([က-အ])([ေျ-ှ]*)ဿင([ျ-ှ]*)")
STACK_GARBLED = re.compile("([က-လသ-အ])([ျ-ှ]*)ေဿ([က-အ])")  # not ဝ: ဝေဿ, ဝေဿဘူ and ဝေဿန္တရာ are real
SPLIT_GARBLED = re.compile("(?<=[က-အ]) ဿ(?=[က-အ])")
GARBLED_WORDS = {"ကမေဿဘကမ္ဘာ": "ကမ္ဘာကမ္ဘာ", "ဂျတ်ဿဇ": "ဂျက်ဇ်", "ဖရွိုက်ဿဒ": "ဖရွိုက်ဒ်", "ပြဿိ": "ပြိဿ", "မနွဿ": "မနုဿ",
                 "ပဥဿစ": "ပဉ္စ", "ပဥဿဇ": "ပဉ္ဇ", "သနဿတာ": "သန္တာ", "စနြဿဒ": "စန္ဒြ", "ဝိဇဿ္ဇာ": "ဝိဇ္ဇာ"}
# the same conversion wrote ှ for the asat after ါ and ာ, where ှ can never stand: ကြောှငြာ for ကြော်ငြာ
ASAT_GARBLED = re.compile("(?<=[ါာ])ှ")
# and ္ for ဿ: ဒ္နိကဗေဒ for ဒဿနိကဗေဒ (no word stacks န under ဒ), အလဟ္နေ for အလဟဿနေ
LOST_GREAT_SA = {"ဒ္န": "ဒဿန", "အလဟ္န": "အလဟဿန", "ဝ္နေ္တရာ": "ဝေဿန္တရာ"}
# and ္တဇ္တ for a mark it lost, alone as a meaning ("လုပ်ရပ်|္တဇ္တ|ဥပဒေ") or in front of one; it reads as
# nothing and goes, but for psychic and psychical, where it was စိတ္တဇ
LOST_MARK = "္တဇ္တ"
LOST_MARK_MEANING = {"psychic": "စိတ္တဇ", "psychical": "စိတ္တဇ"}


def fix_stacking(s):
    """The stacked consonants (and asats) that a bad Zawgyi conversion turned into ဿ (and ှ), put back."""
    s = s.replace(LOST_MARK, "")
    s = ASAT_GARBLED.sub("်", s)
    if "္န" in s:
        for bad, good in LOST_GREAT_SA.items():
            s = s.replace(bad, good)
    if "ဿ" not in s:
        return s
    for bad, good in GARBLED_WORDS.items():  # first: ကမေဿဘ would otherwise meet the ေ rule
        s = s.replace(bad, good)

    def kinzi(m):
        medials = "".join(sorted(c for c in m.group(2) + m.group(3) if c != "ေ"))
        return "င်္" + m.group(1) + medials + ("ေ" if "ေ" in m.group(2) else "")
    s = KINZI_GARBLED.sub(kinzi, s)
    s = STACK_GARBLED.sub(lambda m: m.group(1) + "္" + m.group(3) + m.group(2) + "ေ", s)
    s = SPLIT_GARBLED.sub("္", s)
    return s.replace("လမ္မော်", "လိမ္မော်")  # လမေဿမာှ, a typo for လိမ္မော် under the garbling


# More of that conversion's damage, mostly in AKK:
#  the lost mark as ္တ္zတ (z for ဇ) between English examples, and ္ for the space between English words
LOST_MARK_Z = re.compile("္?တ္zတ")
LATIN_VIRAMA = re.compile("(?<=[A-Za-z0-9.])္(?=[A-Za-z0-9])")
#  marks typed before ္ in Zawgyi's order: ဣနြေ္ဒ for ဣန္ဒြေ, အိနိ္ဒယ for အိန္ဒိယ, ပုဂိ္ဂုလ် for ပုဂ္ဂိုလ်
MARKS_BEFORE_STACK = re.compile("([က-အ])([ေိ-ူျ-ှ]+)္([က-အ])")
MARK_ORDER = "ျြွှေိီုူ"
#  kinzi typed after the letter it sits on: သကင်္ာ for သင်္ကာ, အကင်္ျီ and အကျ ငီ်္ for အင်္ကျီ, ခြသေင့်္ for ခြင်္သေ့
#  (real kinzi has a letter after it and nothing inside it; a vowel may stand before it, as in the Pali လိင်္ဂ)
KINZI_AFTER = re.compile("([က-အ])([ျ-ှ]*)([ေိ-ူ]*) ?င([ိ-ူ့]*)်္(?=([က-အ])?)")
#  ်္ for ် under a letter: ဂျတ်္ဇ for ဂျတ်ဇ် (jazz), ရတ်္ဂဘီ for ရတ်ဂ်ဘီ (rugby)
ASAT_STACKED = re.compile("(?<=[က-ဃစ-အ])်္([က-အ])")
#  a space inside a word before its mark: တွင ်, သို ့, မ ှ, ငှ ာ (not after ါ or ာ: "သော ာလ" lost its က)
SPACE_BEFORE_MARK = re.compile("(?<=[က-ဿိ-ှ]) (?=[ါ-ှ])")
#  a mark typed twice (စသည််, စက္ကူူ), or in the wrong order
DOUBLED_MARK = re.compile("([ါ-ှ])\\1+")
MARK_SWAPS = {"ုိ": "ို", "ီု": "ို", "့်": "့်"}
#  letters of an old font left in: kျီး for ကျီး, mီး for မီး, lူ for လူ, ကျ c့်ဝတ် for ကျင့်ဝတ်
LEGACY_LETTERS = {"k": "က", "g": "ဂ", "c": "င", "S": "ဆ", "F": "ဋ", "m": "မ", "l": "လ", "q": "သ", "a": "ာ"}
LEGACY = re.compile("(?:(?<=[က-ဿိ-ှ]) |(?<![^\\s|(\\u1000-\\u109F]))([kgcSFmlqa])(?=[ါ-ှ])")
#  a meaning starting with its first letter's marks: ြေ မဖြူ for မြေဖြူ, ေဖြရှင်း for ဖြေရှင်း
MARKS_FIRST = re.compile("(?:^|(?<=[\\t|]))([ျ-ှေ]+) ?([က-အ])([ျ-ှ]*)")
#  and the rest by hand: a lost first letter, or a stray prefix (ာဒ၍ on 45 well- adjectives)
GARBLED_START = re.compile("(?:^|(?<=[\\t|]))(ာဒ၍ ?|ီးနှောက်|ိုင်ဗာနက်|ီးပွားရေး|ျင်မြန်|ီးသန့်|ွဲ့တဲ့|ီလိုဆို|်ရုတ်တရက်|ှမြူ|ကီးထွား|ဖစ်ပေါ်)")
START_FIXES = {"ီးနှောက်": "ဦးနှောက်", "ိုင်ဗာနက်": "ဆိုင်ဗာနက်", "ီးပွားရေး": "စီးပွားရေး", "ျင်မြန်": "လျင်မြန်",
               "ီးသန့်": "သီးသန့်", "ွဲ့တဲ့": "ရွဲ့တဲ့", "ီလိုဆို": "ဒီလိုဆို", "်ရုတ်တရက်": "ရုတ်တရက်", "ှမြူ": "မြူ",
               "ကီးထွား": "ကြီးထွား", "ဖစ်ပေါ်": "ဖြစ်ပေါ်"}  # these two lost their ြ to another headword's row
GARBLED_TEXT = {"သော ာလ": "သော ကာလ", "oၼr": "or", "သကေင်္တ": "သင်္ကေတ", "ခြေင်္သ့": "ခြင်္သေ့", "အသေင်္ချယျ": "အသင်္ချေယျ"}


def in_order(marks):
    return "".join(sorted(marks, key=MARK_ORDER.index))


def fix_garbled(s):
    """fix_stacking, and the rest of the bad Zawgyi conversion's damage put right."""
    s = fix_stacking(s)
    if not any("က" <= c <= "႟" for c in s):
        return s
    for bad, good in GARBLED_TEXT.items():
        s = s.replace(bad, good)
    s = LATIN_VIRAMA.sub(" ", LOST_MARK_Z.sub(" ", s))
    s = MARKS_BEFORE_STACK.sub(lambda m: m.group(1) + "္" + m.group(3) + in_order(m.group(2)), s)

    def kinzi(m):
        if m.group(5) and not m.group(4):
            return m.group(0)
        vowels = m.group(4).replace("့", "")
        return "င်္" + m.group(1) + m.group(2) + in_order(m.group(3) + vowels) + ("့" if "့" in m.group(4) else "")
    s = KINZI_AFTER.sub(kinzi, s)
    s = ASAT_STACKED.sub(lambda m: "်" + m.group(1) + "်", s)
    s = LEGACY.sub(lambda m: LEGACY_LETTERS[m.group(1)], s)
    s = GARBLED_START.sub(lambda m: START_FIXES.get(m.group(1), ""), s)
    s = MARKS_FIRST.sub(lambda m: m.group(2) + in_order(m.group(1) + m.group(3)), s)
    s = DOUBLED_MARK.sub("\\1", SPACE_BEFORE_MARK.sub("", s))  # last: the rules above can double a mark
    for bad, good in MARK_SWAPS.items():
        s = s.replace(bad, good)
    return s


def fix_aa(s):
    """ါ and ာ as the letter before them takes: older text, typed in the Zawgyi
    days, mixes them up, ဓါး for ဓား and ဒါပော့ for ဒါပေါ့. Misspelled ကျွန်ုပ်
    is put right too."""
    for bad in KYUNOK:
        s = s.replace(bad, "ကျွန်ုပ်")
    s = fix_garbled(s)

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


# AKK headwords put right where the rules in fix_headword can't: the word after a lost bracket, one
# the rule would pick wrong, or a headword from an old font ("e®mpMu" pNsurveykpMu"" for survey).
HEADWORD_FIXES = {
    "sexual intercourse, intercourse) sex (with sb)": ("sex", "with sb"), "bail) out (of sth": ("bail out", "of sth"),
    "damp) dampen sth": ("dampen", "sth"), "come round/around (to_) , come by)": ("come round", ""),
    "come round (tosth) )": ("come round", "to sth"), "N) nitrogenous": ("nitrogen", ""), "Ni)": ("nickel", ""),
    "disc, gramophone record)": ("record", ""), "grip, bobby pin)": ("hairgrip", ""), "elm tree)": ("elm", ""),
    "plum tree)": ("plum", ""), "diesel engine)": ("diesel", ""), "bank statement)": ("statement", ""),
    "gee gee whiz)": ("gee", ""), "smart alec smarty-pants, smart-arse)": ("smart alec", ""),
    "shortcrust shortcrust pastry)": ("shortcrust", ""), "ticking-off tickings-off)": ("ticking-off", ""),
    "until till)": ("until", ""), "versoos)": ("verso", ""), "demo-os)": ("demo", ""), "nullify-fied)": ("nullify", ""),
    "weed)": ("wee", ""), "£]": ("pound", ""), "hem(o": ("haem", "(o)-"), "pale(o": ("palae", "(o)-"),
    "infect(sb/ sth (with sth)": ("infect", "sb/sth (with sth)"), "pile (sth (up)": ("pile", "sth (up)"),
    "(pressure of pressure (to do sth)": ("pressure", "to do sth"), "(packed, squashed": ("sardine", "packed like sardines"),
    "meˆlée": ("mêlée", ""), "cå;piNsardine´es": ("sardine", ""), "e®mpMu\" pNsurveykpMu\"": ("survey", ""),
    "ÂkM.KiucmO\" qNresolutioni™an\"": ("resolution", ""), "buckle down to sth qNbucklei™anK¥j": ("buckle down", "to sth"),
    "v (-mm-)|wxw| chum up (withsb) (datedinfml)": ("chum up", "with sb"), "v (-mm-)|wxw| clam up": ("clam up", ""),
    "(not in the continuous tenses)|wxw| consist in sth/doing sth": ("consist in", "sth/doing sth"),
    "determination (to do sth) sit piuc;® Pt®Kc ;\" sitDatÂkM.Kiuc®Kc ;\" eKåc;ma®Kc ;\" qNdeterminationi™an \"":
        ("determination", "to do sth"),
    "press ahead/on (with sth) \" (Sklk ) Kr^;qutqutNxcqv \" qNpressi™anmp¥k Sklup qv \"": ("press ahead/on", "with sth"),
    "(erx;A ^g¥sl¨m¥oi;Burc ' BurcmtiuÖf) el;eTac . (qiuÖ) ”tigMpNpyramidkpMu ' ”tigMpMu Ana;m ¥a;rxieqa "
    "ek¥aktMu;m¥a;®Pc.“p^;eqa qK¥çoic ; g¨biman \" pirms \"": ("pyramid", ""),
    "the Metropolitan Police n [ Gp ]": ("the Metropolitan Police", ""),
}
# words run together, or a hyphen's space and a lost word, in AKK headwords: civildefence, Par- kinsonism
HEADWORD_WORDS = {
    "capfits": "cap fits", "CapeColoured": "Cape Coloured", "certifiedcheque": "certified cheque",
    "civildefence": "civil defence", "offcolour": "off colour", "comeabout": "come about",
    "commercialtraveller": "commercial traveller", "costumejewellery": "costume jewellery", "curryfavour": "curry favour",
    "hangtogether": "hang together", "anhonour": "an honour", "theidentical": "the identical", "jumpfrom": "jump from",
    "puppylove": "puppy love", "Par- kinsonism": "Parkinsonism", "tarmac- adam": "tarmacadam",
    "common- husband ns": "common-law husband", "common- wife": "common-law wife", "spectro- comb form": "spectro-",
}
HEADWORD_WORDS_RE = re.compile("|".join(r"\b%s(?!\w)" % re.escape(k) for k in sorted(HEADWORD_WORDS, key=len, reverse=True)))
# a space on one side of a hyphen ("call- girl", "cheque -book"; not "pre- and post-"), and "capitalize -ise",
# AKK's note that -ise is spelt too
HYPHEN_SPACE = re.compile(r"(?<=\w) -(?=\w)|(?<=\w)- (?!and\b|or\b)(?=\w)")
ISE_NOTE = re.compile(r"[,\s]+-is(?:e|ed|ing|ation)$")
# a stray slash after a word: "hedge/ (against sth)", "spread/ sth (out)" (not "bring/ get sth", a choice)
STRAY_SLASH = re.compile(r"(?<=\w)/\s*(?=\(|$)|^(?!(?:sb|sth)/)([\w-]+)/\s*(?=(?:sb|sth|[AB])(?![\w'’]))")
# "look up tsb", "walk intsth/sb": to and into that lost their o
LOST_O = [(re.compile(r"\bt(sb|sth)\b"), r"to \1"), (re.compile(r"\bint(sb|sth)\b"), r"into \1")]
# a grammar code in a headword: "quarters [pl]", "crudity [", "commencement [UCusu ]"
GRAMMAR_CODE = re.compile(r"\s*\[[^\]]*(?:\]|$)")
# a row whose headword is only the cut-off end of the row before's: "-iest)" after "catchy (-ier", "]", "] ~"
HEADWORD_TAIL = re.compile(r"\]|\]\s*~.*|C?usu ?\]|\[C usu|\[Gp\]|-\w+\)")
HEADWORD_MARKERS = {"sb", "sth", "sb's", "sth's"}


def headword_key(s):
    return re.sub(r"[\s-]", "", s.lower())


@functools.cache
def english_words():
    """Single English words (WordNet's and the CMU Pronouncing Dictionary's), to split AKK's run-together
    headwords; and the keys of WordNet's words and of every AKK headword with its brackets whole, to find
    where a broken headword's word ends."""
    words, known = set(), set()
    db = sqlite3.connect(f"file:{ROOT / 'data/akk/dictionary.db'}?mode=ro", uri=True)
    headwords = [h for h, in db.execute("select display_headword from entries")]
    for f in ("noun", "verb", "adj", "adv"):
        for line in (ROOT / f"data/wordnet/dict/index.{f}").read_text(encoding="latin-1").splitlines():
            if not line.startswith(" "):
                lemma = line.split()[0]
                known.add(headword_key(lemma.replace("_", " ")))
                if "_" not in lemma:
                    words.add(lemma.lower())
    for line in (ROOT / "data/cmudict/cmudict.dict").read_text(encoding="latin-1").splitlines():
        w = re.sub(r"\(\d+\)$", "", line.split(" ")[0].lower())
        if w.isalpha():
            words.add(w)
    for h in headwords:
        if h and h.count("(") == h.count(")"):
            known.add(headword_key(split_headword(h)[0]))
    return words, known


def unglue(token, words):
    """'callsbin' -> 'call sb in': sb or sth run into the words around it, split where every piece is a
    word; a real word (husband, asthma) stays."""
    low = token.lower()
    if low in words or not re.search("sb|sth", low):
        return token
    best = {0: (0, 0, [])}  # end -> (minus the sb and sth in it, pieces, the pieces), the most sb and sth first
    for i in range(len(low)):
        if i not in best:
            continue
        marks, n, pieces = best[i]
        for j in range(i + 1, len(low) + 1):
            mark = low[i:j] in HEADWORD_MARKERS
            if mark or (j - i > 1 and low[i:j] in words):
                cand = (marks - mark, n + 1, pieces + [token[i:j]])
                if j not in best or cand[:2] < best[j][:2]:
                    best[j] = cand
    got = best.get(len(low))
    return " ".join(got[2]) if got and got[0] else token


def fix_headword(h):
    """AKK's headword as (word, usage pattern), put right; None for a row whose headword is only the
    cut-off end of the row before's."""
    words, known = english_words()
    h = " ".join(h.split())
    if h in HEADWORD_FIXES:
        return HEADWORD_FIXES[h]
    if HEADWORD_TAIL.fullmatch(h):
        return None
    h = re.sub(r"\bhristmas", "Christmas", GRAMMAR_CODE.sub("", h)).strip().replace("´", "'")  # hristmas cake: its C went with a code
    for lost, put in LOST_O:
        h = lost.sub(put, h)
    h = HEADWORD_WORDS_RE.sub(lambda m: HEADWORD_WORDS[m.group(0)], h)
    h = HYPHEN_SPACE.sub("-", ISE_NOTE.sub("", h))
    h = re.sub(r"[A-Za-z']+", lambda m: unglue(m.group(0), words), h)
    h = STRAY_SLASH.sub(lambda m: (m.group(1) or "") + " ", h)
    # a stray comma, with the part of speech before it: "bowler hat,", "good-for-nothing n,"
    h = " ".join(re.sub(r"(?:\s+(?:n|adj|adv|prep|v))?,\s*(?=\(|$)", " ", h).split())
    depth, cut = 0, None
    for k, c in enumerate(h):
        depth += (c == "(") - (c == ")")
        if depth < 0:
            cut = k
            break
    if cut is None:
        # a ")" lost at the end: "keep on (at sb) (about sb", "catchy (-ier" (its -iest) is the next row)
        return split_headword(h.replace("(-ier", "(-ier,-iest") + ")" * depth if depth > 0 else h)
    # "X (also Y)" that lost its "(also": "armourer armorer)", "the wind)"; the word is the longest known one
    # at the start
    pre, post = h[:cut].strip(), h[cut + 1:].strip()
    front = pre.split(",")[0].split()
    if len(front) > 1 and front[0].lower() == "the":
        front = front[1:]
    base = next((" ".join(front[:n]) for n in range(len(front), 0, -1) if headword_key(" ".join(front[:n])) in known), pre)
    # after the bracket: a usage pattern ("(on sth)", "sb/sth (to sb)", "oneself"), or another form of the word
    pattern = post if re.match(r"\(|sb\b|sth\b|oneself\b", post) else ""
    if pattern.startswith("(") and pattern.endswith(")") and pattern.count("(") == 1:
        pattern = pattern[1:-1].strip()
    return base, pattern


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


def english_entries():
    """Headword -> display form and senses, from AKK."""
    entries = collections.OrderedDict()
    db = sqlite3.connect(f"file:{ROOT / 'data/akk/dictionary.db'}?mode=ro", uri=True)
    rows = []
    for headword, pos, definition in db.execute("select display_headword, pos, definition from entries order by id"):
        if not headword or not definition:
            continue
        head = fix_headword(headword)
        if head is None and not rows:
            continue
        base, pattern = head or (rows[-1][0], rows[-1][1][2])  # the end of the row before's headword: its word
        if definition.strip() == LOST_MARK and base.lower() in LOST_MARK_MEANING:
            definition = LOST_MARK_MEANING[base.lower()]
        item = field(clean(definition))
        sense = (base.lower(), pos_name(pos or ""), pattern)
        last = rows[-1][2] if rows and rows[-1][1] == sense else None
        # AKK split some words over two rows: ြ|ကိုတင် for ကြိုတင်, တ|ွဲသည် for တွဲသည်, အနက|် for အနက်
        if last and (re.fullmatch("[ျ-ှေ]+", last) or re.fullmatch("[က-အ]", last) and re.match("[ါ-ှ]", item)):
            rows[-1][2] = field(clean(last + item))
        elif last and item == "်" and re.search("[က-အ]$", last):
            rows[-1][2] = last + item
        else:
            rows.append([base, sense, item])
    for base, (key, pos, pattern), item in rows:
        e = entries.setdefault(key, {"word": base, "senses": collections.OrderedDict()})
        if not item or re.fullmatch("[ါ-ှ]+", item):  # a mark alone (့, ံ) means nothing
            continue
        # AKK's own patterns may repeat.
        items = e["senses"].setdefault((pos, pattern), [])
        if item not in items:
            items.append(item)
    print(f"English entries: {len(entries)} from AKK")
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


# The CMU Pronouncing Dictionary's ARPAbet in IPA, as US learners' dictionaries write it.
ARPABET = {
    "AA": "ɑ", "AE": "æ", "AO": "ɔ", "AW": "aʊ", "AY": "aɪ", "EH": "ɛ", "EY": "eɪ", "IH": "ɪ", "IY": "i",
    "OW": "oʊ", "OY": "ɔɪ", "UH": "ʊ", "UW": "u",
    "B": "b", "CH": "tʃ", "D": "d", "DH": "ð", "F": "f", "G": "ɡ", "HH": "h", "JH": "dʒ", "K": "k", "L": "l",
    "M": "m", "N": "n", "NG": "ŋ", "P": "p", "R": "r", "S": "s", "SH": "ʃ", "T": "t", "TH": "θ", "V": "v",
    "W": "w", "Y": "j", "Z": "z", "ZH": "ʒ",
}
# The consonants that can start an English syllable together, where a stress mark goes before them.
ONSETS = {tuple(o.split()) for o in (
    "P L|P R|B L|B R|T R|D R|K L|K R|G L|G R|F L|F R|TH R|SH R|S P|S T|S K|S M|S N|S L|S W|T W|D W|K W|G W|"
    "TH W|P Y|B Y|F Y|V Y|K Y|G Y|M Y|HH Y|S P L|S P R|S T R|S K R|S K W|S P Y|S K Y").split("|")}


def ipa(phones):
    """'AH0 B AW1 T' -> '/əˈbaʊt/': a stress mark before the stressed syllable (not on a word of one), the
    unstressed AH and ER as ə and ɚ."""
    phones = phones.split()
    vowels = [i for i, p in enumerate(phones) if p[-1].isdigit()]
    marks = {}
    if len(vowels) > 1:
        for n, i in enumerate(vowels):
            if phones[i][-1] not in ("1", "2"):
                continue
            start = vowels[n - 1] + 1 if n else 0
            cons = phones[start:i]
            onset = 0 if n else len(cons)
            if n:
                for size in (3, 2, 1):
                    if len(cons) >= size and (size == 1 and cons[-1] != "NG" or tuple(cons[-size:]) in ONSETS):
                        onset = size
                        break
            marks[i - onset] = "ˈ" if phones[i][-1] == "1" else "ˌ"
    out = []
    for i, p in enumerate(phones):
        out.append(marks.get(i, ""))
        base, stress = (p[:-1], p[-1]) if p[-1].isdigit() else (p, "")
        if base == "AH":
            out.append("ʌ" if stress in ("1", "2") else "ə")
        elif base == "ER":
            out.append("ɝ" if stress in ("1", "2") else "ɚ")
        else:
            out.append(ARPABET.get(base, ""))
    return "/" + "".join(out) + "/"


def cmudict(path):
    """English word in lower case -> its first pronunciation in IPA."""
    out = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.split("#")[0].strip()
        if not line:
            continue
        word, phones = line.split(" ", 1)
        if "(" not in word:
            out.setdefault(word.lower(), ipa(phones))
    return out


def wordnet_antonyms(dict_dir):
    """lemma -> [(pos, [opposites])] from WordNet's antonym pointers, which join words, not synsets."""
    out = collections.defaultdict(list)
    for name, file in [("noun", "noun"), ("verb", "verb"), ("adjective", "adj"), ("adverb", "adv")]:
        words_of, pointers = {}, []
        for line in (dict_dir / f"data.{file}").read_text(encoding="latin-1").splitlines():
            if line.startswith(" "):
                continue
            t = line.split()
            count = int(t[3], 16)
            words = [re.sub(r"\([a-z]+\)$", "", w).replace("_", " ") for w in t[4:4 + 2 * count:2]]
            words_of[t[0]] = words
            p = 4 + 2 * count
            for k in range(int(t[p])):
                symbol, offset, _pos, ends = t[p + 1 + 4 * k:p + 5 + 4 * k]
                if symbol == "!":
                    pointers.append((words, int(ends[:2], 16), offset, int(ends[2:], 16)))
        found = collections.defaultdict(list)
        for words, source, offset, target in pointers:
            targets = words_of.get(offset, [])
            if 0 < source <= len(words) and 0 < target <= len(targets) and targets[target - 1] not in found[words[source - 1].lower()]:
                found[words[source - 1].lower()].append(targets[target - 1])
        for lemma, opposites in found.items():
            out[lemma].append((name, opposites[:MAX_SYNONYMS]))
    return out


def phrase_words(phrase):
    """The words a phrase is listed under: hold/keep sb/sth at bay -> hold, keep, bay."""
    out = []
    for t in re.sub(r"[()\[\]/_…]", " ", phrase.lower().replace("’", "'")).split():
        t = t.strip(",.;:!?\"'")
        if t and t not in PHRASE_SKIP and t not in out:
            out.append(t)
    return out


def phrases_under(words, zipf):
    """Word in lower case -> the headwords of more than one word with it, the most common first."""
    found = collections.defaultdict(set)
    for w in words:
        if " " in w:
            for t in phrase_words(w):
                found[t].add(w)
    return {t: sorted(ps, key=lambda p: (-zipf(p), p.lower()))[:MAX_PHRASES] for t, ps in found.items()}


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
    """English headword in lower case -> (spelling, D and F lines), from data/new_work.txt when it is there."""
    out = collections.OrderedDict()
    if not NEW_WORK.exists():
        return out
    key = None
    for line in NEW_WORK.read_text(encoding="utf-8").splitlines():
        t = line.split("\t")
        if t[0] == "E":
            # a headword taken from AKK as it was broken ("callsbin [", "the Diaspora)"), put right as AKK's own
            head, word = fix_headword(t[1]), t[1]
            if head is None and key is not None:
                continue  # the end of the headword before
            if head and head != split_headword(" ".join(t[1].split())):
                word = f"{head[0]} ({head[1]})" if head[1] else head[0]
            key = word.lower()
            out.setdefault(key, (word, []))
        elif t[0] in ("D", "F") and key is not None:
            line = fix_garbled(line)
            if t[0] == "D" and not line.split("\t")[4].strip():
                continue  # its only meaning was the lost mark (best, billow, block: near duplicates)
            out[key][1].append(line)
    return out


def myanmar_words_of(item, wordset):
    """(score, word) for each Myanmar word of wordset a meaning gives: 0 the whole meaning, 1 a part of it,
    2 a part without its adjective, verb or adverb ending."""
    out = []
    bare = re.sub(r"\([^)]*\)|\[[^\]]*\]|_", "", item)
    whole = re.sub(r"\s+", "", bare)
    for part in re.split(f"[{MYANMAR_COMMA}{MYANMAR_STOP},;]", bare):
        part = re.sub(r"\s+", "", part)
        if not part:
            continue
        candidates = [part] + [part[: -len(x)] for x in ENDINGS if part.endswith(x) and len(part) > len(x) + 1]
        for rank, c in enumerate(candidates):
            if c in wordset:
                out.append((0 if c == whole else 1 if rank == 0 else 2, c))
                break
    return out


def written_reversed(written, wordset):
    """Myanmar word -> [(pos, English headword, definition)] from the written senses' Myanmar meanings,
    the best matches first, at most MAX_WRITTEN_REVERSED."""
    found = collections.defaultdict(list)
    for word, lines in written.values():
        for line in lines:
            t = line.split("\t")
            if t[0] != "D" or len(t) < 6 or not t[5]:
                continue
            for item in t[4].split("|"):
                for score, c in myanmar_words_of(item, wordset):
                    found[c].append((score, t[1], word, t[5]))
    result = {}
    for c, hits in found.items():
        hits.sort(key=lambda h: h[0])
        result[c] = list(dict.fromkeys((pos, english, definition) for _score, pos, english, definition in hits))[:MAX_WRITTEN_REVERSED]
    return result


def reverse(entries, wordset):
    """Myanmar word -> [(pos, English headword)] from the English entries' meanings."""
    found = collections.defaultdict(list)
    for e in entries.values():
        for (pos, _label), items in e["senses"].items():
            for item in items:
                for score, c in myanmar_words_of(item, wordset):
                    found[c].append((score, pos, e["word"]))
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
    synonyms = wordnet_synonyms(ROOT / "data/wordnet/dict")
    definitions = wordnet_definitions(ROOT / "data/wordnet/dict")
    # SaiDict's meanings count as English when AKK or WordNet has their words
    sai = saidict(known, set(entries) | set(definitions))
    sai_new = 0
    for w in sai:
        if w not in known:
            known.add(w)
            words.append(w)
            sai_new += 1
    reversed_ = reverse(entries, known)
    written = written_senses()
    written_lines = sum(len(d) for _, d in written.values())
    written_rev = written_reversed(written, known)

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
        # the written senses turned around: English headwords with their definitions
        mine = written_rev.get(w, [])
        for pos, english, definition in mine:
            block.append(f"R\t{pos}\t{field(english)}\t{definition}")
            shown.append(english)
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
        with_english += bool(senses) or bool(mine) or w in wiki or added
        wiki_only += not senses and not mine and w in wiki
        sai_only += not senses and not mine and w not in wiki and added
    # A word with no English: the words with English it is made of.
    for w, block in blocks:
        lines += block
        parts = None if w in first else parts_of(w, first)
        if parts:
            lines += [f"C\t{p}\t{'|'.join(first[p])}" for p in parts]
            with_parts += 1
    # AKK's English entries, then the headwords only the written senses have, as entries of their own
    english = [(key, e["word"]) for key, e in entries.items()] + [(key, w) for key, (w, _) in written.items() if key not in entries]
    new_entries = len(english) - len(entries)

    @functools.lru_cache(maxsize=None)
    def zipf(w):
        """How common a headword is, its stand-ins (sth, one's) and brackets left out."""
        return zipf_frequency(re.sub(r"\b(sth|sb|sb's|one's|oneself|etc)(?![\w'])|[/()]", " ", w), "en")

    phrases = phrases_under([field(w) for _, w in english], zipf)
    antonyms = wordnet_antonyms(ROOT / "data/wordnet/dict")
    prons = cmudict(ROOT / "data/cmudict/cmudict.dict")
    with_synonyms = with_definitions = with_antonyms = with_phrases = with_pron = 0
    for key, word in english:
        lines.append(f"E\t{field(word)}")
        if key in prons:
            lines.append(f"P\t{prons[key]}")
            with_pron += 1
        lines.append(f"Z\t{round(zipf(field(word)) * 10)}")
        for (pos, pattern), items in entries[key]["senses"].items() if key in entries else []:
            lines.append(f"S\t{pos}\t{field(pattern)}\t{'|'.join(items)}")
        # the written senses go after AKK's
        lines += written.get(key, (None, []))[1]
        for pos, definition, examples in definitions.get(key, []):
            lines.append(f"S\t{pos}\tWordNet\t{definition}" + (f"\t{'|'.join(examples)}" if examples else ""))
        with_definitions += key in definitions
        for pos, found in antonyms.get(key, []):
            lines.append(f"A\t{pos}\t{'|'.join(field(x) for x in found)}")
        with_antonyms += key in antonyms
        syn = synonyms.get(key, [])
        for pos, found in syn:
            lines.append(f"Y\t{pos}\t{'|'.join(field(x) for x in found)}")
        with_synonyms += bool(syn)
        mine = [p for p in phrases.get(key, []) if p.lower() != key] if " " not in key else []
        if mine:
            lines.append(f"W\t{'|'.join(mine)}")
            with_phrases += 1
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"Myanmar words: {len(words)}, {with_english} with English "
          f"({len(myordbok)} from MyOrdbok, {len(reversed_)} from AKK turned around, "
          f"{len(wiki)} from Wiktionary)")
    print(f"Wiktionary: {wiki_only} words have no other English, {new_words} words are new")
    print(f"SaiDict: {len(sai)} words, {sai_only} have no other English, {sai_new} words are new")
    print(f"Made of: {with_parts} of the {len(words) - with_english} words with no English show their parts")
    print(f"English entries: {len(english)}, {with_pron} with a pronunciation, {with_definitions} with WordNet definitions, "
          f"{with_synonyms} with WordNet synonyms, {with_antonyms} with WordNet opposites, "
          f"{with_phrases} with phrases")
    if written_lines:
        print(f"Written senses and word forms: {written_lines} lines from {NEW_WORK.name}, {new_entries} of their "
              f"headwords are new entries; {len(written_rev)} Myanmar words get written senses turned around")
    print(f"Wrote {OUT} ({OUT.stat().st_size:,} bytes)")


if __name__ == "__main__":
    sys.exit(main())
