package com.wusla.hams.ui.screens

import java.io.ByteArrayOutputStream
import java.io.InputStream
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.wusla.hams.core.Parse
import com.wusla.hams.core.Restored
import com.wusla.hams.core.io
import com.wusla.hams.ui.AppModel
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.Panel
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SectionTitle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The biggest backup file this will open; a real one is a few megabytes. */
private const val MAX_BACKUP_BYTES = 100L * 1024 * 1024

/** Up to [most] bytes of [input]. `InputStream.readNBytes` does this only from Android 13. */
internal fun readAtMost(input: InputStream, most: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (out.size() < most) {
        val read = input.read(buffer, 0, minOf(buffer.size, most - out.size()))
        if (read < 0) break
        out.write(buffer, 0, read)
    }
    return out.toByteArray()
}

/** Save everything you wrote to a file you keep, and put it back on this or a new phone. */
@Composable
fun BackupArea(model: AppModel) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }

    // Where the file goes (and where it comes from) is the person's choice: the system's
    // file screens, so Hams needs no storage permission and the file never touches a Hams server.
    fun save(uri: Uri?) {
        if (uri == null) return
        busy = true
        scope.launch {
            val done = io { backupJson() }.mapCatching { text ->
                withContext(Dispatchers.IO) {
                    context.contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray()) } ?: error("Couldn't save the file.")
                }
            }
            model.message = if (done.isSuccess) "Backup saved" else (done.exceptionOrNull()?.message ?: "Couldn't save the backup")
            busy = false
        }
    }

    fun restore(uri: Uri?) {
        if (uri == null) return
        busy = true
        scope.launch {
            val text = runCatching {
                withContext(Dispatchers.IO) {
                    context.contentResolver.openInputStream(uri)?.use { input ->
                        val bytes = readAtMost(input, (MAX_BACKUP_BYTES + 1).toInt())
                        require(bytes.size <= MAX_BACKUP_BYTES) { "That file is too big to be a Hams backup." }
                        bytes.toString(Charsets.UTF_8)
                    } ?: error("Couldn't open the file.")
                }
            }
            val outcome = text.fold(
                { body -> io { Parse.restored(restoreBackup(body)) } },
                { Result.failure(it) },
            )
            model.message = outcome.fold({ restoredLine(it) }, { it.message ?: "Couldn't restore the backup" })
            if (outcome.isSuccess) model.reload()
            busy = false
        }
    }

    val saver = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { save(it) }
    val opener = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { restore(it) }

    ScreenTitle("Backup", "Keep a copy of what you've written, and bring it back on this phone or a new one.")
    Panel {
        Muted("The backup holds your dictations (with the style and app of each), notes, words and snippets. Your day streak and insights come back by themselves, because they are counted from your dictations.")
        Spacer(Modifier.height(8.dp))
        Muted("It does not include your settings, API keys or sign-in.")
        Spacer(Modifier.height(12.dp))
        PrimaryButton(if (busy) "Working…" else "Save a backup", {
            scope.launch { saver.launch("Hams backup ${io { today() }.getOrDefault("")}.json") }
        }, Modifier.fillMaxWidth(), enabled = !busy)
    }
    SectionTitle("Bring it back")
    Panel {
        Muted("Pick a Hams backup file. Anything already on this phone stays as it is; only what is missing is added, so restoring twice does no harm.")
        Spacer(Modifier.height(12.dp))
        QuietButton("Restore from a backup", { opener.launch(arrayOf("application/json", "text/plain", "application/octet-stream")) }, Modifier.fillMaxWidth(), enabled = !busy)
    }
    SectionTitle("Keep it private")
    Panel {
        Muted("The file is your own words, in plain text. It never goes to Hams: you choose where it is saved, so keep it somewhere only you can open.")
    }
}

private fun restoredLine(r: Restored): String {
    if (r.added == 0L) return "Everything in that file was already here."
    val parts = buildList {
        if (r.dictations > 0) add("${r.dictations} dictation${if (r.dictations == 1L) "" else "s"}")
        if (r.notes > 0) add("${r.notes} note${if (r.notes == 1L) "" else "s"}")
        if (r.words > 0) add("${r.words} word${if (r.words == 1L) "" else "s"}")
        if (r.snippets > 0) add("${r.snippets} snippet${if (r.snippets == 1L) "" else "s"}")
    }
    return "Restored " + parts.joinToString(", ")
}
