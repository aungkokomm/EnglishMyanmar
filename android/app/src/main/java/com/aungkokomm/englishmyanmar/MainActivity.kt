package com.aungkokomm.englishmyanmar

import android.content.Intent
import android.os.Bundle
import android.speech.tts.TextToSpeech
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Clear
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material.icons.outlined.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.util.Locale

class MainActivity : ComponentActivity() {
    private lateinit var store: Store
    private var tts: TextToSpeech? = null
    private var canSpeak by mutableStateOf(false)
    private var shared by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        store = Store(this)
        shared = textToLookUp(intent)
        tts = TextToSpeech(this) { status ->
            if (status == TextToSpeech.SUCCESS) {
                tts?.language = Locale.US
                canSpeak = true
            }
        }
        setContent {
            AppTheme {
                Root(store, shared, canSpeak, ::speak)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        shared = textToLookUp(intent)
    }

    override fun onDestroy() {
        tts?.stop()
        tts?.shutdown()
        tts = null
        super.onDestroy()
    }

    private fun speak(word: String) {
        tts?.speak(word, TextToSpeech.QUEUE_FLUSH, null, "word")
    }

    /** Text shared from another app, or picked with "Look up" in the selection menu. */
    private fun textToLookUp(intent: Intent?): String? {
        val text = when (intent?.action) {
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
            Intent.ACTION_PROCESS_TEXT -> intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
            else -> null
        }
        return text?.trim()?.takeIf { it.isNotEmpty() }?.take(120)
    }
}

private fun isMyanmar(text: String) = text.any { it in '\u1000'..'\u109F' }

private sealed interface Item {
    data class Header(val title: String, val count: Int?) : Item
    data class Word(val word: String, val index: Int?, val marks: List<IntRange>, val starred: Boolean) : Item
    data class Banner(val text: String) : Item
    data class Hint(val text: String) : Item
}

@Composable
private fun Root(store: Store, shared: String?, canSpeak: Boolean, speak: (String) -> Unit) {
    val scope = rememberCoroutineScope()
    var words by remember { mutableIntStateOf(0) }
    var query by rememberSaveable { mutableStateOf("") }
    var result by remember { mutableStateOf<SearchResult?>(null) }
    var entry by remember { mutableStateOf<Entry?>(null) }
    var favourites by remember { mutableStateOf(store.favourites) }
    var recent by remember { mutableStateOf(store.recent) }
    var textSize by remember { mutableIntStateOf(store.textSize) }
    var settings by remember { mutableStateOf(false) }
    var about by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        words = withContext(Dispatchers.IO) { Dictionary.count() }
    }
    LaunchedEffect(shared) {
        if (!shared.isNullOrBlank()) query = shared
    }
    LaunchedEffect(query) {
        if (query.isBlank()) {
            result = null
            return@LaunchedEffect
        }
        delay(50)
        result = withContext(Dispatchers.IO) { Dictionary.search(query) }
    }

    fun toggleStar(word: String) {
        favourites = if (store.toggleFavourite(word)) favourites + word else favourites - word
    }

    fun open(index: Int?, word: String) {
        scope.launch {
            val at = index ?: withContext(Dispatchers.IO) { Dictionary.find(word) }
            if (at < 0) return@launch
            val shown = withContext(Dispatchers.IO) { Dictionary.details(at) } ?: return@launch
            entry = shown
            store.touch(shown.word)
            recent = store.recent
        }
    }

    fun lookUp(text: String) {
        scope.launch {
            val clean = withContext(Dispatchers.IO) { Dictionary.lookupForm(text) }
            entry = null
            query = clean
        }
    }

    BackHandler(entry != null) { entry = null }

    Surface(Modifier.fillMaxSize(), color = Paper) {
        val shown = entry
        if (words == 0) {
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = SelectionText)
            }
            return@Surface
        }
        if (shown == null) {
            SearchScreen(
                query = query,
                words = words,
                result = result,
                favourites = favourites,
                recent = recent,
                textSize = textSize,
                onQuery = { query = it },
                onOpen = ::open,
                onStar = ::toggleStar,
                onSettings = { settings = true },
            )
        } else {
            DetailScreen(
                entry = shown,
                starred = favourites.contains(shown.word),
                textSize = textSize,
                canSpeak = canSpeak && shown.kind == "en",
                onBack = { entry = null },
                onStar = { toggleStar(shown.word) },
                onLook = ::lookUp,
                onSpeak = { speak(shown.word) },
            )
        }
    }

    if (settings) {
        SettingsDialog(
            textSize = textSize,
            onTextSize = { textSize = it; store.textSize = it },
            onAbout = { settings = false; about = true },
            onClose = { settings = false },
        )
    }
    if (about) AboutDialog(onClose = { about = false })
}

