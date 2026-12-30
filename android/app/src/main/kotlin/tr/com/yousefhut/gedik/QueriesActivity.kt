package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.ArrayAdapter
import android.widget.ListView
import android.widget.Switch
import android.widget.TextView

/** Son sorulan adların gösterildiği ekran; bir ada dokununca izin verilebilir veya süzülebilir. */
class QueriesActivity : Activity() {
    /** Kayıttaki bir soru. */
    private class Query(val name: String, val isBlocked: Boolean, val verdict: String, val time: String)

    /** Çekirdeğin ayarları. */
    private lateinit var settings: CoreSettings

    /** Kayıt anahtarı. */
    private lateinit var record: Switch

    /** Yalnızca süzülenleri gösterme anahtarı. */
    private lateinit var onlyBlocked: Switch

    /** Soru listesi. */
    private lateinit var list: ListView

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.queries)
        fitBetweenBars()
        settings = CoreSettings(this)
        record = findViewById(R.id.record_switch)
        onlyBlocked = findViewById(R.id.blocked_switch)
        list = findViewById(R.id.list)
        list.emptyView = findViewById(R.id.empty)
        findViewById<View>(R.id.record_row).setOnClickListener {
            showProblem(settings.write("record_queries", (!settings.recordsQueries).toString()))
            show()
        }
        findViewById<View>(R.id.blocked_row).setOnClickListener {
            onlyBlocked.isChecked = !onlyBlocked.isChecked
            show()
        }
        findViewById<View>(R.id.refresh).setOnClickListener { show() }
    }

    /** Ekran görününce kaydı yeniden okur. */
    override fun onStart() {
        super.onStart()
        show()
    }

    /** Kaydı okur ve listeyi doldurur. */
    private fun show() {
        val isOn = settings.recordsQueries
        record.isChecked = isOn
        findViewById<TextView>(R.id.empty)
            .setText(if (isOn) R.string.queries_empty else R.string.queries_off)
        val queries = Core.queries().lines().filter { it.isNotEmpty() }.map {
            val (name, blocked, verdict, time) = it.split('\t')
            Query(name, blocked == "1", verdict, time)
        }.filter { it.isBlocked || !onlyBlocked.isChecked }
        list.adapter = Adapter(queries)
        list.setOnItemClickListener { _, _, index, _ -> offer(queries[index]) }
    }

    /** Dokunulan ad için yapılabilecekleri sunar. */
    private fun offer(query: Query) {
        AlertDialog.Builder(this)
            .setTitle(query.name)
            .setMessage("${query.verdict} · ${query.time}")
            .setPositiveButton(R.string.allow) { _, _ -> place("allow", query.name) }
            .setNegativeButton(R.string.block) { _, _ -> place("block", query.name) }
            .setNeutralButton(android.R.string.cancel, null)
            .show()
    }

    /** Adı izin verilenlere veya süzülenlere ekler. */
    private fun place(key: String, name: String) {
        val problem = settings.write(key, name)
        val done = if (key == "allow") R.string.allowed_done else R.string.blocked_done
        showProblem(problem.ifEmpty { getString(if (settings.isFilterOn) done else R.string.saved_filter_off) })
    }

    /** Soruları iki satırlık görünümlerle gösterir. */
    private inner class Adapter(queries: List<Query>) :
        ArrayAdapter<Query>(this, R.layout.query, R.id.name, queries) {
        /** Satırı doldurur; süzülen ad vurgu rengiyle gösterilir. */
        override fun getView(index: Int, old: View?, parent: ViewGroup): View {
            val view = super.getView(index, old, parent)
            val query = getItem(index) ?: return view
            view.findViewById<TextView>(R.id.name).text = query.name
            view.findViewById<TextView>(R.id.verdict).apply {
                text = getString(R.string.query_detail, query.verdict, query.time)
                setTextColor(getColor(if (query.isBlocked) R.color.accent else R.color.stone_soft))
            }
            return view
        }
    }
}
