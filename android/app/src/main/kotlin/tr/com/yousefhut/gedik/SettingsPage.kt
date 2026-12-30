package tr.com.yousefhut.gedik

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.view.ViewGroup
import android.widget.TextView

/** Bağlantı ve uygulama ayarlarının bulunduğu sayfa. */
class SettingsPage(activity: Activity, parent: ViewGroup) :
    Page(activity, R.layout.page_settings, parent) {
    init {
        onTap(R.id.dns) { activity.startActivity(Intent(activity, DnsActivity::class.java)) }
        onTap(R.id.test) { activity.testSite() }
        onTap(R.id.apps) { activity.startActivity(Intent(activity, AppsActivity::class.java)) }
        onTap(R.id.always_on) { activity.startActivity(Intent(Settings.ACTION_VPN_SETTINGS)) }
        onTap(R.id.source) {
            runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(SOURCE))) }
        }
        val version = activity.packageManager.getPackageInfo(activity.packageName, 0).versionName
        find<TextView>(R.id.version).text = activity.getString(R.string.version, version)
    }

    /** Satırların altındaki özetleri yeniler. */
    override fun show() {
        find<TextView>(R.id.dns_detail).text = settings.read("dns_summary")
        val apps = Preferences(activity).excludedApps.size
        find<TextView>(R.id.apps_detail).text = when (apps) {
            0 -> activity.getString(R.string.apps_none)
            else -> activity.getString(R.string.apps_count, apps)
        }
    }

    /** Sabit değerler. */
    private companion object {
        /** Kaynak kodunun adresi. */
        const val SOURCE = "https://github.com/YousefHUT/gedik"
    }
}
