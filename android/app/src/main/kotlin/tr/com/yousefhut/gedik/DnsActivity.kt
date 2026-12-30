package tr.com.yousefhut.gedik

import android.app.Activity
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction
import android.widget.Switch
import android.widget.TextView

/** Şifreli DNS sunucularının sıralandığı, açılıp kapatıldığı ekran. */
class DnsActivity : Activity() {
    /** Çekirdeğin ayarları. */
    private lateinit var settings: CoreSettings

    /** Satırların bulunduğu kart. */
    private lateinit var rows: ViewGroup

    /** Sürükleyerek sıralama. */
    private lateinit var sorter: DragSorter

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.screen)
        settings = CoreSettings(this)
        rows = findViewById(R.id.rows)
        sorter = DragSorter(rows, ::move)
        setUpBar(R.string.dns, R.string.dns_help) {
            askText(R.string.dns_add, R.string.dns_hint, R.string.add) { change("add_dns", it) }
        }
        show()
    }

    /** Sunucuları güncel ayarlara göre baştan kurar. */
    private fun show() {
        rows.removeAllViews()
        for (server in settings.servers) rows.addView(row(server))
    }

    /** Bir sunucunun satırı. */
    private fun row(server: CoreSettings.Server): View {
        val row = layoutInflater.inflate(R.layout.server, rows, false)
        row.tag = server.id
        row.findViewById<TextView>(R.id.name).apply {
            text = server.label
            setTextColor(getColor(if (server.isUsed) R.color.stone else R.color.stone_soft))
        }
        row.findViewById<TextView>(R.id.address).text = server.address
        row.findViewById<Switch>(R.id.used).apply {
            isChecked = server.isUsed
            contentDescription = server.label
        }
        row.setOnClickListener {
            showNote(change(if (server.isUsed) "dns_off" else "dns_on", server.id))
        }
        row.findViewById<View>(R.id.delete).apply {
            visibility = if (server.isCustom) View.VISIBLE else View.GONE
            contentDescription = getString(R.string.delete, server.label)
            setOnClickListener { showNote(change("remove_dns", server.id)) }
        }
        val handle = row.findViewById<View>(R.id.drag)
        handle.contentDescription = getString(R.string.move, server.label)
        sorter.attach(row, handle)
        row.accessibilityDelegate = Mover(server.id)
        return row
    }

    /** Ekrandaki sıraya göre sunucuların kimlikleri. */
    private fun ids() = (0 until rows.childCount).map { rows.getChildAt(it).tag as String }

    /** Sunucuyu yeni sırasına taşır ve kaydeder. */
    private fun move(from: Int, to: Int) {
        val ids = ids().toMutableList()
        ids.add(to, ids.removeAt(from))
        showNote(change("dns_order", ids.joinToString("\n")))
    }

    /** Ayarı değiştirir ve ekranı yeniler; kabul edilmezse nedenini döner. */
    private fun change(key: String, value: String): String =
        settings.write(key, value).also { show() }

    /** Ekran okuyucu kullananlara satırı taşıma eylemleri sunar. */
    private inner class Mover(private val id: String) : View.AccessibilityDelegate() {
        /** Taşıma eylemlerini ekler. */
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.addAction(AccessibilityAction(R.id.move_up, getString(R.string.move_up)))
            info.addAction(AccessibilityAction(R.id.move_down, getString(R.string.move_down)))
        }

        /** Seçilen yöne bir sıra taşır. */
        override fun performAccessibilityAction(host: View, action: Int, arguments: Bundle?): Boolean {
            val step = when (action) {
                R.id.move_up -> -1
                R.id.move_down -> 1
                else -> return super.performAccessibilityAction(host, action, arguments)
            }
            val from = ids().indexOf(id)
            if (from + step !in 0 until rows.childCount) return false
            move(from, from + step)
            return true
        }
    }
}
