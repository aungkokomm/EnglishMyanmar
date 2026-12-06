package com.aungkokomm.englishmyanmar

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// The Windows app's palette, carried over so the two look like one product.
val Ink = Color(0xFF1F1F1F)
val Secondary = Color(0xFF5F5E5A)
val Muted = Color(0xFF888780)
val Line = Color(0xFFE5E5E5)
val Selection = Color(0xFFE6F1FB)
val SelectionText = Color(0xFF0C447C)
val Star = Color(0xFFBA7517)
val WarnBackground = Color(0xFFFAEEDA)
val WarnText = Color(0xFF854F0B)
val Paper = Color(0xFFFFFFFF)

@Composable
fun AppTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = lightColorScheme(
            primary = SelectionText,
            onPrimary = Color.White,
            background = Paper,
            onBackground = Ink,
            surface = Paper,
            onSurface = Ink,
            surfaceVariant = Selection,
            onSurfaceVariant = Secondary,
            outline = Line,
        ),
        content = content,
    )
}
