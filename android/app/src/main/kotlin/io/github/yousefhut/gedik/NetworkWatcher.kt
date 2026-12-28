package io.github.yousefhut.gedik

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.os.Handler
import android.os.Looper

/**
 * Telefonun bağlı olduğu ağı izler.
 *
 * Yoklama yapmaz; ağ değişince sistem haber verir. Uygulama kendi VPN'inin dışında olduğu için gördüğü ağ
 * her zaman altındaki gerçek ağdır.
 */
class NetworkWatcher(context: Context, private val onChange: (dns: String) -> Unit) :
    ConnectivityManager.NetworkCallback() {
    /** Sistemin ağ yöneticisi. */
    private val manager = context.getSystemService(ConnectivityManager::class.java)

    /** En son bildirilen ağ ve DNS adresleri; aynı bilgi ikinci kez iletilmez. */
    private var last: Pair<Network, String>? = null

    /** İzlemeye başlar; bildirimler ana iş parçacığında gelir. */
    fun start() {
        val network = manager.activeNetwork
        val properties = network?.let(manager::getLinkProperties)
        if (network != null && properties != null) last = network to dnsOf(properties)
        manager.registerDefaultNetworkCallback(this, Handler(Looper.getMainLooper()))
    }

    /** İzlemeyi bırakır. */
    fun stop() = manager.unregisterNetworkCallback(this)

    /** Şu anki ağın DNS adresleri; ağ yoksa boş metin. */
    fun currentDns(): String =
        manager.getLinkProperties(manager.activeNetwork)?.let(::dnsOf).orEmpty()

    /** Ağın bağlantı bilgisi değişince çalışır. */
    override fun onLinkPropertiesChanged(network: Network, properties: LinkProperties) {
        val current = network to dnsOf(properties)
        if (current == last) return
        last = current
        onChange(current.second)
    }

    /** DNS adreslerini virgülle ayrılmış metne çevirir. */
    private fun dnsOf(properties: LinkProperties): String =
        properties.dnsServers.mapNotNull { it.hostAddress }.joinToString(",")

    companion object {
        /** Kullanıcının elle yazdığı Özel DNS sunucusu; ayarlı değilse `null`. */
        fun privateDnsServer(context: Context): String? {
            val manager = context.getSystemService(ConnectivityManager::class.java)
            return manager.getLinkProperties(manager.activeNetwork)?.privateDnsServerName
        }
    }
}
