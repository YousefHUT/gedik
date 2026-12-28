package io.github.yousefhut.gedik

import android.content.Context

/** Telefonda saklanan ayarlar. */
class Preferences(context: Context) {
    /** Ayar dosyası. */
    private val store = context.getSharedPreferences("gedik", Context.MODE_PRIVATE)

    /** Gedik'in dokunmadığı uygulamaların paket adları. */
    var excludedApps: Set<String>
        get() = store.getStringSet(EXCLUDED_APPS, emptySet()).orEmpty()
        set(value) = store.edit().putStringSet(EXCLUDED_APPS, value).apply()

    /** Ayar adları. */
    private companion object {
        /** Dokunulmayan uygulamalar. */
        const val EXCLUDED_APPS = "excluded_apps"
    }
}
