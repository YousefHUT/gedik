package tr.com.yousefhut.gedik

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.NameNotFoundException
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.system.OsConstants
import android.util.Log

/**
 * Gedik'in VPN servisi.
 *
 * Arayüze yalnızca DNS adresi ve açılmayan sitelere verilen özel aralık yönlenir. Kalan trafik doğrudan akar.
 */
class GedikVpnService : VpnService() {
    /** Ağ değişikliklerini çekirdeğe ileten izleyici. */
    private var watcher: NetworkWatcher? = null

    /** Açma ve kapama isteklerini karşılar; sistem "her zaman açık VPN" ile de başlatabilir. */
    override fun onStartCommand(intent: Intent?, flags: Int, id: Int): Int {
        if (intent?.action == ACTION_STOP) {
            turnOff()
            return START_NOT_STICKY
        }
        showNotification()
        turnOn()
        return START_STICKY
    }

    /** Kullanıcı başka bir VPN açınca veya izni geri alınca çalışır. */
    override fun onRevoke() = turnOff()

    /** Servis kapanırken çekirdeği de durdurur. */
    override fun onDestroy() {
        release()
        super.onDestroy()
    }

    /** Arayüzü kurar ve çekirdeği başlatır. */
    private fun turnOn() {
        release()
        val tunnel = runCatching { openTunnel() }.onFailure { Log.e(TAG, "arayüz açılamadı", it) }
        val descriptor = tunnel.getOrNull()?.detachFd() ?: return turnOff()
        val watcher = NetworkWatcher(this, Core::enterNetwork)
        val settings = CoreSettings(this)
        val started = runCatching {
            Core.start(descriptor, watcher.currentDns(), settings.folder, settings.cache)
        }
        if (started.isFailure) {
            Log.e(TAG, "çekirdek başlayamadı", started.exceptionOrNull())
            return turnOff()
        }
        watcher.start()
        this.watcher = watcher
        VpnState.isOn = true
    }

    /** Çekirdeği ve servisi kapatır. */
    private fun turnOff() {
        release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** Ağ izlemesini ve çekirdeği bırakır; ikinci kez çağrılması zararsızdır. */
    private fun release() {
        watcher?.stop()
        watcher = null
        Core.stop()
        VpnState.isOn = false
    }

    /** VPN arayüzünü açar; izin yoksa `null` döner. */
    private fun openTunnel(): ParcelFileDescriptor? {
        val builder = Builder()
            .setSession(getString(R.string.app_name))
            .setMtu(1500)
            .addAddress("10.111.0.1", 32)
            .addDnsServer(DNS_ADDRESS)
            .addRoute(DNS_ADDRESS, 32)
            .addRoute("198.18.0.0", 16)
            .allowFamily(OsConstants.AF_INET6)
            .setMetered(false)
            .setConfigureIntent(openAppIntent())
        for (app in Preferences(this).excludedApps + packageName) {
            try {
                builder.addDisallowedApplication(app)
            } catch (_: NameNotFoundException) {
                // Uygulama kaldırılmış.
            }
        }
        return builder.establish()
    }

    /** Android'in arka plan servislerinden istediği sessiz bildirimi gösterir. */
    private fun showNotification() {
        val name = getString(R.string.notification_channel)
        val channel = NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_MIN)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        val stop = PendingIntent.getService(this, 0, stopIntent(this), PendingIntent.FLAG_IMMUTABLE)
        val action = Notification.Action.Builder(null, getString(R.string.turn_off), stop).build()
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_mark)
            .setContentTitle(getString(R.string.state_on))
            .setContentIntent(openAppIntent())
            .addAction(action)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED)
        } else {
            startForeground(1, notification)
        }
    }

    /** Uygulama ekranını açan istek. */
    private fun openAppIntent(): PendingIntent = PendingIntent.getActivity(
        this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
    )

    companion object {
        /** Günlük etiketi. */
        private const val TAG = "gedik"

        /** Bildirim kanalı. */
        private const val CHANNEL = "status"

        /** Kapatma isteği. */
        private const val ACTION_STOP = "tr.com.yousefhut.gedik.STOP"

        /** Çekirdeğin DNS sorularını beklediği adres. */
        private const val DNS_ADDRESS = "10.111.0.2"

        /** Gedik'i açar; VPN izni önceden alınmış olmalıdır. */
        fun turnOn(context: Context) {
            context.startForegroundService(Intent(context, GedikVpnService::class.java))
        }

        /** Gedik'i kapatır. */
        fun turnOff(context: Context) {
            context.startService(stopIntent(context))
        }

        /** Servise kapanmasını söyleyen istek. */
        private fun stopIntent(context: Context) =
            Intent(context, GedikVpnService::class.java).setAction(ACTION_STOP)
    }
}
