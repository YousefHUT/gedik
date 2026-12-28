<p align="center"><img src="assets/gedik.svg" alt="Gedik logosu" width="120"></p>

# Gedik

Sitelerin adresini şifreli DNS'ten alan, bağlantı kurulamayan sitelerde ilk TLS paketini parçalara ayırarak gönderen
Linux aracı. Sistem tepsisinden tek tıkla açılıp kapanır; site listesi istemez.

*Gedik: aralık; dağ geçidi (TDK).*

> **English:** Gedik is a Linux tray tool written in Rust. It resolves names over HTTPS and relays outgoing HTTPS
> connections through a small local process (nftables redirection). Connections are first sent unchanged; if a site
> does not answer, the first TLS packet (ClientHello) is split. It does not decrypt traffic, install certificates or
> use a remote server.

## Kurulum

systemd, nftables ve polkit gerekir.

```bash
cargo build --release
sudo ./target/release/gedik install
```

Ardından uygulama menüsünden **Gedik**'i aç. Güncellemek için aynı komutları yeniden çalıştır.

GNOME'da tepsi simgesi için AppIndicator eklentisi gerekir. Eklenti yoksa menüdeki **Gedik** kaydı doğrudan
açma/kapama yapar.

## Kullanım

- **Sol tık:** aç / kapat.
- **Sağ tık:** durum, bağlantı testi, oturumla birlikte başlatma.

| Simge | Anlamı |
|---|---|
| Bütün halka | Kapalı |
| Aralıklı halka, turkuaz çizgi | Açık |
| Aralıklı halka, sarı çizgi | Bağlantı sorunu var |

Terminalden:

```bash
gedik on
gedik status
gedik test                      # şifreli DNS çalışıyor mu?
gedik test example.com          # bu siteye hangi yöntemle bağlanılıyor?
gedik exclude add example.com   # bu siteye ve alt alan adlarına dokunma
gedik off
```

Kaldırmak için: `sudo gedik uninstall`

## Nasıl çalışır?

```
uygulama ──DNS sorusu──▶ Gedik ──genel ad──▶ şifreli DNS (HTTPS)
                               └─yerel ad──▶ sistemin DNS sunucusu
uygulama ──HTTPS──▶ Gedik ──olduğu gibi──▶ site
                          └─cevap yoksa, parçalı ilk paket──▶ site
```

1. Genel internet adları Cloudflare, Google veya Quad9'a HTTPS ile sorulur. Yerel adlar ve şifreli DNS'in bilmediği
   adlar sistemin DNS sunucusuna bırakılır.
2. nftables, genel internete giden 443/TCP bağlantılarını yerel aktarıcıya verir. Yerel ağ adresleri yönlenmez.
3. Aktarıcı ilk paketi önce olduğu gibi gönderir. Karşı taraf bağlantıyı keser veya 1,5 saniye susarsa dokuz bölme
   yöntemi aynı anda denenir. Çalışan yöntem o alan adı için bellekte tutulur, sonraki bağlantılar beklemez.

## Güvenlik ve gizlilik

- Şifreleme uygulama ile site arasında kalır. Gedik içeriği okuyamaz, sertifika kurmaz.
- Servis yetkisiz bir kullanıcıyla ve yalnızca `CAP_NET_ADMIN` yetkisiyle çalışır.
- Kapanınca veya çökünce ağ kuralları silinir. `/etc/hosts` ve tarayıcı ayarları değişmez.
- Şifresiz aç/kapa izni yalnızca kuran kullanıcıya ve yalnızca `gedik.service` için verilir.
- Telemetri yoktur; ziyaret edilen adlar diske veya günlüğe yazılmaz.
- DNS soruları internet sağlayıcısı yerine yukarıdaki DNS şirketlerine gider.

## Sınırlar

- Yalnızca bu bilgisayardaki TCP bağlantıları işlenir; sesli görüşme gibi UDP trafiği işlenmez.
- IP adresini gizlemez, VPN değildir.
- Şirket ağı aynı adı içeride farklı bir adrese yönlendiriyorsa o adı `gedik exclude add` ile dışarıda bırak.
- Belirli bir ağ kartına sabitlenmiş (`SO_BINDTODEVICE`) uygulamaların bağlantıları kurulamayabilir.
- Her ağda sonuç vereceğinin garantisi yoktur.

Kullanıldığı yerdeki kurallara uymak kullanıcının sorumluluğundadır.

## Geliştirme

```bash
cargo test                      # kök yetkisi gerekmez
cargo clippy --all-targets -- -D warnings
```

`tests/isolated_network.rs`, ayrı bir ağ alanında sahte bir internet kurar ve Gedik'i gerçek ağa dokunmadan uçtan
uca dener. `unshare`, `iproute2`, `iptables` ve `nftables` ister.

Yeni bir bölme yöntemi eklemek için [`SplitStrategy`](src/strategy/mod.rs) uygulanıp `all()` listesine yazılır;
ortak testler yöntemi kendiliğinden denetler.

## Lisans

[MIT](LICENSE)
