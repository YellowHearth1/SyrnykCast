package ua.syrnykcast.android.ui

import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Density
import androidx.core.view.WindowCompat
import ua.syrnykcast.core.ChannelLook
import ua.syrnykcast.core.LookScheme
import ua.syrnykcast.core.Rgb
import ua.syrnykcast.core.scheme

/**
 * Material 3 for the whole app (В-777): wallpaper colours on Android 12 and newer, Material's own
 * baseline scheme before. A brand seed colour for older phones is the owner's choice (ROADMAP).
 */
@Composable
fun SyrnykTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val colors = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            val context = LocalContext.current
            if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        }
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    MaterialTheme(colorScheme = colors, content = content)
}

/**
 * The channel's own colours and text size from `/api/v1/look` (В-162), drawn by the same stock
 * components: the look only fills the roles of a Material 3 scheme. With no usable look, which
 * includes Twitch, YouTube and the setting «Do not apply the channel's look» (В-163), the app's
 * own theme stays.
 */
@Composable
fun ChannelTheme(look: ChannelLook?, content: @Composable () -> Unit) {
    // Worked out once per look, not on every refresh of the stream's status.
    val colors = remember(look) { look?.usablePalette?.scheme()?.let(::colorScheme) }
    if (look == null || colors == null) {
        content()
        return
    }
    val light = look.palette.light
    // The status and navigation bar icons follow the channel's background, not the phone's mode.
    val window = LocalActivity.current?.window
    val view = LocalView.current
    DisposableEffect(window, view, light) {
        val bars = window?.let { WindowCompat.getInsetsController(it, view) }
        val before = bars?.isAppearanceLightStatusBars to bars?.isAppearanceLightNavigationBars
        bars?.isAppearanceLightStatusBars = light
        bars?.isAppearanceLightNavigationBars = light
        onDispose {
            before.first?.let { bars?.isAppearanceLightStatusBars = it }
            before.second?.let { bars?.isAppearanceLightNavigationBars = it }
        }
    }
    // The streamer's text size on top of the person's own system setting, as on the site.
    val density = LocalDensity.current
    val scaled = remember(density, look.layout.textScale) {
        Density(density.density, density.fontScale * look.layout.textScale / 100f)
    }
    CompositionLocalProvider(LocalDensity provides scaled) {
        MaterialTheme(colorScheme = colors, content = content)
    }
}

/** Every role of the scheme from the few colours [LookScheme] keeps readable together. */
private fun colorScheme(scheme: LookScheme): ColorScheme {
    fun color(rgb: Rgb) = Color(rgb.argb)
    val primary = color(scheme.primary)
    val onPrimary = color(scheme.onPrimary)
    val container = color(scheme.container)
    val onContainer = color(scheme.onContainer)
    val surface = color(scheme.surface)
    val onSurface = color(scheme.onSurface)
    val base = if (scheme.light) lightColorScheme() else darkColorScheme()
    return base.copy(
        primary = primary,
        onPrimary = onPrimary,
        primaryContainer = container,
        onPrimaryContainer = onContainer,
        inversePrimary = surface,
        secondary = primary,
        onSecondary = onPrimary,
        secondaryContainer = container,
        onSecondaryContainer = onContainer,
        tertiary = primary,
        onTertiary = onPrimary,
        tertiaryContainer = container,
        onTertiaryContainer = onContainer,
        background = surface,
        onBackground = onSurface,
        surface = surface,
        onSurface = onSurface,
        surfaceVariant = surface,
        onSurfaceVariant = color(scheme.onSurfaceVariant),
        surfaceTint = primary,
        inverseSurface = onSurface,
        inverseOnSurface = surface,
        error = color(scheme.error),
        onError = color(scheme.onError),
        errorContainer = container,
        onErrorContainer = color(scheme.error),
        outline = color(scheme.outline),
        outlineVariant = color(scheme.outlineVariant),
        surfaceBright = surface,
        surfaceDim = surface,
        surfaceContainerLowest = surface,
        surfaceContainerLow = surface,
        surfaceContainer = surface,
        surfaceContainerHigh = surface,
        surfaceContainerHighest = surface,
    )
}
