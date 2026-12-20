package ua.syrnykcast.android

import android.content.res.Resources
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import ua.syrnykcast.android.ui.ChannelsRoute
import ua.syrnykcast.android.ui.RegionScreen
import ua.syrnykcast.android.ui.SyrnykTheme
import ua.syrnykcast.core.namesMuscovite

/** The only screen host. Nothing heavy runs before the first frame (В-776). */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // AGENTS.md «Region policy»: with muscovite among the system languages the app shows the
        // refusal and does nothing else: no list is read, no site is asked.
        val closed = namesMuscovite(systemLanguages())
        setContent {
            SyrnykTheme {
                if (closed) RegionScreen() else ChannelsRoute()
            }
        }
    }

    /** The system's languages and the app's own one, which Android 13 lets people set apart. */
    private fun systemLanguages(): List<String> =
        listOf(Resources.getSystem().configuration.locales, resources.configuration.locales).flatMap { locales ->
            (0 until locales.size()).map { locales[it].toLanguageTag() }
        }
}
