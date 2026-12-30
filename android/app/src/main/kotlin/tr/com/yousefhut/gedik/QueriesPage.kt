package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ListView
import android.widget.Switch
import android.widget.TextView
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Son sorguların gösterildiği sayfa; bir ada dokununca izin verilebilir veya engellenebilir. */
class QueriesPage(activity: Activity, parent: ViewGroup) :
    Page(activity, R.layout.page_queries, parent) {
    /** Kayıttaki bir sorgu. */
    private data class Query(
        val name: String,
        val isBlocked: Boolean,
        val verdict: String,
        val time: Long,
    )

    /** Standart günlük biçimi. */
    private val clock = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.ROOT)

    /** Sorgu listesi. */
    private val list: ListView = find(R.id.list)

    /** Gösterilen sorgular. */
    private var queries = emptyList<Query>()

    /** Yalnızca engellenenlerin gösterilip gösterilmediği. */
    private var onlyBlocked = false

    /** Sorguları iki satırlık görünümlerle gösteren bağdaştırıcı. */
    private val rows = Rows()

    init {
        list.adapter = rows
        list.setOnItemClickListener { _, _, index, _ -> offer(queries[index]) }
        onTap(R.id.record_row) {
            activity.showNote(settings.write("record_queries", (!settings.recordsQueries).toString()))
            show()
        }
        onTap(R.id.chip_all) { choose(false) }
        onTap(R.id.chip_blocked) { choose(true) }
    }

    /** Kaydı okur; kullanıcı listeyi kaydırdıysa satırlar altından kaymasın diye bekler. */
    override fun show() {
        val isOn = settings.recordsQueries
        find<Switch>(R.id.record_switch).isChecked = isOn
        find<View>(R.id.chips).visibility = if (isOn) View.VISIBLE else View.GONE
        find<View>(R.id.chip_all).isSelected = !onlyBlocked
        find<View>(R.id.chip_blocked).isSelected = onlyBlocked
        find<TextView>(R.id.empty).setText(
            when {
                !isOn -> R.string.queries_off
                !VpnState.isOn -> R.string.queries_stopped
                else -> R.string.queries_empty
            },
        )
        val isAtTop = list.firstVisiblePosition == 0 && (list.getChildAt(0)?.top ?: 0) >= 0
        if (isAtTop || !isOn) load(isOn)
        find<View>(R.id.empty).visibility = if (queries.isEmpty()) View.VISIBLE else View.GONE
        list.visibility = if (queries.isEmpty()) View.GONE else View.VISIBLE
    }

    /** Sorguları çekirdekten alır; değiştiyse listeyi yeniler. */
    private fun load(isOn: Boolean) {
        val lines = if (isOn) Core.queries().lines().filter { it.isNotEmpty() } else emptyList()
        val fresh = lines.map {
            val (name, blocked, verdict, time) = it.split('\t')
            Query(name, blocked == "1", verdict, time.toLong())
        }.filter { it.isBlocked || !onlyBlocked }
        if (fresh != queries) {
            queries = fresh
            rows.notifyDataSetChanged()
        }
    }

    /** Hangi sorguların gösterileceğini değiştirir ve başa döner. */
    private fun choose(blocked: Boolean) {
        onlyBlocked = blocked
        list.setSelection(0)
        load(settings.recordsQueries)
        show()
    }

    /** Dokunulan ad için yapılabilecek işi sunar. */
    private fun offer(query: Query) {
        val (action, key) =
            if (query.isBlocked) R.string.allow to "add_allowed" else R.string.block to "add_blocked"
        AlertDialog.Builder(activity)
            .setTitle(query.name)
            .setMessage("${clock.format(Date(query.time * 1000))}\n${query.verdict}")
            .setPositiveButton(action) { _, _ -> place(key, query.name) }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Adı izin verilenlere veya engellenenlere ekler. */
    private fun place(key: String, name: String) {
        val problem = settings.write(key, name)
        val done = when {
            !settings.isBlocking -> R.string.saved_blocking_off
            key == "add_allowed" -> R.string.allowed_done
            else -> R.string.blocked_done
        }
        activity.showNote(problem.ifEmpty { activity.getString(done) })
    }

    /** Sorgu satırları. */
    private inner class Rows : BaseAdapter() {
        /** Satır sayısı. */
        override fun getCount() = queries.size

        /** Satırın sorgusu. */
        override fun getItem(index: Int) = queries[index]

        /** Satırın kimliği. */
        override fun getItemId(index: Int) = index.toLong()

        /** Satırı doldurur; engellenen ad uyarı rengiyle gösterilir. */
        override fun getView(index: Int, old: View?, parent: ViewGroup): View {
            val row = old ?: activity.layoutInflater.inflate(R.layout.query, parent, false)
            val query = queries[index]
            row.findViewById<TextView>(R.id.name).text = query.name
            row.findViewById<TextView>(R.id.time).text = clock.format(Date(query.time * 1000))
            row.findViewById<TextView>(R.id.verdict).apply {
                text = query.verdict
                setTextColor(activity.getColor(if (query.isBlocked) R.color.trouble else R.color.stone_soft))
            }
            return row
        }
    }
}
