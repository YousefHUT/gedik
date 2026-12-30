package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.TextView
import android.widget.Toast
import kotlin.concurrent.thread

/**
 * Ekranın içeriğini durum ve gezinme çubuklarının arasına yerleştirir.
 *
 * [fitBottom] verilirse alttaki boşluğu o yönetir.
 */
fun Activity.fitBetweenBars(fitBottom: ((android.graphics.Insets) -> Unit)? = null) {
    findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { view, insets ->
        val bars = insets.systemBarPadding()
        view.setPadding(bars.left, bars.top, bars.right, if (fitBottom == null) bars.bottom else 0)
        fitBottom?.invoke(bars)
        insets
    }
}

/** Alt ekranın üst çubuğunu kurar; [add] verilmezse ekleme düğmesi gösterilmez. */
fun Activity.setUpBar(title: Int, help: Int, add: (() -> Unit)? = null) {
    fitBetweenBars()
    findViewById<TextView>(R.id.title).setText(title)
    findViewById<TextView>(R.id.help).setText(help)
    findViewById<View>(R.id.back).setOnClickListener { finish() }
    findViewById<View>(R.id.add).apply {
        visibility = if (add == null) View.GONE else View.VISIBLE
        setOnClickListener { add?.invoke() }
    }
}

/** Açıklama boş değilse kısa süre gösterir. */
fun Activity.showNote(note: String) {
    if (note.isNotEmpty()) Toast.makeText(this, note, Toast.LENGTH_LONG).show()
}

/**
 * Tek satır yazı soran pencere açar.
 *
 * [save] boş olmayan bir sorun açıklaması dönerse pencere açık kalır; yazılanlar kaybolmaz.
 */
fun Activity.askText(title: Int, hint: Int, action: Int, save: (String) -> String) {
    val input = EditText(this).apply {
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        imeOptions = EditorInfo.IME_ACTION_DONE
        setHint(hint)
        setSingleLine()
    }
    val margin = (24 * resources.displayMetrics.density).toInt()
    val frame = FrameLayout(this).apply {
        setPadding(margin, margin / 3, margin, 0)
        addView(input)
    }
    val dialog = AlertDialog.Builder(this)
        .setTitle(title)
        .setView(frame)
        .setPositiveButton(action, null)
        .setNegativeButton(android.R.string.cancel, null)
        .show()
    val submit = {
        val problem = save(input.text.toString().trim())
        if (problem.isEmpty()) dialog.dismiss() else showNote(problem)
    }
    dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener { submit() }
    input.setOnEditorActionListener { _, _, _ ->
        submit()
        true
    }
    input.requestFocus()
}

/** Denenecek siteyi sorar, arka planda dener ve sonucu gösterir. */
fun Activity.testSite() = askText(R.string.test_title, R.string.site_hint, R.string.test_run) { site ->
    val dialog = AlertDialog.Builder(this)
        .setMessage(R.string.test_running)
        .setPositiveButton(android.R.string.ok, null)
        .show()
    thread {
        val result = Core.test(site)
        runOnUiThread { if (dialog.isShowing) dialog.setMessage(result) }
    }
    ""
}

/** Durum ve gezinme çubuklarının, açıksa klavyenin kapladığı alan. */
private fun WindowInsets.systemBarPadding(): android.graphics.Insets =
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
        getInsets(
            WindowInsets.Type.systemBars() or
                WindowInsets.Type.displayCutout() or
                WindowInsets.Type.ime(),
        )
    } else {
        @Suppress("DEPRECATION")
        systemWindowInsets
    }
