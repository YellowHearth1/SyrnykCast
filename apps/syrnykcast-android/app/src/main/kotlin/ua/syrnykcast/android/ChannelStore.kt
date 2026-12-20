package ua.syrnykcast.android

import android.util.AtomicFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import ua.syrnykcast.core.Library
import ua.syrnykcast.core.LibraryResult
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException

/**
 * The followed channels in one small JSON file in the app's private storage. [directory] is asked
 * for on the IO thread, because the first call may create the folder.
 */
class ChannelStore(private val directory: () -> File) {
    private val file by lazy { AtomicFile(File(directory(), "channels.json")) }

    /** The saved list, an empty one on the first start, or null when the file cannot be read. */
    suspend fun load(): LibraryResult? = withContext(Dispatchers.IO) {
        try {
            // readFully also brings back the backup that an interrupted save on Android 7–10 leaves.
            Library.fromJson(file.readFully().decodeToString())
        } catch (_: FileNotFoundException) {
            LibraryResult.Ok(Library())
        } catch (_: IOException) {
            null
        }
    }

    /** Saves the list; a half-written file never replaces the old one, even after a power loss. */
    suspend fun save(library: Library): Boolean = withContext(Dispatchers.IO) {
        val stream = try {
            file.startWrite()
        } catch (_: IOException) {
            return@withContext false
        }
        try {
            stream.write(library.toJson().encodeToByteArray())
            file.finishWrite(stream)
            true
        } catch (_: IOException) {
            file.failWrite(stream)
            false
        }
    }
}
