package io.github.yousefhut.gedik

/** Rust ile yazılmış çekirdek; uygulamada tek kopya çalışır. */
object Core {
    init {
        System.loadLibrary("gedik")
    }

    /** Çekirdeği VPN arayüzüyle başlatır; [dns], ağın DNS adreslerini virgülle ayrılmış olarak taşır. */
    external fun start(descriptor: Int, dns: String)

    /** Çekirdeği durdurur ve arayüzü kapatır. */
    external fun stop()

    /** Yeni ağın DNS adreslerini bildirir. */
    external fun enterNetwork(dns: String)

    /** Gedik üzerinden açılan alan adı sayısı; şifreli DNS'e ulaşılamıyorsa -1. */
    external fun status(): Long

    /** Siteyi dener ve sonucu açıklayan metni verir; ana iş parçacığında çağrılmamalıdır. */
    external fun test(site: String): String
}
