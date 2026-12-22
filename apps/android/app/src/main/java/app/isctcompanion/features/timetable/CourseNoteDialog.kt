package app.isctcompanion.features.timetable

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import app.isctcompanion.LocalModel
import app.isctcompanion.design.t
import app.isctcompanion.design.tapClearsFocus
import kotlinx.coroutines.launch

/** The person's note on a course, which every class of it shows under its
 * room; empty removes it. */
@Composable
internal fun CourseNoteDialog(courseId: String, current: String, dismiss: () -> Unit) {
    val model = LocalModel.current
    val launcher = rememberCoroutineScope()
    var note by remember { mutableStateOf(current) }
    var busy by remember { mutableStateOf(false) }
    AlertDialog(
        // Not while saving: the answer would land on a closed form.
        onDismissRequest = { if (!busy) dismiss() },
        modifier = Modifier.tapClearsFocus(),
        title = { Text(t("timetable.note")) },
        text = {
            OutlinedTextField(
                note, { note = it }, enabled = !busy, singleLine = true,
                label = { Text(t("timetable.note")) },
                supportingText = { Text(t("timetable.noteHint")) },
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            TextButton(enabled = !busy, onClick = {
                busy = true
                launcher.launch {
                    val saved = model.setTimetableNote(courseId, note)
                    busy = false
                    if (saved) dismiss()
                }
            }) { Text(t("common.save")) }
        },
        dismissButton = { TextButton(enabled = !busy, onClick = dismiss) { Text(t("common.cancel")) } },
    )
}
