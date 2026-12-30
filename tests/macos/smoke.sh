#!/bin/bash
# Gedik'i gerçek bir macOS'a kurup açma, kapama, çökme ve kaldırma davranışını dener.
# Yalnızca geçici makinelerde çalıştırılmalıdır.
set -u
app="$1/Contents/MacOS/gedik"
site=www.python.org
failed=0

check() { # ad, komutun sonucu, ayrıntı
	if [ "$2" = 0 ]; then echo "ok    $1 ${3:-}"; else echo "HATA  $1 ${3:-}"; failed=$((failed + 1)); fi
}
fetch() { curl -sS -o /dev/null -m 12 -w '%{http_code} %{ssl_verify_result}' "https://$1/" 2>&1; }
works() { [[ "$1" =~ ^[23][0-9][0-9]\ 0$ ]]; }
rules() { sudo pfctl -a com.apple/gedik -s nat 2>/dev/null; }

text="$(fetch $site)"; works "$text"; check "başlangıçta site açılıyor" $? "$text"
sudo pfctl -s rules 2>/dev/null | grep -q 'com.apple/\*'; check "sistem kuralları bölümü okuyor" $?

out="$(sudo "$app" install 2>&1)"; check "kurulum" $? "$out"
gedik status; [ -z "$(rules)" ]; check "kapalıyken kural yok" $?
out="$(gedik on 2>&1)"; check "yönetici olmadan açılıyor" $? "$out"
rules
for host in $site python.org github.com www.apple.com; do text="$(fetch $host)"; works "$text"; check "açıkken $host" $? "$text"; done
curl -sN --limit-rate 1k -o /dev/null -m 4 "https://$site/" & sleep 2
sudo pfctl -s state 2>/dev/null | grep -E ':443 <- |443\] <- ' | head -3
sudo pfctl -s state 2>/dev/null | grep -qE '<- [^ ]+:443 <- '; check "bağlantı aktarıcıdan geçti" $?
wait
out="$(gedik test $site)"; [[ "$out" == *bağlanıldı* ]]; check "site denemesi" $? "$out"
dig +short +time=3 $site | grep -q .; check "DNS cevap veriyor" $?
sudo pfctl -s state 2>/dev/null | grep -qE 'udp .*<- [^ ]+:53 <- '; check "DNS Gedik'e yönlendi" $?

out="$(gedik block on 2>&1)"; [[ "$out" =~ [0-9]{2,3}\.[0-9]{3}\ adres ]]; check "liste indi" $? "$out"
out="$(dig +short +time=3 doubleclick.net)"; [ "$out" = 0.0.0.0 ]; check "listedeki adres engelleniyor" $? "$out"
gedik allow add doubleclick.net
out="$(dig +short +time=3 doubleclick.net)"; [ -n "$out" ] && [ "$out" != 0.0.0.0 ]; check "izin verilen adres açılıyor" $? "$out"
out="$(gedik block off 2>&1)"; [[ "$out" == *kapalı* ]]; check "engelleme kapandı" $? "$out"
for server in cloudflare google adguard dnssb opendns; do gedik dns off $server >/dev/null; done
out="$(gedik test 2>&1)"; [[ "$out" == Açık* && "$out" != *ulaşılamıyor* ]]; check "DNS sunucusu seçildi" $? "$out"
for server in cloudflare google adguard dnssb opendns; do gedik dns on $server >/dev/null; done

out="$(gedik off 2>&1)"; check "yönetici olmadan kapanıyor" $? "$out"
[ -z "$(rules)" ]; check "kapanınca kural kalmadı" $?
text="$(fetch $site)"; works "$text"; check "kapalıyken site açılıyor" $? "$text"

gedik on >/dev/null
sudo pkill -9 -f 'daemon --worker'; sleep 1
[ -z "$(rules)" ]; check "çökünce kurallar silindi" $?
text="$(fetch $site)"; works "$text"; check "çökünce internet çalışıyor" $? "$text"
sleep 5; out="$(gedik status)"; [[ "$out" == Açık* ]]; check "servis geri geldi" $? "$out"
text="$(fetch $site)"; works "$text"; check "geri gelince site açılıyor" $? "$text"

/Applications/Gedik.app/Contents/MacOS/gedik tray & tray=$!
sleep 5; kill -0 $tray; check "menü çubuğu simgesi çalışıyor" $?
screencapture -x tray.png || true
gedik tray; out="$(gedik status)"; [ "$out" = Kapalı ]; check "ikinci tıklama kapattı" $? "$out"
gedik tray; out="$(gedik status)"; [[ "$out" == Açık* ]]; check "üçüncü tıklama açtı" $? "$out"
kill $tray

out="$(sudo gedik uninstall 2>&1)"; check "kaldırma" $? "$out"
[ ! -e /Applications/Gedik.app ] && [ ! -e "/Library/Application Support/Gedik" ] && [ ! -e /usr/local/bin/gedik ]
check "dosyalar silindi" $?
[ -z "$(rules)" ]; check "kurallar silindi" $?
text="$(fetch $site)"; works "$text"; check "kaldırınca site açılıyor" $? "$text"
exit $failed
