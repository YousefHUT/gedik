package tr.com.yousefhut.gedik

import android.app.Activity
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.TextView

/** Şifreli DNS sunucusunun ve otomatik sıranın seçildiği ekran. */
class DnsActivity : Activity() {
    /** Çekirdeğin ayarları. */
    private lateinit var settings: CoreSettings

    /** Sunucu seçenekleri. */
    private lateinit var choices: LinearLayout

    /** Otomatik sıradaki sunucular. */
    private lateinit var order: LinearLayout

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.dns)
        fitBetweenBars()
        settings = CoreSettings(this)
        choices = findViewById(R.id.choices)
        order = findViewById(R.id.order)
        show()
    }

    /** Seçenekleri ve sırayı güncel ayarlara göre baştan kurar. */
    private fun show() {
        showChoices()
        showOrder()
    }

    /** Otomatik, hazır sunucular ve kullanıcının adresini sıralar. */
    private fun showChoices() {
        choices.removeAllViews()
        val current = settings.read("dns")
        val automatic = CoreSettings.Option(AUTO, getString(R.string.dns_auto))
        val ready = listOf(automatic) + settings.providers
        for (option in ready) {
            addChoice(option.label, option.value == current) { choose(option.value) }
        }
        val isCustom = ready.none { it.value == current }
        val label = if (isCustom) current else getString(R.string.dns_custom)
        addChoice(label, isCustom) {
            val initial = if (isCustom) current else "https://"
            askText(R.string.dns_custom, initial, R.string.dns_hint, isLong = false) {
                settings.write("dns", it).also { show() }
            }
        }
    }

    /** Tek bir sunucu seçeneği ekler. */
    private fun addChoice(label: String, isSelected: Boolean, choose: () -> Unit) {
        val row = layoutInflater.inflate(R.layout.choice, choices, false) as RadioButton
        row.text = label
        row.isChecked = isSelected
        row.setOnClickListener {
            row.isChecked = isSelected
            choose()
        }
        choices.addView(row)
    }

    /** Sunucuyu seçer. */
    private fun choose(value: String) {
        showProblem(settings.write("dns", value))
        show()
    }

    /** Otomatik sıradaki sunucuları aç/kapa kutusu ve taşıma düğmeleriyle gösterir. */
    private fun showOrder() {
        order.removeAllViews()
        val servers = settings.order
        val used = servers.filter { it.isUsed }.map { it.id }
        servers.forEachIndexed { index, server ->
            val row = layoutInflater.inflate(R.layout.server, order, false) as ViewGroup
            row.findViewById<CheckBox>(R.id.used).apply {
                text = if (server.isUsed) "${index + 1}. ${server.label}" else server.label
                isChecked = server.isUsed
                setOnClickListener {
                    save(if (server.isUsed) used - server.id else used + server.id)
                }
            }
            addMove(row.findViewById(R.id.up), R.string.move_up, server, used, index - 1)
            addMove(row.findViewById(R.id.down), R.string.move_down, server, used, index + 1)
            order.addView(row)
        }
    }

    /** Taşıma düğmesini kurar; sunucu o yöne taşınamıyorsa düğme görünmez. */
    private fun addMove(
        button: TextView,
        description: Int,
        server: CoreSettings.Server,
        used: List<String>,
        target: Int,
    ) {
        button.contentDescription = getString(description, server.label)
        val canMove = server.isUsed && target in used.indices
        button.visibility = if (canMove) View.VISIBLE else View.INVISIBLE
        button.setOnClickListener {
            save((used - server.id).toMutableList().apply { add(target, server.id) })
        }
    }

    /** Yeni sırayı kaydeder; kabul edilmezse nedenini gösterir. */
    private fun save(ids: List<String>) {
        showProblem(settings.write("order", ids.joinToString("\n")))
        show()
    }

    /** Sabit değerler. */
    private companion object {
        /** Otomatik seçimin saklanan değeri. */
        const val AUTO = "auto"
    }
}