@Composable
private fun SearchScreen(
    query: String,
    words: Int,
    result: SearchResult?,
    favourites: List<String>,
    recent: List<String>,
    textSize: Int,
    onQuery: (String) -> Unit,
    onOpen: (Int?, String) -> Unit,
    onStar: (String) -> Unit,
    onSettings: () -> Unit,
) {
    val scale = textSize / 100f
    val rows = remember(query, result, favourites, recent) {
        buildRows(query, result, favourites, recent)
    }
    Column(Modifier.fillMaxSize().statusBarsPadding().imePadding()) {
        Row(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 10.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Myanmar Dictionary", fontSize = (17 * scale).sp, fontWeight = FontWeight.SemiBold, color = Ink)
            Spacer(Modifier.weight(1f))
            IconButton(onClick = onSettings) {
                Icon(Icons.Filled.Settings, contentDescription = "Settings", tint = Muted)
            }
        }
        OutlinedTextField(
            value = query,
            onValueChange = onQuery,
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            placeholder = { Text("English or Myanmar", color = Muted, fontSize = (17 * scale).sp) },
            leadingIcon = { Icon(Icons.Filled.Search, contentDescription = null, tint = Muted) },
            trailingIcon = {
                if (query.isNotEmpty()) {
                    IconButton(onClick = { onQuery("") }) {
                        Icon(Icons.Filled.Clear, contentDescription = "Clear", tint = Muted)
                    }
                }
            },
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            textStyle = androidx.compose.ui.text.TextStyle(fontSize = (18 * scale).sp, color = Ink),
            colors = OutlinedTextFieldDefaults.colors(
                unfocusedBorderColor = Line,
                focusedBorderColor = SelectionText,
                cursorColor = SelectionText,
            ),
        )
        Text(
            statusText(query, words, result),
            modifier = Modifier.padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 6.dp),
            fontSize = (13 * scale).sp,
            color = Muted,
        )
        HorizontalDivider(color = Line)
        LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            items(rows) { row ->
                when (row) {
                    is Item.Header -> HeaderRow(row, scale)
                    is Item.Word -> WordRow(row, scale, onOpen, onStar)
                    is Item.Banner -> BannerRow(row.text, scale)
                    is Item.Hint -> Text(
                        row.text,
                        modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp),
                        fontSize = (13 * scale).sp,
                        color = Muted,
                    )
                }
            }
        }
    }
}

private fun buildRows(
    query: String,
    result: SearchResult?,
    favourites: List<String>,
    recent: List<String>,
): List<Item> {
    if (query.isBlank()) {
        val rows = mutableListOf<Item>()
        if (favourites.isNotEmpty()) {
            rows += Item.Header("Favourites", favourites.size)
            favourites.forEach { rows += Item.Word(it, null, emptyList(), true) }
        }
        val others = recent.filter { it !in favourites }
        if (others.isNotEmpty()) {
            rows += Item.Header("Recent", others.size)
            others.forEach { rows += Item.Word(it, null, emptyList(), false) }
        }
        if (rows.isEmpty()) {
            rows += Item.Hint("Star words to keep them here.")
            rows += Item.Hint("Share text to the app to look it up.")
        }
        return rows
    }
    val r = result ?: return emptyList()
    val rows = mutableListOf<Item>()
    if (r.hits.isEmpty()) {
        rows += Item.Banner(if (isMyanmar(query)) "Not in the word list" else "No word with that meaning")
        return rows
    }
    if (r.hits.first().group == "suggest") {
        rows += Item.Banner("Not in the word list. Did you mean")
    }
    var at = 0
    while (at < r.hits.size) {
        val group = r.hits[at].group
        var end = at
        while (end < r.hits.size && r.hits[end].group == group) end++
        val name = when (group) {
            "starts" -> "Starts with"
            "contains" -> "Contains"
            "english" -> "English"
            "meaning" -> "Myanmar"
            else -> ""
        }
        if (name.isNotEmpty()) rows += Item.Header(name, end - at)
        for (n in at until end) {
            val hit = r.hits[n]
            rows += Item.Word(hit.word, hit.entry, hit.marks, favourites.contains(hit.word))
        }
        at = end
    }
    return rows
}

