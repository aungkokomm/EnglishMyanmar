package com.aungkokomm.englishmyanmar

import org.json.JSONArray
import org.json.JSONObject

/**
 * The dictionary, straight from src/words.rs: the same parser, the same ranking and the
 * same captions as the Windows app, reached through five JNI calls that speak JSON.
 */
object Dictionary {
    init {
        System.loadLibrary("englishmyanmar")
    }

    external fun nativeCount(): Int
    external fun nativeFind(word: String): Int
    external fun nativeSearch(query: String, limit: Int): String
    external fun nativeDetails(index: Int): String
    external fun nativeLookupForm(item: String): String

    /** How many rows a search returns; the rest exist but a phone can't show 20,000. */
    const val LIMIT = 500

    fun count(): Int = nativeCount()

    fun find(word: String): Int = nativeFind(word)

    fun search(query: String): SearchResult {
        val json = JSONObject(nativeSearch(query, LIMIT))
        val hits = json.getJSONArray("hits")
        return SearchResult(json.getInt("n"), (0 until hits.length()).map { hit(hits.getJSONObject(it)) })
    }

    fun details(index: Int): Entry? {
        val json = nativeDetails(index)
        if (json == "null" || json.isBlank()) return null
        return entry(JSONObject(json))
    }

    /** What a clicked meaning, synonym or phrase becomes before it is searched for. */
    fun lookupForm(item: String): String = nativeLookupForm(item)

    private fun hit(o: JSONObject): Hit {
        val marks = o.getJSONArray("m")
        return Hit(
            entry = o.getInt("i"),
            word = o.getString("w"),
            kind = o.getString("k"),
            group = o.getString("g"),
            common = o.getInt("c"),
            marks = (0 until marks.length()).map {
                val r = marks.getJSONArray(it)
                r.getInt(0) until r.getInt(1)
            },
        )
    }

    private fun strings(a: JSONArray): List<String> = (0 until a.length()).map { a.getString(it) }

    private fun pairs(a: JSONArray): List<Pair<String, List<String>>> = (0 until a.length()).map {
        val p = a.getJSONArray(it)
        p.getString(0) to strings(p.getJSONArray(1))
    }

    private fun forms(a: JSONArray): List<Form> = (0 until a.length()).map {
        val f = a.getJSONObject(it)
        Form(f.getString("pos"), f.getString("kind"), f.getString("headword"), strings(f.getJSONArray("items")))
    }

    private fun groups(a: JSONArray): List<SenseGroup> = (0 until a.length()).map {
        val g = a.getJSONObject(it)
        val senses = g.getJSONArray("senses")
        SenseGroup(
            g.getString("title"),
            g.getBoolean("numbered"),
            (0 until senses.length()).map { n ->
                val s = senses.getJSONObject(n)
                Sense(
                    number = s.getInt("n"),
                    pattern = s.getString("pattern"),
                    meanings = strings(s.getJSONArray("meanings")),
                    notes = strings(s.getJSONArray("notes")),
                    definition = s.getString("definition"),
                    example = s.getString("example"),
                    exampleMm = s.getString("exampleMm"),
                    more = strings(s.getJSONArray("more")),
                    wordnet = s.getBoolean("wordnet"),
                )
            },
        )
    }

    private fun entry(o: JSONObject) = Entry(
        index = o.getInt("i"),
        word = o.getString("w"),
        kind = o.getString("k"),
        pron = o.getString("pron"),
        common = o.getString("common"),
        copy = o.getString("copy"),
        forms = forms(o.getJSONArray("forms")),
        parts = pairs(o.getJSONArray("parts")),
        groups = groups(o.getJSONArray("groups")),
        opposites = pairs(o.getJSONArray("opposites")),
        synonyms = pairs(o.getJSONArray("synonyms")),
        phrases = strings(o.getJSONArray("phrases")),
    )
}

data class Hit(
    val entry: Int,
    val word: String,
    val kind: String,
    val group: String,
    val common: Int,
    val marks: List<IntRange>,
)

data class SearchResult(val total: Int, val hits: List<Hit>)

data class Form(val pos: String, val kind: String, val headword: String, val items: List<String>)

data class Sense(
    val number: Int,
    val pattern: String,
    val meanings: List<String>,
    val notes: List<String>,
    val definition: String,
    val example: String,
    val exampleMm: String,
    val more: List<String>,
    val wordnet: Boolean,
)

data class SenseGroup(val title: String, val numbered: Boolean, val senses: List<Sense>)

data class Entry(
    val index: Int,
    val word: String,
    val kind: String,
    val pron: String,
    val common: String,
    val copy: String,
    val forms: List<Form>,
    val parts: List<Pair<String, List<String>>>,
    val groups: List<SenseGroup>,
    val opposites: List<Pair<String, List<String>>>,
    val synonyms: List<Pair<String, List<String>>>,
    val phrases: List<String>,
)
