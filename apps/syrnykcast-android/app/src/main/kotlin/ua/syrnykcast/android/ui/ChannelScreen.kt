package ua.syrnykcast.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import ua.syrnykcast.android.R
import ua.syrnykcast.core.Channel
import ua.syrnykcast.core.ChannelLook
import ua.syrnykcast.core.StreamState
import ua.syrnykcast.core.parseLook

/**
 * One followed channel in its own look (В-162): what runs now, and the stream and the chat, which
 * open in the person's browser until the app has its own player (ROADMAP, stage 11).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChannelScreen(
    channel: Channel,
    stream: StreamState?,
    reachable: Boolean,
    look: ChannelLook?,
    onBack: () -> Unit,
    onOpenPage: (String) -> Unit,
) {
    ChannelTheme(look) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text(channel.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    navigationIcon = { BackButton(onBack) },
                )
            },
        ) { padding ->
            Column(
                modifier = Modifier
                    .padding(padding)
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(statusLine(channel, stream, reachable), style = MaterialTheme.typography.bodyLarge)
                Button(onClick = { onOpenPage(channel.watchPage()) }) { Text(stringResource(R.string.channel_watch)) }
                OutlinedButton(onClick = { onOpenPage(channel.chatPage()) }) { Text(stringResource(R.string.channel_chat)) }
            }
        }
    }
}

@Preview
@Composable
private fun ChannelScreenPreview() {
    val channel = Channel("https://stream.example.ua", "Канал Олени")
    val look = parseLook(
        """{"channel": {"palette": {"light": false, "bg": "#0e0e10", "panel": "#18181b", "raised": "#26262c",
           "line": "#2f2f35", "text": "#efeff1", "muted": "#adadb8", "accent": "#ffc83d", "danger": "#ff5c5c",
           "ok": "#4fd18b", "live": "#eb0400"}}}""",
    )
    SyrnykTheme(dark = true) {
        ChannelScreen(
            channel = channel,
            stream = StreamState(live = true, title = "Етер", game = "Hitman", viewers = 7),
            reachable = true,
            look = look,
            onBack = {},
            onOpenPage = {},
        )
    }
}
