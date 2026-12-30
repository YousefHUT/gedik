package tr.com.yousefhut.gedik

import android.app.Activity
import android.content.Intent
import android.graphics.drawable.Drawable
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.ImageView
import android.widget.ListView
import android.widget.Switch
import android.widget.TextView
import kotlin.concurrent.thread

/** Gedik'in dokunmayacağı uygulamaların seçildiği ekran. */
class AppsActivity : Activity() {
    /** Listede gösterilen uygulama. */
    private class App(val name: String, val label: String, val icon: Drawable)

    /** Ekran açılırken seçili olan uygulamalar. */
    private lateinit var before: Set<String>

    /** Seçili uygulamalar. */
    private lateinit var chosen: Set<String>

    /** Ekranı kurar ve uygulamaları arka planda yükler. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.apps)
        setUpBar(R.string.apps, R.string.apps_help)
        before = Preferences(this).excludedApps
        chosen = before
        thread {
            val apps = loadApps()
            runOnUiThread { show(apps) }
        }
    }

    /** Seçim değiştiyse açık olan Gedik'i yeni ayarla yeniden kurar. */
    override fun onStop() {
        if (VpnState.isOn && chosen != before) GedikVpnService.turnOn(this)
        before = chosen
        super.onStop()
    }

    /** Açılabilen uygulamaları önce seçililer, sonra ada göre sıralar. */
    private fun loadApps(): List<App> {
        val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return packageManager.queryIntentActivities(launcher, 0)
            .filter { it.activityInfo.packageName != packageName }
            .distinctBy { it.activityInfo.packageName }
            .map {
                val label = it.loadLabel(packageManager).toString()
                App(it.activityInfo.packageName, label, it.loadIcon(packageManager))
            }
            .sortedWith(compareBy({ it.name !in before }, { it.label.lowercase() }))
    }

    /** Listeyi doldurur; dokunulan satırın seçimi hemen kaydedilir. */
    private fun show(apps: List<App>) {
        val list = findViewById<ListView>(R.id.list)
        val rows = Rows(apps)
        list.adapter = rows
        list.setOnItemClickListener { _, _, index, _ ->
            val name = apps[index].name
            chosen = if (name in chosen) chosen - name else chosen + name
            Preferences(this).excludedApps = chosen
            rows.notifyDataSetChanged()
        }
    }

    /** Uygulama satırları. */
    private inner class Rows(private val apps: List<App>) : BaseAdapter() {
        /** Satır sayısı. */
        override fun getCount() = apps.size

        /** Satırın uygulaması. */
        override fun getItem(index: Int) = apps[index]

        /** Satırın kimliği. */
        override fun getItemId(index: Int) = index.toLong()

        /** Satırı uygulamanın simgesi, adı ve anahtarıyla doldurur. */
        override fun getView(index: Int, old: View?, parent: ViewGroup): View {
            val row = old ?: layoutInflater.inflate(R.layout.app, parent, false)
            val app = apps[index]
            row.findViewById<ImageView>(R.id.icon).setImageDrawable(app.icon)
            row.findViewById<TextView>(R.id.name).text = app.label
            row.findViewById<Switch>(R.id.used).isChecked = app.name in chosen
            return row
        }
    }
}
