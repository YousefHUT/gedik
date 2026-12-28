package io.github.yousefhut.gedik

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.VpnService
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.TextView
import kotlin.concurrent.thread

/** Aç/kapa düğmesinin bulunduğu ana ekran. */
class MainActivity : Activity() {
    /** Ekran açıkken durumu yenileyen zamanlayıcı; ekran kapanınca durur. */
    private val clock = Handler(Looper.getMainLooper())

    /** Aç/kapa düğmesi. */
    private lateinit var ring: RingView

    /** Durum yazısı. */
    private lateinit var state: TextView

    /** Durumun altındaki açıklama. */
    private lateinit var detail: TextView

    /** Durum değişince ekranı yenileyen dinleyici. */
    private val refresh = ::show

    /** Ekranı kurar. */
    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.main)
        ring = findViewById(R.id.ring)
        state = findViewById(R.id.state)
        detail = findViewById(R.id.detail)
        ring.setOnClickListener { toggle() }
        findViewById<View>(R.id.test).setOnClickListener { askSite() }
        findViewById<View>(R.id.apps).setOnClickListener {
            startActivity(Intent(this, AppsActivity::class.java))
        }
        findViewById<View>(R.id.always_on).setOnClickListener {
            startActivity(Intent(Settings.ACTION_VPN_SETTINGS))
        }
        findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.systemBarPadding()
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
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

    /** VPN izni penceresinin sonucunu alır. */
    @Deprecated("Activity sınıfının eski sonuç yolu; ek kütüphane gerektirmez")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == REQUEST_VPN && result == RESULT_OK) GedikVpnService.turnOn(this)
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

    /** Durumu gösterir ve ekran açık kaldıkça yineler. */
    private fun tick() {
        show()
        clock.postDelayed(::tick, 1000)
    }

    /** Düğmeyi ve yazıları şu anki duruma göre günceller. */
    private fun show() {
        val count = if (VpnState.isOn) Core.status() else 0
        val look = when {
            !VpnState.isOn -> RingView.Look.CLOSED
            count < 0 -> RingView.Look.TROUBLE
            else -> RingView.Look.OPEN
        }
        ring.look = look
        state.setText(if (VpnState.isOn) R.string.state_on else R.string.state_off)
        detail.text = when {
            look == RingView.Look.CLOSED -> getString(R.string.detail_off)
            look == RingView.Look.TROUBLE -> getString(R.string.detail_trouble)
            count == 0L -> getString(R.string.detail_direct)
            else -> getString(R.string.detail_split, count)
        }
        ring.contentDescription = "${getString(R.string.app_name)}: ${state.text}"
    }

    /** Denenecek siteyi sorar. */
    private fun askSite() {
        val input = EditText(this).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            hint = "example.com"
            setSingleLine()
        }
        val margin = (24 * resources.displayMetrics.density).toInt()
        val frame = FrameLayout(this).apply {
            setPadding(margin, 0, margin, 0)
            addView(input)
        }
        AlertDialog.Builder(this)
            .setTitle(R.string.test_title)
            .setView(frame)
            .setPositiveButton(R.string.test_run) { _, _ -> runTest(input.text.toString()) }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    /** Siteyi arka planda dener ve sonucu gösterir. */
    private fun runTest(site: String) {
        val dialog = AlertDialog.Builder(this)
            .setMessage(R.string.test_running)
            .setPositiveButton(android.R.string.ok, null)
            .show()
        thread {
            val result = Core.test(site)
            runOnUiThread { if (dialog.isShowing) dialog.setMessage(result) }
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

    /** İstek numaraları. */
    private companion object {
        /** VPN izni penceresi. */
        const val REQUEST_VPN = 1
    }
}

/** Durum ve gezinme çubuklarının kapladığı alan. */
fun WindowInsets.systemBarPadding(): android.graphics.Insets =
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
        getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
    } else {
        @Suppress("DEPRECATION")
        systemWindowInsets
    }
