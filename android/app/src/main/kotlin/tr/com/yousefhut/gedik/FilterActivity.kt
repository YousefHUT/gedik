package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.widget.Switch
import android.widget.TextView
import kotlin.concurrent.thread

/** Reklam süzgecinin ayarlandığı ekran. */
class FilterActivity : Activity() {
    /** Ekran açıkken durumu yenileyen zamanlayıcı; ekran kapanınca durur. */
    private val clock = Handler(Looper.getMainLooper())

    /** Çekirdeğin ayarları. */
    private lateinit var settings: CoreSettings

    /** Aç/kapa anahtarı. */
    private lateinit var switch: Switch

    /** Listenin durumu. */
    private lateinit var status: TextView

    /** Seçili güncelleme aralığı. */
    private lateinit var interval: TextView

    /** Listelerin şu an güncellenip güncellenmediği. */
    private var isUpdating = false

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.filter)
        fitBetweenBars()
        settings = CoreSettings(this)
        switch = findViewById(R.id.filter_switch)
        status = findViewById(R.id.filter_status)
        interval = findViewById(R.id.interval_detail)
        findViewById<View>(R.id.filter_row).setOnClickListener { flip() }
        findViewById<View>(R.id.update).setOnClickListener { update() }
        findViewById<View>(R.id.interval).setOnClickListener { chooseInterval() }
        edit(R.id.lists, R.string.lists, "lists", R.string.lists_hint)
        edit(R.id.allowed, R.string.allowed, "allowed", R.string.sites_hint)
        edit(R.id.blocked, R.string.blocked, "blocked", R.string.sites_hint)
    }

    /** Ekran görününce durumu izlemeye başlar. */
    override fun onStart() {
        super.onStart()
        tick()
    }

    /** Ekran gizlenince izlemeyi bırakır. */
    override fun onStop() {
        clock.removeCallbacksAndMessages(null)
        super.onStop()
    }

    /** Durumu gösterir ve ekran açık kaldıkça yineler. */
    private fun tick() {
        show()
        clock.postDelayed(::tick, 1000)
    }

    /** Anahtarı ve yazıları güncel ayarlara göre yeniler. */
    private fun show() {
        val isOn = settings.isFilterOn
        switch.isChecked = isOn
        status.text = when {
            !isOn -> getString(R.string.filter_detail)
            isUpdating -> getString(R.string.updating)
            else -> Core.filterStatus().ifEmpty { getString(R.string.filter_waiting) }
        }
        val hours = settings.read("update_hours")
        interval.text = settings.intervals.find { it.value == hours }?.label
            ?: getString(R.string.interval_hours, hours)
    }

    /** Süzgeci açar ya da kapatır; açılınca liste kendiliğinden iner. */
    private fun flip() {
        showProblem(settings.write("filter", (!settings.isFilterOn).toString()))
        show()
    }

    /** Listeleri arka planda günceller. */
    private fun update() {
        if (isUpdating) return
        isUpdating = true
        show()
        thread {
            val result = Core.updateLists()
            runOnUiThread {
                isUpdating = false
                showProblem(result)
                show()
            }
        }
    }

    /** Güncelleme aralığını sorar. */
    private fun chooseInterval() {
        val options = settings.intervals
        val current = options.indexOfFirst { it.value == settings.read("update_hours") }
        AlertDialog.Builder(this)
            .setTitle(R.string.interval)
            .setSingleChoiceItems(options.map { it.label }.toTypedArray(), current) { dialog, index ->
                showProblem(settings.write("update_hours", options[index].value))
                dialog.dismiss()
                show()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Satıra dokununca ilgili listeyi yazı penceresinde açar. */
    private fun edit(row: Int, title: Int, key: String, hint: Int) {
        findViewById<View>(row).setOnClickListener {
            askText(title, settings.read(key), hint, isLong = true) { settings.write(key, it) }
        }
    }
}
