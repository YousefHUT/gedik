package io.github.yousefhut.gedik

import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService

/** Hızlı ayarlardaki aç/kapa kutucuğu. */
class GedikTile : TileService() {
    /** Durum değişince kutucuğu yenileyen dinleyici. */
    private val refresh = ::show

    /** Hızlı ayarlar açılınca durumu gösterir ve değişiklikleri dinler. */
    override fun onStartListening() {
        VpnState.listen(refresh)
        show()
    }

    /** Hızlı ayarlar kapanınca dinlemeyi bırakır. */
    override fun onStopListening() = VpnState.forget(refresh)

    /** Gedik'i açar veya kapatır; VPN izni yoksa uygulamayı açar. */
    override fun onClick() {
        when {
            VpnState.isOn -> GedikVpnService.turnOff(this)
            VpnService.prepare(this) == null -> GedikVpnService.turnOn(this)
            else -> openApp()
        }
    }

    /** Kutucuğu şu anki duruma göre boyar. */
    private fun show() {
        val tile = qsTile ?: return
        tile.state = if (VpnState.isOn) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.updateTile()
    }

    /** Hızlı ayarları kapatıp uygulamayı açar. */
    @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated")
    private fun openApp() {
        val intent = Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startActivityAndCollapse(
                PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE),
            )
        } else {
            startActivityAndCollapse(intent)
        }
    }
}
