package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.view.ViewGroup
import android.widget.Switch
import android.widget.TextView
import kotlin.concurrent.thread

/** Adres engellemenin ayarlandığı sayfa. */
class BlockingPage(activity: Activity, parent: ViewGroup) :
    Page(activity, R.layout.page_blocking, parent) {
    /** Listelerin şu an güncellenip güncellenmediği. */
    private var isUpdating = false

    init {
        onTap(R.id.filter_row) { flipBlocking() }
        onTap(R.id.interval) { chooseInterval() }
        onTap(R.id.update) { update() }
        for (kind in ListActivity.Kind.entries) {
            onTap(rowOf(kind)) { ListActivity.open(activity, kind) }
        }
    }

    /** Anahtarı ve yazıları güncel ayarlara göre yeniler. */
    override fun show() {
        find<Switch>(R.id.filter_switch).isChecked = settings.isBlocking
        find<TextView>(R.id.filter_status).text = blockingStatus()
        find<TextView>(R.id.update_detail)
            .setText(if (isUpdating) R.string.updating else R.string.update_detail)
        val hours = settings.read("update_hours")
        find<TextView>(R.id.interval_detail).text = settings.intervals.find { it.value == hours }?.label
            ?: activity.getString(R.string.interval_hours, hours)
        for ((detail, kind) in details) {
            val count = settings.items(kind.key).size
            val text = if (kind == ListActivity.Kind.LISTS) R.string.count_lists else R.string.count
            find<TextView>(detail).text = activity.getString(text, count)
        }
    }

    /** Listeleri arka planda günceller. */
    private fun update() {
        if (isUpdating) return
        isUpdating = true
        show()
        thread {
            val result = Core.updateLists()
            activity.runOnUiThread {
                isUpdating = false
                activity.showNote(result)
                show()
            }
        }
    }

    /** Güncelleme aralığını sorar. */
    private fun chooseInterval() {
        val options = settings.intervals
        val current = options.indexOfFirst { it.value == settings.read("update_hours") }
        AlertDialog.Builder(activity)
            .setTitle(R.string.interval)
            .setSingleChoiceItems(options.map { it.label }.toTypedArray(), current) { dialog, index ->
                activity.showNote(settings.write("update_hours", options[index].value))
                dialog.dismiss()
                show()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Listenin bu sayfadaki satırı. */
    private fun rowOf(kind: ListActivity.Kind) = when (kind) {
        ListActivity.Kind.LISTS -> R.id.lists
        ListActivity.Kind.ALLOWED -> R.id.allowed
        ListActivity.Kind.BLOCKED -> R.id.blocked
    }

    /** Listelerin öge sayısını gösteren yazılar. */
    private val details = mapOf(
        R.id.lists_detail to ListActivity.Kind.LISTS,
        R.id.allowed_detail to ListActivity.Kind.ALLOWED,
        R.id.blocked_detail to ListActivity.Kind.BLOCKED,
    )
}
