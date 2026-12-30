package tr.com.yousefhut.gedik

import android.app.Activity
import android.view.View
import android.view.ViewGroup

/** Alt çubuktan açılan bir sayfa. */
abstract class Page(protected val activity: Activity, layout: Int, parent: ViewGroup) {
    /** Sayfanın görünümü. */
    val view: View = activity.layoutInflater.inflate(layout, parent, false)

    /** Çekirdeğin ayarları. */
    protected val settings = CoreSettings(activity)

    /** Güncel bilgileri gösterir; sayfa görünürken saniyede bir çağrılır. */
    abstract fun show()

    /** Sayfadaki görünümü bulur. */
    protected fun <T : View> find(id: Int): T = view.findViewById(id)

    /** Satıra dokununca yapılacak işi belirler. */
    protected fun onTap(row: Int, action: () -> Unit) {
        find<View>(row).setOnClickListener { action() }
    }

    /** Engelleme anahtarının altındaki durum yazısı. */
    protected fun blockingStatus(): String = when {
        !settings.isBlocking -> activity.getString(R.string.blocking_detail)
        else -> Core.filterStatus().ifEmpty { activity.getString(R.string.blocking_waiting) }
    }

    /** Adres engellemeyi açar ya da kapatır. */
    protected fun flipBlocking() {
        activity.showNote(settings.write("filter", (!settings.isBlocking).toString()))
        show()
    }
}
