package tr.com.yousefhut.gedik

/** Rust ile yazılmış çekirdek; uygulamada tek kopya çalışır. */
object Core {
    init {
        System.loadLibrary("gedik")
    }

    /**
     * Çekirdeği VPN arayüzüyle başlatır.
     *
     * [dns], ağın DNS adreslerini virgülle ayrılmış olarak; [settings] ve [cache], ayarların ve indirilen
     * listelerin klasörünü taşır.
     */
    external fun start(descriptor: Int, dns: String, settings: String, cache: String)

    /** Çekirdeği durdurur ve arayüzü kapatır. */
    external fun stop()

    /** Yeni ağın DNS adreslerini bildirir. */
    external fun enterNetwork(dns: String)

    /** Gedik üzerinden açılan alan adı sayısı; şifreli DNS'e ulaşılamıyorsa -1. */
    external fun status(): Long

    /** Siteyi dener ve sonucu açıklayan metni verir; ana iş parçacığında çağrılmamalıdır. */
    external fun test(site: String): String

    /** [folder] klasöründeki ayarın metin hâlini verir. */
    external fun read(folder: String, key: String): String

    /** Ayarı kaydeder ve çalışan çekirdeğe uygular; kabul edilmezse nedenini, edilirse boş metin döner. */
    external fun write(folder: String, key: String, value: String): String

    /** Adres engellemenin durumunu anlatan metin; Gedik kapalıysa boştur. */
    external fun filterStatus(): String

    /** Engelleme listelerini günceller ve sonucu verir; ana iş parçacığında çağrılmamalıdır. */
    external fun updateLists(): String

    /** Kayıttaki sorular; satır başına sekmeyle ayrılmış ad, engellendiyse 1, karar ve Unix saniyesi. */
    external fun queries(): String
}
