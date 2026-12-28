# Gedik: Windows ve macOS taşıma tasarımı

Tarih: 2026-12-28 · Durum: onay bekliyor · Temel: [Linux tasarımı](2026-12-28-gedik-design.md)

"(karar)" ile işaretlenenler tasarımda yapılan seçimlerdir.

## Amaç

Linux sürümünün davranışını Windows 10/11 ve macOS 13+ üzerinde sunmak: tek kurulum, tek tıkla aç/kapa, her sitede
kendiliğinden çalışma, sertifika kurmama, kapanınca iz bırakmama.

## Ortak kalan kısım

`domain`, `tls`, `strategy`, `resolver`, `relay` (bağlantı denemesi ve bellek), `dns` (cevaplama) ve `app` değişmez.
İşletim sistemine bağlı parçalar `platform/{linux,windows,macos}` altında aynı trait'leri uygular:

| Trait | Linux (var) | Windows | macOS |
|---|---|---|---|
| `TrafficRedirector` | nftables | WinDivert | pf |
| `OriginalTarget` | `SO_ORIGINAL_DST` | WinDivert bağlantı tablosu | `pfctl -s state` |
| `ServiceController` | systemd | Windows hizmeti | launchd |
| `ControlChannel` | Unix soketi | adlandırılmış kanal | Unix soketi |
| `Installer` | systemd + polkit | hizmet + erişim izni | launchd + uygulama paketi |
| `TrayView` | ksni | tray-icon | tray-icon |

## Yaklaşımlar

| Yol | Artı | Eksi |
|---|---|---|
| **A. Her sistemin kendi yönlendirmesi: WinDivert ve pf (seçildi)** | Bütün uygulamaları kapsar; mevcut yapı ve testler korunur | Windows'ta sürücü gerekir, antivirüs uyarabilir |
| B. Sanal ağ kartı (TUN) | İki sistemde ortak kod | Oyunlar dâhil bütün trafik geçer; kullanıcı alanında ayrı bir TCP yığını gerekir |
| C. Sistem vekil sunucusu (PAC) | Sürücü ve yönetici izni istemez | Ayara uymayan uygulamalar ve güncelleyiciler kapsanmaz |

## Windows

- **Yönlendirme:** WinDivert 2.2.2 (LGPLv3/GPLv2, imzalı sürücü) 443/TCP ve 53 numaralı kapıyı yerel aktarıcıya çevirir.
  Gedik'in kendi bağlantıları ayrılmış bir kaynak kapı aralığından çıkar ve filtre dışında tutulur.
- **Çökme:** Süreç bitince WinDivert filtresi kendiliğinden kalkar.
- **Yetki:** Hizmet yönetici haklarıyla çalışır. Hizmetin erişim listesine yalnızca kuran kullanıcı için başlat/durdur
  izni eklenir; kurulumdan sonra yönetici onayı sorulmaz.
- **Dağıtım:** `gedik.exe`, `WinDivert.dll` ve `WinDivert64.sys` içeren zip; `gedik.exe install`. DLL ayrı dosya kalır
  (LGPL gereği değiştirilebilir). İlk sürüm yalnızca x86_64 (karar).
- **Bilinen risk:** Bazı antivirüsler WinDivert'i şüpheli gösterir. Gedik imzasız olduğu için SmartScreen de uyarır.
  README antivirüs kapatmayı önermez; dosya özetleriyle doğrulamayı anlatır.

## macOS

- **Yönlendirme:** Ayrı bir pf çapasında (`gedik`) `route-to lo0` ve `rdr`. Servis `_gedik` kullanıcısıyla çalışır ve
  kurallar bu kullanıcıyı hariç tutar.
- **Çökme:** pf kuralları süreçten bağımsız yaşar. Kökte çalışan küçük bir gözcü, servis bitince çapayı boşaltır.
- **Aç/kapa:** launchd işi hep yüklü kalır, kapalıyken kural yazmaz. Tepsi, soketten "aç" veya "kapat" ister.
- **Dağıtım:** Apple Silicon ve Intel için `Gedik.app`. Apple geliştirici hesabı olmadığından noter onayı yoktur; ilk
  açılışta kullanıcının Gizlilik ve Güvenlik'ten izin vermesi gerekir.
- **Bilinen risk:** Bazı VPN arayüzlerinde pf yönlendirmesi çalışmayabilir.

## Sıra

1. Linux kodunu `platform` yapısına taşı; bütün mevcut testler geçmeli.
2. Windows sürümü.
3. macOS sürümü.

## Test

- **Birim testleri:** Üç sistemde GitHub Actions.
- **Windows:** Sanal makinede kurulum, aç/kapa, çökme, Firefox. Taklit ağ için hedef makinede ilk paketi düşüren
  ayrı bir Linux ağ alanı kullanılır.
- **macOS:** Elde Mac yoksa yalnızca GitHub Actions'ın macOS makinesi: derleme, pf yönlendirmesi, kurulum ve kaldırma.
  Tepsi görünümü ve gerçek ağ denenmeden sürüm "deneysel" olarak yayımlanır.
- Denenmeyen hiçbir şey README'de çalışıyor diye yazılmaz.
