package tr.com.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher

/** Alt çubuktaki dört sayfayı taşıyan ana ekran. */
class MainActivity : Activity() {
    /** Ekran açıkken sayfayı yenileyen zamanlayıcı; ekran kapanınca durur. */
    private val clock = Handler(Looper.getMainLooper())

    /** Sayfaların yerleştiği alan. */
    private lateinit var frame: ViewGroup

    /** Sekmeler ve açtıkları sayfalar; sayfa ilk açılışta kurulur. */
    private lateinit var tabs: Map<Int, Lazy<Page>>

    /** Seçili sekme. */
    private var current = R.id.tab_home

    /** Durum değişince sayfayı yenileyen dinleyici. */
    private val refresh = { page().show() }

    /** Ana sayfa dışındayken geri hareketini karşılayan parça (Android 13 ve sonrası). */
    private var backCallback: OnBackInvokedCallback? = null

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.main)
        fitBetweenBars { bars ->
            // Alt çubuğun rengi ekranın en altına kadar uzanır, düğmeleri gezinme alanının üstünde kalır.
            findViewById<View>(R.id.tabs).apply {
                setPadding(0, 0, 0, bars.bottom)
                layoutParams.height = resources.getDimensionPixelSize(R.dimen.tabs) + bars.bottom
            }
        }
        frame = findViewById(R.id.page)
        tabs = mapOf(
            R.id.tab_home to lazy { HomePage(this, frame, ::toggle) },
            R.id.tab_blocking to lazy { BlockingPage(this, frame) },
            R.id.tab_queries to lazy { QueriesPage(this, frame) },
            R.id.tab_settings to lazy { SettingsPage(this, frame) },
        )
        for (tab in tabs.keys) findViewById<View>(tab).setOnClickListener { select(tab) }
        select(saved?.getInt(CURRENT_TAB) ?: R.id.tab_home)
    }

    /** Ekran yeniden kurulursa aynı sekme açılsın diye seçimi saklar. */
    override fun onSaveInstanceState(state: Bundle) {
        super.onSaveInstanceState(state)
        state.putInt(CURRENT_TAB, current)
    }

    /** Ekran görününce durumu izlemeye başlar. */
    override fun onStart() {
        super.onStart()
        VpnState.listen(refresh)
        tick()
    }

    /** Ekran gizlenince izlemeyi bırakır; arka planda iş kalmaz. */
    override fun onStop() {
        VpnState.forget(refresh)
        clock.removeCallbacksAndMessages(null)
        super.onStop()
    }

    /** Android 13 öncesinde geri tuşu önce ana sayfaya döner. */
    @Deprecated("Android 13 öncesi için")
    override fun onBackPressed() {
        if (current != R.id.tab_home) {
            select(R.id.tab_home)
        } else {
            @Suppress("DEPRECATION")
            super.onBackPressed()
        }
    }

    /** VPN izni penceresinin sonucunu alır. */
    @Deprecated("Activity sınıfının eski sonuç yolu; ek kütüphane gerektirmez")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == REQUEST_VPN && result == RESULT_OK) GedikVpnService.turnOn(this)
    }

    /** Seçili sayfa. */
    private fun page() = tabs.getValue(current).value

    /** Sekmeyi seçer ve sayfasını gösterir. */
    private fun select(tab: Int) {
        current = if (tab in tabs) tab else R.id.tab_home
        for (id in tabs.keys) findViewById<View>(id).isSelected = id == current
        frame.removeAllViews()
        frame.addView(page().view)
        page().show()
        listenBack(current != R.id.tab_home)
    }

    /** Geri hareketini yalnızca ana sayfa dışındayken karşılar; ana sayfada uygulama kapanır. */
    private fun listenBack(isNeeded: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        if (isNeeded == (backCallback != null)) return
        backCallback = if (isNeeded) {
            OnBackInvokedCallback { select(R.id.tab_home) }.also {
                val priority = OnBackInvokedDispatcher.PRIORITY_DEFAULT
                onBackInvokedDispatcher.registerOnBackInvokedCallback(priority, it)
            }
        } else {
            backCallback?.let(onBackInvokedDispatcher::unregisterOnBackInvokedCallback)
            null
        }
    }

    /** Sayfayı yeniler ve ekran açık kaldıkça yineler. */
    private fun tick() {
        page().show()
        clock.postDelayed(::tick, 1000)
    }

    /** Gedik'i açar veya kapatır; ilk açılışta Android'in VPN iznini ister. */
    private fun toggle() {
        if (VpnState.isOn) return GedikVpnService.turnOff(this)
        val server = NetworkWatcher.privateDnsServer(this)
        if (server != null) return explainPrivateDns(server)
        val permission = VpnService.prepare(this)
        if (permission == null) {
            GedikVpnService.turnOn(this)
        } else {
            @Suppress("DEPRECATION")
            startActivityForResult(permission, REQUEST_VPN)
        }
    }

    /** Elle ayarlanmış Özel DNS varken Gedik'in neden çalışmayacağını anlatır. */
    private fun explainPrivateDns(server: String) {
        AlertDialog.Builder(this)
            .setTitle(R.string.private_dns_title)
            .setMessage(getString(R.string.private_dns_message, server))
            .setPositiveButton(R.string.open_settings) { _, _ ->
                startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS))
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Sabit değerler. */
    private companion object {
        /** VPN izni penceresi. */
        const val REQUEST_VPN = 1

        /** Saklanan sekme seçimi. */
        const val CURRENT_TAB = "tab"
    }
}
