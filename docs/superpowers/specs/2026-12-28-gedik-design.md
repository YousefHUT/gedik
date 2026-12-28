# Gedik: tasarım

Tarih: 2026-12-28 · Durum: onaylandı, uygulandı

**Gedik** (TDK): aralık; dağ geçidi.

## Amaç

Bazı ağlarda DNS cevabı yolda değişir veya bağlantının ilk TLS paketi karşıya ulaşmaz. Gedik, bütün sitelerin
adresini şifreli DNS'ten alır; olağan bağlantı kurulamayan sitelerde ilk paketi parçalara ayırarak gönderir. Site
listesi istemez: uygulamaların arka planda kullandığı adresler de kapsanır. Linux'ta tek tıkla açılıp kapanır.

"(karar)" ile işaretlenenler kullanıcının söyledikleri değil, tasarımda yapılan seçimlerdir.

## Hedefler

1. Tek komutla ve tek şifreyle kurulum.
2. Tepsi simgesine tek tıkla aç/kapa. Kurulumdan sonra şifre sorulmaz.
3. Firefox'ta sertifika veya güvenlik hatası çıkmaması. Sertifika kurulmaz, tarayıcı ayarı değişmez.
4. Her sitede kendiliğinden çalışır; kullanıcıdan site adı istemez. Depoda hiçbir hizmetin adı geçmez (karar).
5. Gedik kapanır veya çökerse internet normale döner.

## Kapsam dışı (ilk sürüm)

- Windows ve macOS (karar: yakalama yöntemi farklı, sonraki sürüm).
- UDP trafiği (sesli görüşme gibi).
- IP gizleme, uzak sunucu, trafiği başka ülkeden geçirme. Gedik bir VPN değildir.
- Konteynerlerin ve aynı ağdaki başka cihazların trafiği.

## Olursa başarısız sayılır

- Gedik kapalıyken internetin veya tek bir sitenin bozuk kalması.
- Gedik olmadan açılan bir sitenin Gedik açıkken açılmaması veya paketinin gereksiz yere değiştirilmesi.
- Şifreli içeriğin çözülmesi, sahte sertifika kullanılması, telemetri gönderilmesi.

## Yazım kuralları

- Kod, komut, dosya adı ve commit mesajları İngilizce. Uygulamanın adı her yerde `gedik`.
- Her tanımın (modül, yapı, trait, fonksiyon, sabit) başında ne yaptığını anlatan Türkçe `///` yorumu bulunur.
  Derleme bunu zorunlu kılar: `missing_docs` ve `clippy::missing_docs_in_private_items` hata sayılır.
- Arayüz metinleri ve README Türkçe; README'de kısa İngilizce özet (karar).
- Metinler nötr ve doğru olur: aracın teknik olarak ne yaptığı açıkça yazılır, hedef site veya kurum anılmaz.

## Yaklaşımlar

| Yol | Artı | Eksi |
|---|---|---|
| **A. nftables ile yerel aktarıcıya yönlendirme (seçildi)** | Tarayıcı gerçek adresi görür; ayar değişmez; kök yetkisi olmadan test edilir | Bütün HTTPS trafiği yerel bir süreçten geçer |
| B. eBPF / NFQUEUE | En hızlı | Çekirdek sürümüne bağımlı, hata ayıklaması zor |
| C. SOCKS/PAC vekil sunucusu | Kök yetkisi istemez | Uygulamalar ayara uymayabilir; kapanınca tarayıcı internetsiz kalır |

`/etc/hosts` yöntemi elendi: servis durunca siteler açılmaz, her alt alan adı elle yazılır.

**Doğrulanan:** Yalıtılmış ağ ortamında (`unshare -Urn`) IPv4/IPv6 443 yönlendirmesi, asıl hedefin okunması,
DNS yönlendirmesi, işaretli soketin döngüye girmemesi ve kuralların temizlenmesi çalıştı. DNS dinleyicisi
`0.0.0.0`'a değil `127.0.0.1`'e bağlanmalı; aksi hâlde cevap istemciye ulaşmıyor.
**Henüz doğrulanmayan:** İlk paketin ulaşmadığı gerçek bir ağda sonuç.

## Nasıl çalışır

1. Sistemin DNS soruları Gedik'e yönlenir. Genel internet adları şifreli DNS'e (DoH) sorulur; yerel ağ adları,
   dokunulmayan siteler ve DoH'un bilmediği adlar asıl DNS sunucusuna değiştirilmeden iletilir.
