package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Toast

/** Ekranın içeriğini durum ve gezinme çubuklarının arasına yerleştirir. */
fun Activity.fitBetweenBars() {
    findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { view, insets ->
        val bars = insets.systemBarPadding()
        view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
        insets
    }
}

/** Sorun açıklaması boş değilse kısa süre gösterir. */
fun Activity.showProblem(problem: String) {
    if (problem.isNotEmpty()) Toast.makeText(this, problem, Toast.LENGTH_LONG).show()
}

/**
 * Yazı penceresi açar.
 *
 * [save] boş olmayan bir sorun açıklaması dönerse pencere açık kalır; yazılanlar kaybolmaz.
 */
fun Activity.askText(
    title: Int,
    initial: String,
    hint: Int,
    isLong: Boolean,
    save: (String) -> String,
) {
    val input = EditText(this).apply {
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        if (isLong) {
            inputType = inputType or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            minLines = 4
            maxLines = 12
        }
        setHint(hint)
        setText(initial)
        setSelection(text.length)
    }
    val margin = (24 * resources.displayMetrics.density).toInt()
    val frame = FrameLayout(this).apply {
        setPadding(margin, 0, margin, 0)
        addView(input)
    }
    val dialog = AlertDialog.Builder(this)
        .setTitle(title)
        .setView(frame)
        .setPositiveButton(R.string.save, null)
        .setNegativeButton(android.R.string.cancel, null)
        .show()
    dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
        val problem = save(input.text.toString())
        if (problem.isEmpty()) dialog.dismiss() else showProblem(problem)
    }
}

/** Durum ve gezinme çubuklarının kapladığı alan. */
fun WindowInsets.systemBarPadding(): android.graphics.Insets =
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
        getInsets(
            WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime(),
        )
    } else {
        @Suppress("DEPRECATION")
        systemWindowInsets
    }