private fun statusText(query: String, words: Int, result: SearchResult?): String {
    if (query.isBlank()) return "${"%,d".format(words)} words"
    val r = result ?: return "Searching"
    if (r.hits.isEmpty()) return "No match"
    val total = r.total
    val text = if (total == 1) "1 match" else "${"%,d".format(total)} matches"
    return if (total > r.hits.size) "$text · first ${r.hits.size}" else text
}

@Composable
private fun HeaderRow(row: Item.Header, scale: Float) {
    Row(
        Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 4.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        Text(row.title, fontSize = (12 * scale).sp, color = Muted)
        row.count?.let { Spacer(Modifier.width(8.dp)); Text("·", fontSize = (12 * scale).sp, color = Muted); Spacer(Modifier.width(8.dp)); Text("$it", fontSize = (12 * scale).sp, color = Muted) }
    }
}

@Composable
private fun WordRow(row: Item.Word, scale: Float, onOpen: (Int?, String) -> Unit, onStar: (String) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable { onOpen(row.index, row.word) }.padding(start = 20.dp, end = 6.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            marked(row),
            modifier = Modifier.weight(1f),
            fontSize = (17 * scale).sp,
            color = Ink,
        )
        IconButton(onClick = { onStar(row.word) }, modifier = Modifier.size(40.dp)) {
            if (row.starred) {
                Icon(Icons.Filled.Star, contentDescription = "Unstar", tint = Star, modifier = Modifier.size(20.dp))
            } else {
                Icon(Icons.Outlined.Star, contentDescription = "Star", tint = Muted, modifier = Modifier.size(20.dp))
            }
        }
    }
}

/** A suggestion underlines the letters that differ from what was typed, as Windows does. */
private fun marked(row: Item.Word): AnnotatedString = buildAnnotatedString {
    if (row.marks.isEmpty()) {
        append(row.word)
        return@buildAnnotatedString
    }
    var at = 0
    for (mark in row.marks) {
        if (mark.first > at) append(row.word.substring(at, mark.first.coerceAtMost(row.word.length)))
        val end = mark.last.coerceAtMost(row.word.length)
        if (mark.first < end) {
            withStyle(SpanStyle(textDecoration = TextDecoration.Underline)) {
                append(row.word.substring(mark.first, end))
            }
        }
        at = end
    }
    if (at < row.word.length) append(row.word.substring(at))
}