2. Genel internete giden bütün 443/TCP bağlantıları yerel aktarıcıya yönlenir. Yerel ağ adresleri yönlenmez.
3. Aktarıcı ilk TLS paketindeki site adını okur ve paketi önce olduğu gibi gönderir.
4. Karşı taraf bağlantıyı keser veya 1,5 saniye susarsa bütün bölme yöntemleri aynı anda denenir, ilk cevap veren
   kullanılır. Olağan bağlantı bu sırada beklemeye devam eder; yavaş bir site bu yüzden kopmaz.
5. Çalışan yöntem o alan adı için yalnızca bellekte tutulur; sonraki bağlantılar beklemeden kurulur.
6. Şifreleme tarayıcı ile site arasında kalır. Gedik içeriği göremez, sertifika hatası oluşmaz.

## Komutlar

| Komut | Görevi |
|---|---|
| `gedik install` / `gedik uninstall` | Kurulum ve temiz kaldırma (sudo) |
| `gedik on` / `gedik off` | Aç / kapat |
| `gedik status` | Durum ve paketi bölünen alan adı sayısı |
| `gedik test [site]` | Şifreli DNS'i, istenirse bir siteyi doğrulanmış bağlantıyla dener |
| `gedik exclude add / remove / list` | Dokunulmayacak siteler (örneğin şirket içi adresler) |
| `gedik daemon`, `gedik tray` | systemd ve masaüstünün başlattığı iç komutlar |

Dokunulmayan bir alan adı alt alan adlarını da kapsar.

## Kod düzeni ve SOLID

Tek Rust programı. Her modülün tek görevi vardır; dış dünyaya dokunan her şey bir trait arkasındadır.

| Modül | Görevi | Trait |
|---|---|---|
| `domain` | Alan adı, dokunulmayan siteler, durum türleri; ağ veya dosya erişimi yok | – |
| `tls` | İlk TLS paketinden site adını okuma | – |
| `strategy` | İlk paketi bölme yöntemleri | `SplitStrategy` |
| `resolver` | Şifreli DNS | `Resolver` |
| `dns` | Yerel DNS yönlendirici | – |
| `relay` | TCP aktarıcı, yöntem denemesi ve bellek | – |
| `firewall` | nftables tablosu | `TrafficRedirector` |
| `store` | Dokunulmayan siteler ve ayarlar | `SiteStore` |
| `control` | Tepsi ve komutlarla servis arasındaki soket | `ServiceController` |
| `tray`, `cli`, `install` | Arayüz ve kurulum | – |

- **S:** Modül başına tek görev. **O:** Yeni yöntem, `SplitStrategy` uygulayıp `all()` içine eklenerek gelir; aktarıcı
  değişmez. **L:** Her yöntem aynı sözleşme testinden geçer: parçalar birleşince özgün bayt dizisi çıkar.
  **I:** Trait'ler küçük tutulur. **D:** `relay` ve `dns` somut türlere değil trait'lere bağlıdır; nesneler yalnızca
  `main` içinde kurulur.

## Ağ kuralları

- Her şey tek tabloda: `inet gedik`. Başka tabloya veya kurala dokunulmaz.
- Yerel, özel ve CGNAT (Tailscale) adresleri dışındaki 443/TCP yönlenir.
- 443/UDP yalnızca paketi bölünen sitelerin IP'lerine reddedilir (24 saat); diğer sitelerde QUIC çalışmaya devam eder.
- İşaretli soketler yönlenmez: Gedik'in kendi bağlantıları (`0x6ed1`) ve VPN istemcileri.
- Kurallar sistemin `nft` komutuyla yazılır.

## DNS

- Sistemin DNS sunucuları açılışta ve ağ değişince okunur
  (`/run/systemd/resolve/resolv.conf`, yoksa `/etc/resolv.conf`).
- Her sunucu için ayrı bir yerel kapı açılır; yalnızca o sunucuya giden 53 numaralı kapı trafiği oraya yönlenir.
  Gedik'in cevaplamadığı sorular asıl sunucusuna gider. Tailscale gibi araçların DNS'ine dokunulmaz.
- DoH: Cloudflare, Google, Quad9; HTTP/2 üzerinden tek bağlantı. IP ile bağlanılır, sertifika doğrulanır.
- DoH'a ulaşılamazsa son bilinen cevap, o da yoksa asıl DNS sunucusu kullanılır; otel ve kafe giriş sayfaları açılır.
- `100.64.0.0/10` içindeki DNS sunucularına (Tailscale) dokunulmaz.
- Açılış ve kapanışta sistem DNS önbelleği temizlenir.

## Yöntemler

- Sıra: doğrudan, TLS kaydını bölme, paketi site adının ortasından bölme, çoklu bölme, sıra değiştirme (düşük TTL),
  OOB ve birleşimleri. Doğrudan bağlantı çalışıyorsa paket değiştirilmez.
