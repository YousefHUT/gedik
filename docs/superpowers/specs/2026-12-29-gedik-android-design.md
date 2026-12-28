# Gedik: Android tasarımı

Tarih: 2026-12-29 · Durum: onaylandı, gerçek telefonda deneniyor · Temel: [Linux tasarımı](2026-12-28-gedik-design.md)

## Amaç

Gedik'i Android 10 ve üstünde, kök yetkisi istemeden ve telefonu yormadan sunmak.

## Nasıl çalışır

- VPN arayüzüne yalnızca iki hedef yönlenir: Gedik'in DNS adresi (`10.111.0.2`) ve özel aralık (`198.18.0.0/16`).
  Kalan trafik altındaki ağdan doğrudan akar; Gedik'e uğramaz.
- Bir ad ilk kez sorulduğunda siteye küçük bir deneme bağlantısı yapılır. Site olağan pakete cevap veriyorsa gerçek
  adresi döner.
- Site yalnızca bölünmüş pakete cevap veriyorsa ona özel bir adres verilir. Bağlantıları bu yüzden arayüze gelir ve
  masaüstündeki aktarıcıyla taşınır.
- Kararlar ağ başına ve yalnızca bellekte tutulur. Karar verilemeyen site doğrudan açılır, sonraki soruda yeniden denenir.
- Uygulama kendi VPN'inin dışındadır; soketleri ayrıca korumaya gerek kalmaz.

## Yaklaşımlar

| Yol | Artı | Eksi |
|---|---|---|
| Bütün trafiği arayüze almak | Deneme bağlantısı gerekmez | Video ve oyun dâhil her şey uygulamadan geçer, pil tüketir |
| Açılmayan sitelerin gerçek adreslerini yönlendirmek | Özel adres gerekmez | Her yeni adreste VPN yeniden kurulur, aynı sunucudaki siteler de etkilenir |
| **Açılmayan sitelere özel adres vermek (seçildi)** | VPN bir kez kurulur, yalnızca gereken trafik geçer | Gedik kapanınca özel adresler kısa süre önbellekte kalabilir |

## Hafiflik

- Zamanlayıcı ve yoklama yoktur; ağ değişikliğini sistem bildirir. Ekran açıkken durum saniyede bir yenilenir.
- Çekirdek tek iş parçacığında çalışır. Arayüz ek kütüphane kullanmaz.
- Ölçümler (Android 16 sanal telefon, x86_64, küçültülmüş sürüm): ekran kapalıyken 60 saniyede 10 ms işlemci,
  21 MB bellek (PSS). İki telefon mimarisini taşıyan APK 2,9 MB.

## Sınırlar

- Aynı anda tek VPN çalışır.
- Elle ayarlanmış Özel DNS varken adlar görülemez; uygulama bunu fark edip açıklar.
- Kendi şifreli DNS'ini kullanan uygulamalar kapsanmaz.
- İlk sürümler APK olarak depodan paylaşılır. Play Store sonraki adımdır.

## Play Store notları

- Paket adı `tr.com.yousefhut.gedik`; mağazaya yüklendikten sonra değiştirilemez.
- Google'ın VPN kuralı uzak sunuculu VPN'leri anlatır; yalnızca telefonun içinde çalışan bir uygulamayı açıkça ele
  almaz. Başvurmadan önce destek ekibine sorulmalıdır.
- VPN bildirim formu, kullanım videosu ve gizlilik metni gerekir. Mağazaya APK değil AAB yüklenir.
