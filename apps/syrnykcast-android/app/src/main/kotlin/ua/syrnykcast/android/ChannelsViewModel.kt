package ua.syrnykcast.android

import android.app.Application
import android.content.Context
import androidx.annotation.StringRes
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import ua.syrnykcast.core.AddressError
import ua.syrnykcast.core.BlockedSite
import ua.syrnykcast.core.BlockedSites
import ua.syrnykcast.core.Channel
import ua.syrnykcast.core.ChannelInfo
import ua.syrnykcast.core.ChannelLook
import ua.syrnykcast.core.Library
import ua.syrnykcast.core.LibraryError
import ua.syrnykcast.core.LibraryResult
import ua.syrnykcast.core.MAX_CHANNELS
import ua.syrnykcast.core.ParsedAddress
import ua.syrnykcast.core.SiteClient
import ua.syrnykcast.core.Source
import ua.syrnykcast.core.StreamState
import ua.syrnykcast.core.parseAddress

/** What the channel list shows. Immutable, so Compose skips rows that did not change. */
data class ChannelsUiState(
    /** False until the saved list was read; the screen shows nothing meanwhile. */
    val loaded: Boolean = false,
    val channels: List<Channel> = emptyList(),
    /** Latest answer of each SyrnykCast site, by its address; missing until it answers once. */
    val streams: Map<String, StreamState> = emptyMap(),
    /** Sites that did not answer the latest question; their last known state stays shown. */
    val unreachable: Set<String> = emptySet(),
    /** The saved list cannot be used: it stays on screen in place of the list. */
    @StringRes val listProblem: Int? = null,
    /** A one-off problem for the snackbar; cleared once shown. */
    @StringRes val problem: Int? = null,
    /** The add dialog while it is open; it lives here so turning the phone does not drop an add. */
    val adding: AddDialog? = null,
    /** A channel that was just removed, for the snackbar that offers to bring it back. */
    val removed: Removed? = null,
    /** The look of each SyrnykCast site whose screen was opened, by its address (В-162). */
    val looks: Map<String, ChannelLook> = emptyMap(),
    /** «Do not apply the channel's look»: channels keep the app's colours and sizes (В-163). */
    val ownLook: Boolean = false,
)

/** The add dialog: whether an address is being checked, and why the last one was not added. */
data class AddDialog(val busy: Boolean = false, val problem: AddProblem? = null)

/** A removed channel and its old place in the list. */
data class Removed(val channel: Channel, val index: Int)

/** Why a typed address was not added: a message, or the public reason of a blocked site. */
sealed interface AddProblem {
    data class Text(@StringRes val id: Int, val count: Int? = null) : AddProblem
    data class Blocked(val site: BlockedSite) : AddProblem
}

/** The hosts the network security config lets the app reach without https. */
private val CLEARTEXT_HOSTS = setOf("localhost", "127.0.0.1")

/** Key of «Do not apply the channel's look» in the app's settings. */
private const val OWN_LOOK = "own_look"

class ChannelsViewModel(application: Application) : AndroidViewModel(application) {
    private val store = ChannelStore { application.filesDir }
    private val client = SiteClient(userAgent = "SyrnykCast-Android/${BuildConfig.VERSION_NAME}")
    private val settings = application.getSharedPreferences("settings", Context.MODE_PRIVATE)

    /** The person switched the setting before the saved value was read; their choice wins. */
    private var ownLookChosen = false
    private val changes = Mutex()
    private var library = Library()

    /** True once the saved list was read; false when it cannot be used, so nothing overwrites it. */
    private val readable = CompletableDeferred<Boolean>()
    private val state = MutableStateFlow(ChannelsUiState())

    val uiState: StateFlow<ChannelsUiState> = state.asStateFlow()

    init {
        viewModelScope.launch {
            when (val loaded = store.load()) {
                is LibraryResult.Ok -> {
                    changes.withLock { show(loaded.library) }
                    readable.complete(true)
                }
                // A damaged, newer or unreadable file stays as it is and nothing overwrites it.
                is LibraryResult.Failed, null -> {
                    val message = if (loaded == null) R.string.error_reading else R.string.error_damaged
                    state.update { it.copy(loaded = true, listProblem = message) }
                    readable.complete(false)
                }
            }
        }
        viewModelScope.launch {
            val ownLook = withContext(Dispatchers.IO) { settings.getBoolean(OWN_LOOK, false) }
            if (!ownLookChosen) state.update { it.copy(ownLook = ownLook) }
        }
        // Read the list of blocked sites off the main thread before the first add needs it.
        viewModelScope.launch(Dispatchers.IO) { runCatching { BlockedSites.builtIn } }
    }

    /** Asks the followed SyrnykCast sites at once whether their streams run. */
    suspend fun refresh(bases: Set<String>) {
        val answers = withContext(Dispatchers.IO) {
            bases.map { base -> async { base to runCatching { client.status(base) }.getOrNull() } }.awaitAll()
        }
        state.update { current ->
            val known = current.channels.map { it.base }.toSet()
            val streams = current.streams.filterKeys { it in known }.toMutableMap()
            val unreachable = mutableSetOf<String>()
            for ((base, answer) in answers) {
                if (base !in known) continue
                if (answer == null) unreachable += base else streams[base] = answer
            }
            current.copy(streams = streams, unreachable = unreachable)
        }
    }