- Canlı bağlantıda başarı ölçütü karşı taraftan gelen TLS el sıkışmasıdır; `gedik test` sertifikayı da doğrular.
- Ağ değişince bellekteki yöntemler unutulur. Ziyaret edilen adlar diske yazılmaz.

## Yetki ve güvenlik

- Servis yetkisiz bir kullanıcıyla ve yalnızca `CAP_NET_ADMIN` ile çalışır. systemd kısıtlamaları açıktır.
- `ExecStopPost=+` (kök yetkisiyle) ağ tablosunu her durumda siler: normal kapanış, çökme, zorla sonlandırma.
- polkit kuralı yalnızca kuran kullanıcıya ve yalnızca `gedik.service` için başlat/durdur izni verir.
- Kontrol soketi bağlanan sürecin kullanıcı kimliğini denetler; yalnızca kuran kullanıcı ve kök kabul edilir.
- Dokunulmayan site adları denetlenir; `com` veya `com.tr` gibi genel son ekler reddedilir.
- Dinleyiciler yalnızca `127.0.0.1` ve `::1` üzerindedir.
- Günlükte site adı tutulmaz; yalnızca hata ve yöntem değişimi yazılır.

## Tepsi

```
[simge]  sol tık: aç / kapat           Menü (sağ tık)
  bütün    kapalı                        Açık · 2 alan adında paket bölünüyor
  aralıklı, turkuaz   açık               Aç / Kapat
  aralıklı, sarı      bağlantı sorunu    Bağlantıyı test et
                                         Oturum açılınca başlat
                                         Çıkış
```

- Durum hem şekilden hem renkten anlaşılır. Simge açık ve koyu panele uyar.
- Çıkış, Gedik açıksa bunu söyler ve önce kapatmayı önerir.
- GNOME'da tepsi eklentisi gerekir; yoksa uygulama menüsündeki "Gedik" kaydı aç/kapa yapar ve bildirim gösterir (karar).
- Oturumla birlikte başlatma varsayılan olarak kapalıdır (karar).

## Logo

Halka G: `assets/gedik.svg`. Tepsi simgesi aynı ölçülerle `src/tray/icon.rs` içinde çizilir.

## Kurulum ve dağıtım

- x86_64 ve aarch64 için bağımsız tek dosya, SHA-256 özetleriyle. GitHub Actions derler.
- Kurulum: arşivi aç, `sudo ./gedik install`.
- Gerekenler: systemd, nftables, polkit. Eksikse hiçbir şey değiştirilmeden durulur ve paketin adı yazılır.
- Lisans MIT (karar). GPL lisanslı projelerden kod alınmaz.
- Commit'lerde kişisel e-posta yerine GitHub'ın gizli adresi kullanılır (karar).
- Depo özel başlar; herkese açılması kullanıcının ayrı kararıdır (karar).

## Hata durumları

| Durum | Davranış |
|---|---|
| İnternet yok | Sarı simge, "İnternet bağlantısı yok"; bağlantı gelince yeniden dener |
| DoH sunucularına ulaşılamıyor | Sarı simge; asıl DNS kullanılır, 15 saniyede bir yeniden denenir |
| Hiçbir yöntem çalışmıyor | Olağan bağlantı beklenir; Gedik olmasaydı alınacak sonuç alınır |
| IPv6 bağlantısı kurulamıyor | Aynı site IPv4 üzerinden denenir |
| Servis çöktü | Kurallar silinir, systemd yeniden başlatır; art arda 3 çöküşte kapalı kalır ve bildirir |
| Yerel kapı dolu | Boş bir kapı seçilir |

## Test

- **Birim:** Site adı okuma, yöntemlerin ortak sözleşmesi, DNS ayrıştırma, alan adı eşleşmesi
  (`example.com.other.org`, `example.com` ile eşleşmemeli).
- **Uçtan uca, kök yetkisiz:** Yalıtılmış ağda, yanlış cevap veren DNS ve bütün hâlindeki ilk paketi düşüren bir ara
  düğüm. Gedik kapalıyken bağlantı kurulmamalı, açıkken sertifikası doğrulanmış bağlantı kurulmalı,
  gereksinimi olmayan ve yavaş cevap veren siteler paketi bölünmeden açılmalı.
- **Çökme:** Servis zorla öldürülür; tablo silinmiş ve internet çalışıyor olmalı.
- **Gerçek kullanım:** Bu bilgisayarda kurulum, tepsi, Firefox ve masaüstü uygulaması; ardından mobil veri gibi başka
  bir ağ. Denenmeyen ağlar için README'de söz verilmez.

## Yapımcıya kalan

Rust kütüphaneleri, zaman aşımı süreleri ve modül içi ayrıntılar.
