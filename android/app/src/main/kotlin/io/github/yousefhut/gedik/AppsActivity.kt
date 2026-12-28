package io.github.yousefhut.gedik

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.view.View
import android.widget.ArrayAdapter
import android.widget.ListView
import kotlin.concurrent.thread

/** Gedik'in dokunmayacağı uygulamaların seçildiği ekran. */
class AppsActivity : Activity() {
    /** Listede gösterilen uygulama. */
    private class App(val name: String, val label: String) {
        /** Listede görünen yazı. */
        override fun toString() = label
    }

    /** Uygulama listesi. */
    private lateinit var list: ListView

    /** Ekran açılırken seçili olan uygulamalar. */
    private lateinit var before: Set<String>

    /** Ekranı kurar ve uygulamaları arka planda yükler. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.apps)
        list = findViewById(R.id.list)
        before = Preferences(this).excludedApps
        findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.systemBarPadding()
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
        thread {
            val apps = loadApps()
            runOnUiThread { show(apps) }
        }
    }

    /** Seçim değiştiyse açık olan Gedik'i yeni ayarla yeniden kurar. */
    override fun onStop() {
        if (VpnState.isOn && Preferences(this).excludedApps != before) GedikVpnService.turnOn(this)
        super.onStop()
    }

    /** Açılabilen uygulamaları adlarına göre sıralar. */
    private fun loadApps(): List<App> {
        val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        return packageManager.queryIntentActivities(launcher, 0)
            .map { App(it.activityInfo.packageName, it.loadLabel(packageManager).toString()) }
            .filter { it.name != packageName }
            .distinctBy { it.name }
            .sortedBy { it.label.lowercase() }
    }

    /** Listeyi doldurur; dokunulan satırın seçimi hemen kaydedilir. */
    private fun show(apps: List<App>) {
        list.adapter = ArrayAdapter(this, android.R.layout.simple_list_item_multiple_choice, apps)
        apps.forEachIndexed { index, app -> list.setItemChecked(index, app.name in before) }
        list.setOnItemClickListener { _, _, _, _ ->
            Preferences(this).excludedApps =
                apps.filterIndexed { index, _ -> list.isItemChecked(index) }.map { it.name }.toSet()
        }
    }
}
