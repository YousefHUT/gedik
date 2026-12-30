<p align="center"><img src="assets/gedik.svg" alt="Gedik logosu" width="120"></p>

# Gedik

Sitelerin adresini şifreli DNS'ten alan, bağlantı kurulamayan sitelerde ilk TLS paketini parçalara ayırarak gönderen
masaüstü aracı. Linux, Windows, Android ve macOS'ta (deneysel) çalışır. Sistem tepsisinden tek tıkla açılıp kapanır; site listesi istemez.

*Gedik: aralık; dağ geçidi (TDK).*

> **English:** Gedik is a tray tool written in Rust for Linux, Windows and macOS (experimental). It resolves names
> over HTTPS and relays outgoing HTTPS connections through a small local process. Connections are first sent unchanged; if a site
> does not answer, the first TLS packet (ClientHello) is split. It does not decrypt traffic, install certificates or
> use a remote server.

## Kurulum

| Sistem | İndir | Adımlar |
|---|---|---|
| **Windows 10/11** | [Zip](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-windows-x86_64.zip) | Klasöre çıkar, `install.cmd`'yi aç, yönetici onayını ver |
| **Linux** | [x86_64](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-linux-x86_64.tar.gz) · [aarch64](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-linux-aarch64.tar.gz) | Arşivi aç, `sudo ./gedik install` çalıştır, uygulama menüsünden **Gedik**'i aç |
| **Android 10+** | [APK](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-android.apk) | Aç, "bilinmeyen kaynak" iznini ver, halkaya dokun ve VPN iznini onayla |
| **macOS 13+** (deneysel) | [Apple Silicon](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-macos-arm64.zip) · [Intel](https://github.com/YousefHUT/gedik/releases/latest/download/gedik-macos-x86_64.zip) | **Gedik.app**'i aç, yönetici şifresini gir |

Güncellemek için aynı adımları yeni sürümle yinele. Kurulumdan sonra açıp kapatmak şifre istemez.

**Arch Linux:** Paket tarifi depodadır; pacman ile kurulur ve kaldırılır.

```bash
git clone --depth 1 https://github.com/YousefHUT/gedik
cd gedik/packaging/aur
makepkg -si
sudo gedik install
```

Güncellemek için klasörde `git pull` ve `makepkg -si`, kaldırmak için `sudo pacman -R gedik-bin` yeterlidir.

**Linux:** systemd, nftables ve polkit gerekir. GNOME'da tepsi simgesi AppIndicator eklentisi ister; eklenti yoksa
menüdeki **Gedik** kaydı doğrudan açma/kapama yapar.

**Windows:** Paket imzalı değildir, SmartScreen uyarabilir. Trafiği yönlendiren
[WinDivert](https://github.com/basil00/WinDivert) sürücüsünü bazı antivirüsler şüpheli gösterir. Antivirüsünü kapatma;
indirdiğin dosyanın özetini [SHA256SUMS.txt](https://github.com/YousefHUT/gedik/releases/latest/download/SHA256SUMS.txt) ile karşılaştır.

**Android:** Root istemez. Android'in VPN özelliğini telefonun içinde kullanır, uzak sunucuya bağlanmaz; bu yüzden aynı
anda başka bir VPN çalışmaz. Yalnızca DNS soruları ve doğrudan açılmayan sitelerin bağlantıları uygulamadan geçer. **Özel
DNS** elle ayarlıysa "Otomatik" yapılmalıdır.

**macOS:** Uygulama Apple tarafından onaylanmamıştır. İlk açılışta **Sistem Ayarları → Gizlilik ve Güvenlik**
bölümünden izin vermen gerekir. Bu sürüm yalnızca otomatik testlerle denendi.

## Kullanım

- **Sol tık:** aç / kapat.
- **Sağ tık:** aç / kapat, adres engelleme ve **Ayarlar…**
- **Ayarlar penceresi:** engelleme listeleri, sorgu kaydı, DNS sunucuları, bağlantı testi, oturumla birlikte başlatma.
- **Android:** aynı ayarlar uygulamanın alt sekmelerindedir.

| Simge | Anlamı |
|---|---|
| Bütün halka | Kapalı |
| Aralıklı halka, turkuaz çizgi | Açık |
| Aralıklı halka, sarı çizgi | Şifreli DNS'e ulaşılamıyor; `gedik test` nedenini gösterir |

Terminalden:

```bash
gedik on
gedik status
gedik test                      # şifreli DNS çalışıyor mu?
gedik test example.com          # bu siteye hangi yöntemle bağlanılıyor?
gedik exclude add example.com   # bu siteye ve alt alan adlarına dokunma
gedik off
```

### Adres engelleme

İstenmeyen adresleri DNS cevabında durdurur. Başta kapalıdır. Gedik liste taşımaz; ilk açılışta
[AdGuard DNS listesini](https://github.com/AdguardTeam/AdguardSDNSFilter) indirir, istediğin listeleri de ekleyebilirsin.

```bash
gedik block on
gedik block status
gedik block update                                    # listeleri şimdi güncelle
gedik block every 3d                                  # 12h, 7d veya never
gedik block lists add https://example.com/liste.txt
gedik block add example.net                           # listede olmasa da engelle
gedik allow add example.com                           # listede olsa da engelleme
```

**Bir servis çalışmıyorsa:** `gedik log on` yaz, servisi yeniden dene, `gedik log --blocked` ile engellenen adları gör ve
gerekeni `gedik allow add` ile aç. Kayıt başta kapalıdır.

### DNS sunucuları

Açık sunucular yukarıdan aşağıya denenir.

```bash
gedik dns list
gedik dns move quad9 1                                # önce Quad9'u dene
gedik dns off google                                  # bunu hiç kullanma
gedik dns add https://dns.example.com/dns-query       # kendi sunucun
```

Kaldırmak için: `gedik uninstall` (Linux'ta `sudo` ile). Windows'ta komutun tam yolu
`"C:\Program Files\Gedik\gedik.exe"` olur.

## Nasıl çalışır?

```
uygulama ──DNS sorusu──▶ Gedik ──genel ad──▶ şifreli DNS (HTTPS)
                               └─yerel ad──▶ sistemin DNS sunucusu
uygulama ──HTTPS──▶ Gedik ──olduğu gibi──▶ site
                          └─cevap yoksa, parçalı ilk paket──▶ site
```

1. Genel internet adları Cloudflare, Google, Quad9, AdGuard, DNS.SB veya OpenDNS'e HTTPS ile sorulur. Yerel adlar ve şifreli DNS'in bilmediği
   adlar sistemin DNS sunucusuna bırakılır.
2. Genel internete giden 443/TCP bağlantıları yerel aktarıcıya verilir: Linux'ta nftables, Windows'ta WinDivert,
   macOS'ta pf ile. Yerel ağ adresleri yönlenmez.
3. Aktarıcı ilk paketi önce olduğu gibi gönderir. Karşı taraf bağlantıyı keser veya 1,5 saniye susarsa dokuz bölme
   yöntemi aynı anda denenir. Çalışan yöntem o alan adı için bellekte tutulur, sonraki bağlantılar beklemez.

## Güvenlik ve gizlilik

- Şifreleme uygulama ile site arasında kalır. Gedik içeriği okuyamaz, sertifika kurmaz.
- Linux'ta servis yetkisiz bir kullanıcıyla ve yalnızca `CAP_NET_ADMIN` yetkisiyle çalışır. Windows ve macOS'ta
  sistem servisi haklarıyla çalışır.
- Kapanınca veya çökünce yönlendirme kalkar. `hosts` dosyası ve tarayıcı ayarları değişmez.
- Şifresiz aç/kapa izni yalnızca kuran kullanıcıya ve yalnızca Gedik servisi için verilir.
- Telemetri yoktur. Sorulan adlar yalnızca sen sorgu kaydını açarsan ve yalnızca bellekte tutulur; kaydı kapatınca silinir.
- Adres engelleme açıkken liste adreslerine bağlanılır; başka bilgi gönderilmez.
- DNS soruları internet sağlayıcısı yerine yukarıdaki DNS şirketlerine gider.

## Sınırlar

- Yalnızca bu bilgisayardaki TCP bağlantıları işlenir; sesli görüşme gibi UDP trafiği işlenmez.
- IP adresini gizlemez, VPN değildir.
- Şirket ağı aynı adı içeride farklı bir adrese yönlendiriyorsa o adı `gedik exclude add` ile dışarıda bırak.
- Linux'ta belirli bir ağ kartına sabitlenmiş (`SO_BINDTODEVICE`) uygulamaların bağlantıları kurulamayabilir.
- macOS'ta bazı VPN'ler açıkken yönlendirme çalışmayabilir.
- Zapret gibi aynı işi yapan programlarla birlikte çalışmaz; Gedik böyle bir program açıkken başlamaz.
- Engelleme bütün adrese uygulanır; bir sayfanın yalnızca bir bölümü gizlenemez. Kendi şifreli DNS'ini kullanan
  tarayıcılar engellemeye uğramaz.
- Her ağda sonuç vereceğinin garantisi yoktur.

Kullanıldığı yerdeki kurallara uymak kullanıcının sorumluluğundadır.

## Geliştirme

```bash
cargo test                      # Linux'ta kök yetkisi gerekmez
cargo clippy --all-targets -- -D warnings
```

- **Linux:** `tests/isolated_network.rs`, ayrı bir ağ alanında sahte bir internet kurar ve Gedik'i gerçek ağa dokunmadan
  uçtan uca dener. `unshare`, `iproute2`, `iptables` ve `nftables` ister.
- **Windows:** `tests/windows/fetch-windivert.ps1` sürücüyü indirir; `WINDIVERT_PATH` onun klasörünü göstermelidir.
  Tepsi programı `--features tray-program` ile derlenir.
- **macOS:** `assets/macos/bundle.sh` uygulama paketini üretir.
- `tests/windows/smoke.ps1` ve `tests/macos/smoke.sh` gerçek kurulumu dener; yalnızca geçici makinelerde çalıştır.

- **Android:** Uygulama `android/` klasöründedir. JDK 17, Android SDK/NDK, `cargo-ndk` ve Rust'ın Android hedefleri gerekir:

```bash
cd android
./gradlew assembleRelease
```

  `cargo test --features mobile --test mobile_network`, telefon çekirdeğini gerçek bir VPN arayüzü ve sahte internetle dener.

Ayarlar penceresi `desktop/` klasöründedir: `cargo run -p gedik-settings`.

İşletim sistemine bağlı kod `src/platform` altındadır; kalan modüller ortaktır. Telefon çekirdeği `src/mobile` altındadır
ve yalnızca `mobile` özelliğiyle derlenir.

Yeni bir bölme yöntemi eklemek için [`SplitStrategy`](src/strategy/mod.rs) uygulanıp `all()` listesine yazılır;
ortak testler yöntemi kendiliğinden denetler.

## Lisans

[MIT](LICENSE). Windows paketindeki WinDivert ayrı bir projedir ve LGPLv3/GPLv2 ile dağıtılır; `windivert` Rust
kütüphanesi LGPL-3.0 lisanslıdır. Android uygulamasındaki simgeler Google Material Icons kaynaklıdır (Apache 2.0).