@Composable
private fun BannerRow(text: String, scale: Float) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
            .background(WarnBackground, RoundedCornerShape(8.dp))
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Text(text, fontSize = (14 * scale).sp, color = WarnText)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DetailScreen(
    entry: Entry,
    starred: Boolean,
    textSize: Int,
    canSpeak: Boolean,
    onBack: () -> Unit,
    onStar: () -> Unit,
    onLook: (String) -> Unit,
    onSpeak: () -> Unit,
) {
    val scale = textSize / 100f
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current

    Column(Modifier.fillMaxSize().statusBarsPadding()) {
        Row(
            Modifier.fillMaxWidth().padding(start = 4.dp, end = 6.dp, top = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { keyboard?.hide(); onBack() }) {
                Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Back", tint = Ink)
            }
            Spacer(Modifier.weight(1f))
            if (canSpeak) {
                IconButton(onClick = onSpeak) {
                    Icon(Icons.Filled.VolumeUp, contentDescription = "Read aloud", tint = Muted)
                }
            }
            IconButton(onClick = { clipboard.setText(AnnotatedString(entry.copy)) }) {
                Icon(Icons.Filled.ContentCopy, contentDescription = "Copy the entry", tint = Muted)
            }
            IconButton(onClick = {
                val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, entry.copy)
                context.startActivity(Intent.createChooser(send, "Share"))
            }) {
                Icon(Icons.Filled.Share, contentDescription = "Share", tint = Muted)
            }
            IconButton(onClick = onStar) {
                if (starred) {
                    Icon(Icons.Filled.Star, contentDescription = "Unstar", tint = Star)
                } else {
                    Icon(Icons.Outlined.Star, contentDescription = "Star", tint = Muted)
                }
            }
        }
        HorizontalDivider(color = Line)
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .navigationBarsPadding()
                .padding(start = 20.dp, end = 20.dp, top = 10.dp, bottom = 32.dp),
        ) {
            Title(entry, scale)
            entry.forms.forEach { form ->
                Spacer(Modifier.height(14.dp))
                if (form.pos.isNotEmpty()) Caption(form.pos, scale)
                Row {
                    Text("${form.kind} of ", fontSize = (15 * scale).sp, color = Secondary)
                    Link(form.headword, scale, onLook)
                }
                if (form.items.isNotEmpty()) {
                    Links(form.items, if (entry.kind == "en") "\u104A " else ", ", scale, onLook)
                }
            }
            if (entry.groups.isEmpty() && entry.forms.isEmpty()) {
                Spacer(Modifier.height(16.dp))
                Text("No English meaning for this word yet.", fontSize = (16 * scale).sp, color = Muted)
                if (entry.parts.isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    HorizontalDivider(color = Line)
                    Spacer(Modifier.height(14.dp))
                    Caption("Made of", scale)
                    entry.parts.forEach { (part, meanings) ->
                        Row(Modifier.padding(vertical = 3.dp)) {
                            Link(part, scale, onLook)
                            Spacer(Modifier.width(10.dp))
                            Text(meanings.joinToString(", "), fontSize = (15 * scale).sp, color = Secondary)
                        }
                    }
                }
            }
            entry.groups.forEach { group ->
                if (group.title.isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    Caption(group.title, scale)
                }
                group.senses.forEach { sense ->
                    SenseRow(sense, scale, onLook)
                }
            }
            if (entry.opposites.isNotEmpty()) {
                SectionDivider(scale)
                Caption("Opposites", scale)
                Pairs(entry.opposites, scale, onLook)
            }
            if (entry.synonyms.isNotEmpty()) {
                SectionDivider(scale)
                Caption("Synonyms", scale)
                Pairs(entry.synonyms, scale, onLook)
            }
            if (entry.phrases.isNotEmpty()) {
                SectionDivider(scale)
                Caption("Phrases", scale)
                Links(entry.phrases, "  ·  ", scale, onLook)
            }
        }
    }
}

@Composable
private fun Title(entry: Entry, scale: Float) {
    val after = listOf(entry.pron, entry.common).filter { it.isNotEmpty() }.joinToString("  ·  ")
    val title = buildAnnotatedString {
        withStyle(SpanStyle(fontSize = (30 * scale).sp, fontWeight = FontWeight.SemiBold, color = Ink)) { append(entry.word) }
        if (after.isNotEmpty()) {
            withStyle(SpanStyle(fontSize = (15 * scale).sp, color = Muted)) { append("   $after") }
        }
    }
    Text(title, lineHeight = (38 * scale).sp)
}

@Composable
private fun Caption(text: String, scale: Float) {
    Text(text, fontSize = (13 * scale).sp, color = Muted, modifier = Modifier.padding(top = 14.dp, bottom = 4.dp))
}

