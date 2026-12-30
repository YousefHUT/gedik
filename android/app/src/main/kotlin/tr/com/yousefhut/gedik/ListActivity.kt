package tr.com.yousefhut.gedik

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.TextView

/** Engelleme listelerini, izin verilen veya engellenen adresleri düzenleyen ekran. */
class ListActivity : Activity() {
    /** Düzenlenebilen listeler. */
    enum class Kind(val key: String, val title: Int, val help: Int, val hint: Int) {
        /** İndirilen listelerin adresleri. */
        LISTS("lists", R.string.lists, R.string.lists_help, R.string.lists_hint),

        /** Engellenmeyen adresler. */
        ALLOWED("allowed", R.string.allowed, R.string.allowed_help, R.string.site_hint),

        /** Kullanıcının engellediği adresler. */
        BLOCKED("blocked", R.string.blocked, R.string.blocked_help, R.string.site_hint),
    }

    /** Çekirdeğin ayarları. */
    private lateinit var settings: CoreSettings

    /** Düzenlenen liste. */
    private lateinit var kind: Kind

    /** Satırların bulunduğu kart. */
    private lateinit var rows: ViewGroup

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.screen)
        kind = Kind.entries.find { it.name == intent.getStringExtra(KIND) } ?: Kind.LISTS
        settings = CoreSettings(this)
        rows = findViewById(R.id.rows)
        setUpBar(kind.title, kind.help) {
            askText(kind.title, kind.hint, R.string.add) { change("add_", it) }
        }
        show()
    }

    /** Listeyi baştan kurar. */
    private fun show() {
        rows.removeAllViews()
        val items = settings.items(kind.key)
        for (item in items) addRow(item) { showNote(change("remove_", item)) }
        if (items.isEmpty()) addRow(getString(R.string.list_empty), null)
    }

    /** Listeye satır ekler; [delete] verilmezse silme düğmesi gösterilmez. */
    private fun addRow(text: String, delete: (() -> Unit)?) {
        val row = LayoutInflater.from(this).inflate(R.layout.item, rows, false)
        row.findViewById<TextView>(R.id.name).text = text
        row.findViewById<View>(R.id.delete).apply {
            contentDescription = getString(R.string.delete, text)
            visibility = if (delete == null) View.GONE else View.VISIBLE
            setOnClickListener { delete?.invoke() }
        }
        rows.addView(row)
    }

    /** Listeyi değiştirir ve yeniler; kabul edilmezse nedenini döner. */
    private fun change(action: String, value: String): String =
        settings.write(action + kind.key, value).also { show() }

    companion object {
        /** Hangi listenin açılacağı. */
        private const val KIND = "kind"

        /** Ekranı verilen listeyle açar. */
        fun open(context: Context, kind: Kind) {
            context.startActivity(Intent(context, ListActivity::class.java).putExtra(KIND, kind.name))
        }
    }
}
