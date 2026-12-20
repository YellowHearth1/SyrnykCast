package ua.syrnykcast.android.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ua.syrnykcast.android.AddDialog
import ua.syrnykcast.android.AddProblem
import ua.syrnykcast.android.ChannelsUiState
import ua.syrnykcast.android.ChannelsViewModel
import ua.syrnykcast.android.R
import ua.syrnykcast.core.Channel
import ua.syrnykcast.core.Source
import ua.syrnykcast.core.StreamState

/** Once a minute, like the Tauri app, and only while the screen is visible. */
private const val REFRESH_MS = 60_000L

/**
 * Wires the screens to their state holder and moves between them: the list, a channel and the
 * settings. Two screens deep at most, so plain state and the system back gesture are enough.
 */
@Composable
fun ChannelsRoute(viewModel: ChannelsViewModel = viewModel()) {
    val state by viewModel.uiState.collectAsStateWithLifecycle()
    val lifecycleOwner = LocalLifecycleOwner.current
    // Only SyrnykCast sites have a status to ask; a new or removed one asks them again at once.
    val bases = state.channels.filter { it.source == Source.SyrnykCast }.map { it.base }.toSet()
    LaunchedEffect(lifecycleOwner, bases) {
        if (bases.isEmpty()) return@LaunchedEffect
        lifecycleOwner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                viewModel.refresh(bases)
                delay(REFRESH_MS)
            }
        }
    }
    val context = LocalContext.current
    // Followed channels only: the page opens in the person's own browser.
    val openPage: (String) -> Unit = { address ->
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(address)))
        } catch (_: ActivityNotFoundException) {
            // No browser on the device; nothing else to open it with.
        }
    }
    var openedBase by rememberSaveable { mutableStateOf<String?>(null) }
    var settingsOpen by rememberSaveable { mutableStateOf(false) }
    // Kept here, so the list is where the person left it after a channel's screen.
    val listState = rememberLazyListState()
    val opened = openedBase?.let { base -> state.channels.firstOrNull { it.base == base } }
    // A channel that is gone closes its screen for good, so adding it again does not reopen it.
    LaunchedEffect(state.loaded, opened) {
        if (state.loaded && opened == null) openedBase = null
    }
    when {
        settingsOpen -> {
            BackHandler { settingsOpen = false }
            SettingsScreen(ownLook = state.ownLook, onOwnLook = viewModel::setOwnLook, onBack = { settingsOpen = false })
        }
        opened != null -> {
            BackHandler { openedBase = null }
            LaunchedEffect(opened.base) { viewModel.loadLook(opened) }
            ChannelScreen(
                channel = opened,
                stream = state.streams[opened.base],
                reachable = opened.base !in state.unreachable,
                look = state.looks[opened.base]?.takeUnless { state.ownLook },
                onBack = { openedBase = null },
                onOpenPage = openPage,
            )
        }
        else -> ChannelsScreen(
            state = state,
            listState = listState,
            actions = ChannelsActions(
                open = { channel -> openedBase = channel.base },
                openSettings = { settingsOpen = true },
                openAdd = viewModel::openAdd,
                closeAdd = viewModel::closeAdd,
                addEdited = viewModel::addEdited,
                add = viewModel::add,
                remove = viewModel::remove,
                removedShown = viewModel::removedShown,
                restore = viewModel::restore,
                problemShown = viewModel::problemShown,
            ),
        )
    }
}

/** What the list screen can ask for; the state holder does the work. */
class ChannelsActions(
    /** Shows the channel's own screen. */
    val open: (Channel) -> Unit = {},
    val openSettings: () -> Unit = {},
    val openAdd: () -> Unit = {},
    val closeAdd: () -> Unit = {},
    val addEdited: () -> Unit = {},
    val add: (String) -> Unit = {},
    val remove: (String) -> Unit = {},
    val removedShown: () -> Unit = {},
    val restore: (Channel, Int) -> Unit = { _, _ -> },
    val problemShown: () -> Unit = {},
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChannelsScreen(
    state: ChannelsUiState,
    actions: ChannelsActions,
    listState: LazyListState = rememberLazyListState(),
) {
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    // Each message goes to the snackbar's own scope, so clearing it in the state does not cut it short.
    LaunchedEffect(state.problem) {
        val problem = state.problem ?: return@LaunchedEffect
        scope.launch { snackbar.showSnackbar(context.getString(problem)) }
        actions.problemShown()
    }
    LaunchedEffect(state.removed) {
        val removed = state.removed ?: return@LaunchedEffect
        scope.launch {
            val result = snackbar.showSnackbar(
                message = context.getString(R.string.channel_removed, removed.channel.name),
                actionLabel = context.getString(R.string.undo),
                duration = SnackbarDuration.Long,
            )
            if (result == SnackbarResult.ActionPerformed) actions.restore(removed.channel, removed.index)
        }
        actions.removedShown()
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.channels_title)) },
                actions = {
                    IconButton(onClick = actions.openSettings) {
                        Icon(Icons.Filled.Settings, contentDescription = stringResource(R.string.settings_title))
                    }
                },
            )
        },
        floatingActionButton = {
            FloatingActionButton(onClick = actions.openAdd) {
                Icon(Icons.Filled.Add, contentDescription = stringResource(R.string.channel_add))
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        val message = state.listProblem ?: R.string.channels_empty.takeIf { state.channels.isEmpty() }
        // Until the saved list is read the screen stays blank, so «no channels» never flashes.
        if (state.loaded && message != null) {
            Box(Modifier.fillMaxSize().padding(padding).padding(24.dp), contentAlignment = Alignment.Center) {
                Text(stringResource(message), style = MaterialTheme.typography.bodyLarge)
            }
        } else if (state.loaded) {
            LazyColumn(state = listState, contentPadding = padding) {
                items(state.channels, key = { it.base }) { channel ->
                    ChannelRow(
                        channel = channel,
                        stream = state.streams[channel.base],
                        reachable = channel.base !in state.unreachable,
                        onOpen = { actions.open(channel) },
                        onRemove = { actions.remove(channel.base) },
                    )
                }
            }
        }
    }
    state.adding?.let { dialog -> AddChannelDialog(dialog, actions) }
}

