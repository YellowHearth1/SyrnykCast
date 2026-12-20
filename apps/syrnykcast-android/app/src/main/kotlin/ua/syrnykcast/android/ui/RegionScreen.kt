package ua.syrnykcast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import ua.syrnykcast.android.R

private const val SUPPORT_URL = "https://standforukraine.com/"

/**
 * The refusal for a muscovite interface (AGENTS.md «Region policy», В-648…В-650): English first,
 * the Ukrainian text behind one button, as on the site (web/region.html) and in the Tauri app.
 * Calm and factual; nothing is stored or sent.
 */
@Composable
fun RegionScreen() {
    var ukrainian by rememberSaveable { mutableStateOf(false) }
    Scaffold { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            RegionText(R.string.region_title, R.string.region_text, R.string.region_support)
            if (ukrainian) {
                RegionText(R.string.region_title_uk, R.string.region_text_uk, R.string.region_support_uk)
            } else {
                TextButton(onClick = { ukrainian = true }) { Text(stringResource(R.string.region_ukrainian)) }
            }
        }
    }
}

/** One language of the refusal: the same three parts in English and in Ukrainian. */
@Composable
private fun RegionText(title: Int, text: Int, support: Int) {
    Text(
        stringResource(title),
        style = MaterialTheme.typography.headlineSmall,
        modifier = Modifier.semantics { heading() },
    )
    Text(stringResource(text), style = MaterialTheme.typography.bodyLarge)
    val link = stringResource(R.string.region_support_link)
    val supportText = stringResource(support)
    val linkStyle = TextLinkStyles(SpanStyle(color = MaterialTheme.colorScheme.primary, textDecoration = TextDecoration.Underline))
    Text(
        buildAnnotatedString {
            append(supportText)
            append(' ')
            withLink(LinkAnnotation.Url(SUPPORT_URL, linkStyle)) { append(link) }
        },
        style = MaterialTheme.typography.bodyLarge,
    )
}

@Preview
@Composable
private fun RegionScreenPreview() {
    SyrnykTheme(dark = true) { RegionScreen() }
}
