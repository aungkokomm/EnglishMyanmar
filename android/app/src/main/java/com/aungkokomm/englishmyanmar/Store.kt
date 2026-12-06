package com.aungkokomm.englishmyanmar

import android.content.Context

/**
 * The user's own data: favourites, recents and the text size, in SharedPreferences.
 * Plain newline-separated text, the same shape the Windows app writes to its files.
 */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences("EnglishMyanmar", Context.MODE_PRIVATE)

    var favourites: List<String>
        get() = lines(prefs.getString(FAVOURITES, ""))
        set(value) = prefs.edit().putString(FAVOURITES, value.joinToString("\n")).apply()

    var recent: List<String>
        get() = lines(prefs.getString(RECENT, ""))
        set(value) = prefs.edit().putString(RECENT, value.joinToString("\n")).apply()

    var textSize: Int
        get() = prefs.getInt(TEXT_SIZE, 100).coerceIn(SIZES)
        set(value) = prefs.edit().putInt(TEXT_SIZE, value.coerceIn(SIZES)).apply()

    fun isFavourite(word: String) = favourites.contains(word)

    /** Stars or unstars `word`; returns whether it is starred now. */
    fun toggleFavourite(word: String): Boolean {
        val now = favourites
        val starred = !now.contains(word)
        favourites = if (starred) now + word else now - word
        return starred
    }

    fun touch(word: String) {
        recent = (listOf(word) + recent.filter { it != word }).take(50)
    }

    private fun lines(text: String?) = text.orEmpty().lines().map { it.trim() }.filter { it.isNotEmpty() }

    private companion object {
        const val FAVOURITES = "favourites"
        const val RECENT = "recent"
        const val TEXT_SIZE = "text_size"
        val SIZES = 80..200
    }
}
