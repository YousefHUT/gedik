package tr.com.yousefhut.gedik

import android.app.Activity
import android.view.ViewGroup
import android.widget.Switch
import android.widget.TextView

/** Aç/kapa halkasının bulunduğu ilk sayfa. */
class HomePage(activity: Activity, parent: ViewGroup, toggle: () -> Unit) :
    Page(activity, R.layout.page_home, parent) {
    /** Aç/kapa düğmesi. */
    private val ring: RingView = find(R.id.ring)

    /** Durum yazısı. */
    private val state: TextView = find(R.id.state)

    /** Durumun altındaki açıklama. */
    private val detail: TextView = find(R.id.detail)

    init {
        ring.setOnClickListener { toggle() }
        onTap(R.id.filter_row) { flipBlocking() }
        onTap(R.id.test) { activity.testSite() }
    }

    /** Halkayı ve yazıları şu anki duruma göre günceller. */
    override fun show() {
        val count = if (VpnState.isOn) Core.status() else 0
        val look = when {
            !VpnState.isOn -> RingView.Look.CLOSED
            count < 0 -> RingView.Look.TROUBLE
            else -> RingView.Look.OPEN
        }
        ring.look = look
        state.setText(if (VpnState.isOn) R.string.state_on else R.string.state_off)
        detail.text = when {
            look == RingView.Look.CLOSED -> activity.getString(R.string.detail_off)
            look == RingView.Look.TROUBLE -> activity.getString(R.string.detail_trouble)
            count == 0L -> activity.getString(R.string.detail_direct)
            else -> activity.getString(R.string.detail_split, count)
        }
        ring.contentDescription = "${activity.getString(R.string.app_name)}: ${state.text}"
        find<Switch>(R.id.filter_switch).isChecked = settings.isBlocking
        find<TextView>(R.id.filter_status).text = blockingStatus()
    }
}