@Composable
private fun SectionDivider(scale: Float) {
    Spacer(Modifier.height(16.dp))
    HorizontalDivider(color = Line)
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SenseRow(sense: Sense, scale: Float, onLook: (String) -> Unit) {
    Row(Modifier.padding(top = 10.dp)) {
        if (sense.number > 0) {
            Text(
                "${sense.number}",
                modifier = Modifier.width(24.dp),
                fontSize = (13 * scale).sp,
                color = Muted,
            )
        }
        Column(Modifier.weight(1f)) {
            if (sense.pattern.isNotEmpty()) {
                Text(sense.pattern, fontSize = (14 * scale).sp, color = Secondary, modifier = Modifier.padding(bottom = 2.dp))
            }
            when {
                sense.wordnet -> if (sense.meanings.isNotEmpty()) {
                    Text(sense.meanings.joinToString("; "), fontSize = (16 * scale).sp, color = Ink)
                }
                sense.meanings.isNotEmpty() -> Links(sense.meanings, if (sense.meanings.first().any(::isMyanmarChar)) "\u104A " else ", ", scale, onLook)
            }
            if (sense.notes.isNotEmpty()) {
                Text(sense.notes.joinToString(", "), fontSize = (14 * scale).sp, color = Secondary)
            }
            if (sense.definition.isNotEmpty()) {
                Text(sense.definition, fontSize = (16 * scale).sp, color = Ink, modifier = Modifier.padding(top = 2.dp))
            }
            if (sense.example.isNotEmpty() || sense.exampleMm.isNotEmpty()) {
                Quoted(sense.example, sense.exampleMm, scale)
            }
            sense.more.forEach { Quoted(it, "", scale) }
        }
    }
}

private fun isMyanmarChar(c: Char) = c in '\u1000'..'\u109F'

@Composable
private fun Quoted(english: String, myanmar: String, scale: Float) {
    Row(Modifier.padding(top = 4.dp, start = 4.dp).height(IntrinsicSize.Min)) {
        Box(Modifier.width(2.dp).fillMaxHeight().background(Color(0xFFC4C4C4)))
        Spacer(Modifier.width(10.dp))
        Column {
            if (english.isNotEmpty()) Text(english, fontSize = (14 * scale).sp, color = Secondary, fontStyle = FontStyle.Italic)
            if (myanmar.isNotEmpty()) Text(myanmar, fontSize = (16 * scale).sp, color = Secondary)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Links(items: List<String>, separator: String, scale: Float, onLook: (String) -> Unit) {
    FlowRow {
        items.forEachIndexed { n, item ->
            Text(
                item,
                fontSize = (16 * scale).sp,
                color = SelectionText,
                modifier = Modifier.clickable { onLook(item) },
            )
            if (n < items.size - 1) Text(separator, fontSize = (16 * scale).sp, color = Secondary)
        }
    }
}

@Composable
private fun Link(text: String, scale: Float, onLook: (String) -> Unit) {
    Text(
        text,
        fontSize = (16 * scale).sp,
        color = SelectionText,
        modifier = Modifier.clickable { onLook(text) },
    )
}

@Composable
private fun Pairs(pairs: List<Pair<String, List<String>>>, scale: Float, onLook: (String) -> Unit) {
    pairs.forEach { (pos, words) ->
        Row(Modifier.padding(vertical = 2.dp)) {
            Text(pos, modifier = Modifier.width(64.dp), fontSize = (12 * scale).sp, color = Muted)
            Box(Modifier.weight(1f)) { Links(words, ", ", scale, onLook) }
        }
    }
}

@Composable
private fun SettingsDialog(textSize: Int, onTextSize: (Int) -> Unit, onAbout: () -> Unit, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Settings") },
        text = {
            Column {
                Text("Text size: $textSize%", color = Ink, fontSize = 15.sp)
                Slider(
                    value = textSize.toFloat(),
                    onValueChange = { onTextSize(it.toInt().coerceIn(80, 200)) },
                    valueRange = 80f..200f,
                )
                Text(
                    "English or Myanmar, in one box.",
                    fontSize = (16 * textSize / 100f).sp,
                    color = Ink,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Close") } },
        dismissButton = { TextButton(onClick = onAbout) { Text("About") } },
    )
}

@Composable
private fun AboutDialog(onClose: () -> Unit) {
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("English ⇄ Myanmar Dictionary") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text("Version ${BuildConfig.VERSION_NAME}", color = Muted, fontSize = 13.sp)
                Spacer(Modifier.height(12.dp))
                Text(
                    "Words from AKK's English-Myanmar Dictionary, MyOrdbok, English Wiktionary, " +
                        "SaiDict, WordNet 3.0, the CMU Pronouncing Dictionary, wordfreq and " +
                        "mymr-lang-resources. Each keeps its own licence.",
                    color = Secondary,
                    fontSize = 15.sp,
                )
                Spacer(Modifier.height(12.dp))
                Text(
                    "github.com/aungkokomm/EnglishMyanmar",
                    color = SelectionText,
                    fontSize = 15.sp,
                    modifier = Modifier.clickable {
                        context.startActivity(
                            Intent(Intent.ACTION_VIEW, android.net.Uri.parse("https://github.com/aungkokomm/EnglishMyanmar")),
                        )
                    },
                )
                Spacer(Modifier.height(6.dp))
                Text("Made by Aung Ko Ko. MIT licence.", color = Secondary, fontSize = 15.sp)
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Close") } },
    )
}