/** One followed channel; the same row for every source. */
@Composable
private fun ChannelRow(
    channel: Channel,
    stream: StreamState?,
    reachable: Boolean,
    onOpen: () -> Unit,
    onRemove: () -> Unit,
) {
    ListItem(
        modifier = Modifier.clickable(onClickLabel = stringResource(R.string.channel_open), onClick = onOpen),
        headlineContent = { Text(channel.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Text(statusLine(channel, stream, reachable), maxLines = 2, overflow = TextOverflow.Ellipsis)
        },
        trailingContent = {
            IconButton(onClick = onRemove) {
                Icon(Icons.Filled.Delete, contentDescription = stringResource(R.string.channel_remove, channel.name))
            }
        },
    )
}

/**
 * What a channel does now: the source, or what the site last said, with «LIVE» marked first. The
 * second line of a row and the first line of the channel's screen.
 */
@Composable
internal fun statusLine(channel: Channel, stream: StreamState?, reachable: Boolean): AnnotatedString {
    val parts = mutableListOf<String>()
    if (!reachable) parts += stringResource(R.string.no_connection)
    when {
        channel.source == Source.Twitch -> parts += stringResource(R.string.source_twitch)
        channel.source == Source.YouTube -> parts += stringResource(R.string.source_youtube)
        stream == null -> Unit
        // The last answer stays on screen when the site stops answering, after «No connection».
        stream.live -> parts += listOf(stream.title, stream.game, stringResource(R.string.viewers, stream.viewers))
        else -> parts += stringResource(R.string.offline)
    }
    val live = stream?.live == true
    val liveLabel = stringResource(R.string.live)
    val liveColor = MaterialTheme.colorScheme.error
    return buildAnnotatedString {
        if (live) {
            withStyle(SpanStyle(color = liveColor, fontWeight = FontWeight.Bold)) { append(liveLabel) }
            append(" · ")
        }
        append(parts.filter { it.isNotEmpty() }.joinToString(" · "))
    }
}

@Composable
private fun AddChannelDialog(dialog: AddDialog, actions: ChannelsActions) {
    var text by rememberSaveable { mutableStateOf("") }
    val context = LocalContext.current
    val problem = when (val shown = dialog.problem) {
        null -> null
        is AddProblem.Text -> if (shown.count == null) context.getString(shown.id) else context.getString(shown.id, shown.count)
        is AddProblem.Blocked -> {
            val ukrainian = context.getString(R.string.reason_language) == "uk"
            context.getString(R.string.error_blocked, if (ukrainian) shown.site.reasonUk else shown.site.reasonEn)
        }
    }
    val submit = { if (!dialog.busy && text.isNotBlank()) actions.add(text) }
    AlertDialog(
        onDismissRequest = actions.closeAdd,
        title = { Text(stringResource(R.string.channel_add)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = {
                    text = it
                    actions.addEdited()
                },
                label = { Text(stringResource(R.string.channel_address)) },
                placeholder = { Text(stringResource(R.string.channel_address_hint)) },
                singleLine = true,
                enabled = !dialog.busy,
                isError = problem != null,
                supportingText = if (problem != null) {
                    { Text(problem) }
                } else {
                    null
                },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { submit() }),
            )
        },
        confirmButton = {
            TextButton(onClick = { submit() }, enabled = !dialog.busy && text.isNotBlank()) {
                Text(stringResource(if (dialog.busy) R.string.channel_adding else R.string.channel_follow))
            }
        },
        dismissButton = { TextButton(onClick = actions.closeAdd) { Text(stringResource(R.string.cancel)) } },
    )
}

@Preview
@Composable
private fun ChannelsScreenPreview() {
    val live = Channel("https://stream.example.ua", "Канал Олени")
    val twitch = Channel("https://www.twitch.tv/olena_ua", "olena_ua")
    SyrnykTheme(dark = true) {
        ChannelsScreen(
            state = ChannelsUiState(
                loaded = true,
                channels = listOf(live, twitch),
                streams = mapOf(live.base to StreamState(live = true, title = "Етер", game = "Hitman", viewers = 7)),
            ),
            actions = ChannelsActions(),
        )
    }
}
