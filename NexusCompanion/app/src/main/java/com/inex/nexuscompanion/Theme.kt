package com.inex.nexuscompanion

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalRippleConfiguration
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily

@Immutable
data class NexusColors(
    val dark: Boolean,
    val acc: Color,
    val bg: Color,
    val card: Color,
    val card2: Color,
    val tx: Color,
    val tx2: Color,
    val line: Color,
    val pri: Color,
    val onp: Color,
    val padBg: Color,
    val padBorder: Color,
    val danger: Color = Color(0xFFEA4335),
    val green: Color = Color(0xFF34A853),
    val greenDot: Color = Color(0xFF34C759),
)

private val LightNexusColors = NexusColors(
    dark = false,
    acc = Color(0xFF1A73E8),
    bg = Color(0xFFF6F7F9),
    card = Color(0xFFFFFFFF),
    card2 = Color(0xFFEEF0F3),
    tx = Color(0xFF1B1C1F),
    tx2 = Color(0xFF6B6F76),
    line = Color(0xFFE2E4E8),
    pri = Color(0xFF202124),
    onp = Color(0xFFFFFFFF),
    padBg = Color(0xFFFFFFFF),
    padBorder = Color(0xFF1B1C1F),
)

private val DarkNexusColors = NexusColors(
    dark = true,
    acc = Color(0xFF8AB4F8),
    bg = Color(0xFF000000),
    card = Color(0xFF101114),
    card2 = Color(0xFF1C1D22),
    tx = Color(0xFFFFFFFF),
    tx2 = Color(0xFF9B9EA5),
    line = Color(0xFF23252A),
    pri = Color(0xFFFFFFFF),
    onp = Color(0xFF000000),
    padBg = Color(0xFF000000),
    padBorder = Color(0xFF26282E),
)

val LocalNexusColors = staticCompositionLocalOf { LightNexusColors }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NexusTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val nx = if (dark) DarkNexusColors else LightNexusColors
    val m3Scheme = if (dark) {
        darkColorScheme(
            primary = nx.pri,
            onPrimary = nx.onp,
            secondary = nx.acc,
            background = nx.bg,
            onBackground = nx.tx,
            surface = nx.card,
            onSurface = nx.tx,
            onSurfaceVariant = nx.tx2,
            surfaceContainerLow = nx.card,
            surfaceContainer = nx.card2,
            surfaceContainerHigh = nx.card2,
            outline = nx.line,
            outlineVariant = nx.line,
            error = nx.danger,
        )
    } else {
        lightColorScheme(
            primary = nx.pri,
            onPrimary = nx.onp,
            secondary = nx.acc,
            background = nx.bg,
            onBackground = nx.tx,
            surface = nx.card,
            onSurface = nx.tx,
            onSurfaceVariant = nx.tx2,
            surfaceContainerLow = nx.card,
            surfaceContainer = nx.card2,
            surfaceContainerHigh = nx.card2,
            outline = nx.line,
            outlineVariant = nx.line,
            error = nx.danger,
        )
    }

    val baseTypo = Typography()
    val sansTypo = Typography(
        displayLarge = baseTypo.displayLarge.copy(fontFamily = FontFamily.SansSerif),
        displayMedium = baseTypo.displayMedium.copy(fontFamily = FontFamily.SansSerif),
        displaySmall = baseTypo.displaySmall.copy(fontFamily = FontFamily.SansSerif),
        headlineLarge = baseTypo.headlineLarge.copy(fontFamily = FontFamily.SansSerif),
        headlineMedium = baseTypo.headlineMedium.copy(fontFamily = FontFamily.SansSerif),
        headlineSmall = baseTypo.headlineSmall.copy(fontFamily = FontFamily.SansSerif),
        titleLarge = baseTypo.titleLarge.copy(fontFamily = FontFamily.SansSerif),
        titleMedium = baseTypo.titleMedium.copy(fontFamily = FontFamily.SansSerif),
        titleSmall = baseTypo.titleSmall.copy(fontFamily = FontFamily.SansSerif),
        bodyLarge = baseTypo.bodyLarge.copy(fontFamily = FontFamily.SansSerif),
        bodyMedium = baseTypo.bodyMedium.copy(fontFamily = FontFamily.SansSerif),
        bodySmall = baseTypo.bodySmall.copy(fontFamily = FontFamily.SansSerif),
        labelLarge = baseTypo.labelLarge.copy(fontFamily = FontFamily.SansSerif),
        labelMedium = baseTypo.labelMedium.copy(fontFamily = FontFamily.SansSerif),
        labelSmall = baseTypo.labelSmall.copy(fontFamily = FontFamily.SansSerif),
    )

    MaterialTheme(colorScheme = m3Scheme, typography = sansTypo) {
        CompositionLocalProvider(
            LocalNexusColors provides nx,
            LocalTextStyle provides TextStyle(fontFamily = FontFamily.SansSerif),
            LocalRippleConfiguration provides null,
            content = content,
        )
    }
}
