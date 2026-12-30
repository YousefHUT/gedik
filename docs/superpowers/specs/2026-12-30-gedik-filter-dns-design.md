# Adres engelleme, sorgu kaydı ve DNS sunucuları

## Amaç

Gedik adları şifreli DNS'ten sorduğu için ev ağındaki DNS tabanlı engelleme devreden çıkar. Aynı iş Gedik'in içinde,
her ağda (mobil veri dâhil) yapılır. Bir servis çalışmadığında hangi adın engellendiği görülebilir.

## Kararlar

- **Kapsam:** Linux, Windows, macOS ve Android. Karar veren kod ortaktır; sistemler yalnızca arayüzü sağlar.
- **Engelleme** başta kapalıdır. Engellenen ada `0.0.0.0` / `::` döner, ömrü 60 saniyedir; izin verilen ad bir dakikada açılır.
- **Öncelik:** dokunulmayan site → kullanıcının izni → kullanıcının engellediği → listedeki izin → listedeki ad.
- **Listeler:** Uygulama liste taşımaz, yalnızca adres bilir. Başlangıç adresi AdGuard DNS listesidir; kullanıcı istediği
  kadar `https://` adresi yazar. `||ad^`, `@@||ad^`, `*.ad`, düz ad ve hosts biçimleri okunur; düzenli ifade ve ortasında
  yıldız olan kurallar atlanır.
- **Güncelleme:** Aralık saat olarak seçilir (başlangıç 168), 0 yalnızca elle demektir. Zamanlayıcı yoktur: süre dolduysa
  gelen ilk DNS sorusu indirmeyi başlatır. Başarısız deneme 15 dakika sonra veya ağ değişince yinelenir, eski liste kalır.
  İndirme Gedik'in kendi aktarıcısından geçer; değişmemiş liste yeniden inmez (ETag).
- **Bellek:** Ad yerine 64 bitlik özet tutulur (213 bin ad ≈ 1,7 MB). Engelleme kapanınca bırakılır.
- **Sorgu kaydı** başta kapalıdır. Son 1000 soru yalnızca bellekte durur; kapatınca silinir.
- **DNS:** Tek sıralı liste vardır; açık sunucular üstten başlayarak denenir. Kullanıcının `https://` adresleri de aynı
  listededir. En az bir sunucu açık kalır. Kapalı sunucuya hiçbir durumda geçilmez, şifresiz DNS kabul edilmez.
- **Arayüz:** Tepsi yalnızca tek tıklık işleri taşır (aç/kapat, engelleme, ayarlar, çıkış). Bütün ayarlar ayrı bir
  programdadır (`gedik-settings`, egui); böylece sürekli çalışan servis ve tepsi büyümez. Android'de dört sekmeli alt çubuk
  kullanılır. Anahtarlar uygulamada çizilir, çünkü bazı telefon temaları onları arka plan rengine boyar.

## Dosyalar

Ayar klasöründe: `settings.json`, `lists.txt`, `allowed.txt`, `blocked.txt`, `exclusions.txt`. Metin dosyaları elle de
düzenlenebilir; masaüstü servisi değişikliği üç saniyede görür. İndirilen listeler ayrı önbellek klasöründedir.

## Değerlendirilen yollar

1. **Gedik içinde liste (seçildi):** her ağda çalışır, kişiselleşir; ara sıra indirme yapar.
2. Engelleme yapan DNS sunucusu: liste istemez ama tek şirkete bağlar ve izin listesi sunmaz.
3. Önce ev ağının DNS'ine sormak: yalnızca evde çalışır, soruları şifresiz gönderir.

## Sınırlar

- Engelleme bütün adrese uygulanır; aynı adresten gelen içeriğin bir bölümü ayrılamaz.
- Kendi şifreli DNS'ini kullanan tarayıcılar engellemeye uğramaz.
- Play Store bu özelliği kabul etmeyebilir; mağaza sürümü ayrıca kararlaştırılır.
