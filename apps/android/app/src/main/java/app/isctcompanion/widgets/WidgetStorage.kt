package app.isctcompanion.widgets

import android.content.Context
import android.util.Log
import app.isctcompanion.core.NativeWidgets
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

// TEMPORARY: logs each call Core makes into this port, to find why Core's
// read of `current()` arrives empty. Remove once the cause is fixed.
private const val TAG = "isct-widgets"

private inline fun <T> traced(name: String, call: () -> T): T {
    Log.i(TAG, "$name() called on ${Thread.currentThread().name}")
    return try {
        call().also { Log.i(TAG, "$name() returned ${describe(it)}") }
    } catch (error: Throwable) {
        Log.w(TAG, "$name() threw", error)
        throw error
    }
}

private fun describe(value: Any?): String = when (value) {
    null -> "null"
    is String -> "a string of ${value.length} chars"
    is Unit -> "Unit"
    else -> value.javaClass.name
}

/** This class is reached only from a main-app Session, never from a widget. */
internal class WidgetStorage(private val context: Context) : NativeWidgets {
    private val file = widgetFile(context)

    override fun current(): String? = traced("current") { file.current() }

    override fun replace(json: String) = traced("replace") {
        Files.createDirectories(file.toPath().parent)
        val temporary = file.toPath().resolveSibling("staged.json")
        try {
            FileOutputStream(temporary.toFile()).use {
                it.write(json.encodeToByteArray())
                it.fd.sync()
            }
            Files.move(temporary, file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(temporary)
        }
        Unit
    }

    override fun clear() = traced("clear") {
        Files.deleteIfExists(file.toPath())
        Files.deleteIfExists(file.toPath().resolveSibling("staged.json"))
        Unit
    }

    override fun reload(courses: Boolean, assignments: Boolean) = traced("reload(courses=$courses, assignments=$assignments)") {
        // Core calls on a blocking worker. Enqueue Glance work before the
        // current WorkManager opportunity can end.
        runBlocking(Dispatchers.IO) {
            refreshWidgets(context, courses, assignments)
        }
    }
}