    /**
     * Asks a SyrnykCast site how it looks, each time its screen opens, so a new theme shows without
     * restarting. The last known look stays when the site does not answer.
     */
    fun loadLook(channel: Channel) {
        if (channel.source != Source.SyrnykCast || state.value.ownLook) return
        viewModelScope.launch {
            val look = withContext(Dispatchers.IO) { runCatching { client.look(channel.base) }.getOrNull() } ?: return@launch
            state.update { it.copy(looks = it.looks + (channel.base to look)) }
        }
    }

    /** Switches «Do not apply the channel's look»; the setting is written in the background. */
    fun setOwnLook(on: Boolean) {
        ownLookChosen = true
        state.update { it.copy(ownLook = on) }
        settings.edit().putBoolean(OWN_LOOK, on).apply()
    }

    fun openAdd() = state.update { it.copy(adding = AddDialog()) }

    fun closeAdd() = state.update { it.copy(adding = null) }

    /** The person changed the address, so the last problem no longer applies. */
    fun addEdited() = state.update { current -> current.copy(adding = current.adding?.copy(problem = null)) }

    /** Follows a typed address; the dialog closes when it was added and shows why when not. */
    fun add(typed: String) {
        if (state.value.adding?.busy != false) return
        state.update { it.copy(adding = AddDialog(busy = true)) }
        viewModelScope.launch {
            val problem = follow(typed)
            state.update { current ->
                current.copy(adding = if (problem == null) null else current.adding?.copy(busy = false, problem = problem))
            }
        }
    }

    private suspend fun follow(typed: String): AddProblem? {
        val base = when (val parsed = parseAddress(typed)) {
            is ParsedAddress.Ok -> parsed.base
            is ParsedAddress.Refused -> return AddProblem.Text(addressMessage(parsed.error))
        }
        // The app may speak plain http only to this phone itself (res/xml/network_security_config.xml).
        if (base.startsWith("http://") && cleartextHost(base) !in CLEARTEXT_HOSTS) {
            return AddProblem.Text(R.string.error_not_secure)
        }
        val blocked = withContext(Dispatchers.IO) { BlockedSites.builtIn.forAddress(base) }
        if (blocked != null) return AddProblem.Blocked(blocked)
        val info = if (Channel(base, "").source == Source.SyrnykCast) {
            withContext(Dispatchers.IO) { runCatching { client.channel(base) }.getOrNull() }
                ?: return AddProblem.Text(R.string.error_not_syrnykcast)
        } else {
            ChannelInfo(Channel.platformName(base))
        }
        if (!readable.await()) return AddProblem.Text(R.string.error_damaged)
        // Once the file is written, the list on screen must follow even if the dialog closes.
        return withContext(NonCancellable) {
            changes.withLock {
                when (val result = library.add(base, info)) {
                    is LibraryResult.Failed -> AddProblem.Text(libraryMessage(result.error), MAX_CHANNELS)
                    is LibraryResult.Ok -> if (save(result.library)) null else AddProblem.Text(R.string.error_saving)
                }
            }
        }
    }

    /** Stops following a channel; once saved, the screen offers to bring it back with [restore]. */
    fun remove(base: String) {
        viewModelScope.launch {
            if (!readable.await()) return@launch
            changes.withLock {
                val index = library.channels.indexOfFirst { it.base == base }
                val next = library.remove(base) ?: return@withLock
                val channel = library.channels[index]
                if (save(next)) {
                    state.update { it.copy(removed = Removed(channel, index)) }
                } else {
                    state.update { it.copy(problem = R.string.error_saving) }
                }
            }
        }
    }

    /** The snackbar for the removed channel is showing. */
    fun removedShown() = state.update { it.copy(removed = null) }

    /**
     * Puts a removed channel back at its old place, if the list has room. The place is the one it
     * had when removed; if the list changed since, it lands as near to it as the list allows.
     */
    fun restore(channel: Channel, at: Int) = change { current ->
        if (current.get(channel.base) != null || current.channels.size >= MAX_CHANNELS) {
            null
        } else {
            current.copy(channels = current.channels.toMutableList().apply { add(at.coerceIn(0, size), channel) })
        }
    }

    /** The snackbar showed the one-off problem. */
    fun problemShown() = state.update { it.copy(problem = null) }

    private fun change(edit: (Library) -> Library?) {
        viewModelScope.launch {
            if (!readable.await()) return@launch
            changes.withLock {
                val next = edit(library) ?: return@withLock
                if (!save(next)) state.update { it.copy(problem = R.string.error_saving) }
            }
        }
    }

    /** Saves and shows a new list. Call with [changes] held. */
    private suspend fun save(next: Library): Boolean {
        if (!store.save(next)) return false
        show(next)
        return true
    }

    private fun show(next: Library) {
        library = next
        state.update { it.copy(loaded = true, channels = next.channels) }
    }

    private fun cleartextHost(base: String): String =
        base.removePrefix("http://").substringBefore('/').let { authority ->
            if (authority.startsWith("[")) authority.substringBefore(']') + "]" else authority.substringBefore(':')
        }

    private fun addressMessage(error: AddressError) = when (error) {
        AddressError.Invalid -> R.string.error_invalid
        AddressError.NotSecure -> R.string.error_not_secure
        AddressError.Credentials -> R.string.error_credentials
    }

    private fun libraryMessage(error: LibraryError) = when (error) {
        LibraryError.Duplicate -> R.string.error_duplicate
        LibraryError.Full -> R.string.error_full
        LibraryError.TooNew, LibraryError.Damaged -> R.string.error_damaged
    }
}
