# Gedik'i gerçek bir Windows'a kurup açma, kapama, çökme ve kaldırma davranışını dener.
# Yönetici haklarıyla ve yalnızca geçici makinelerde çalıştırılmalıdır.
param([Parameter(Mandatory)] [string] $Package, [Parameter(Mandatory)] [string] $Dropper)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$site = 'github.com'
$gedik = Join-Path $env:ProgramFiles 'Gedik\gedik.exe'
$failed = 0

function Check([string] $Name, [bool] $Passed, [string] $Details = '') {
    if ($Passed) { Write-Host "ok    $Name $Details" }
    else { Write-Host "HATA  $Name $Details"; $script:failed++ }
}
function Fetch([string] $Address) {
    ipconfig /flushdns | Out-Null
    $code = & curl.exe -sS -o NUL -m 12 -w '%{http_code} %{ssl_verify_result}' "https://$Address/" 2>&1
    "$code"
}
function Works([string] $Text) { $Text -match '^[23]\d\d 0$' }

# Kuran kullanıcı, yönetici olmayan ayrı bir hesaptır.
$secret = ConvertTo-SecureString ([guid]::NewGuid().ToString() + 'aA1!') -AsPlainText -Force
New-LocalUser -Name gediktest -Password $secret | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member gediktest
$credential = [pscredential]::new('gediktest', $secret)
$sid = (Get-LocalUser gediktest).SID.Value
function AsUser([string] $Arguments) {
    $out = Join-Path $env:PUBLIC 'gedik-out.txt'
    $command = "/C `"`"$gedik`" $Arguments > `"$out`" 2>&1`""
    $process = Start-Process cmd -ArgumentList $command -Credential $credential -WorkingDirectory $env:PUBLIC -Wait -PassThru -WindowStyle Hidden
    "$($process.ExitCode) $(Get-Content $out -Raw -Encoding utf8)".Trim()
}

$baseline = Fetch $site
$known = (Resolve-DnsName $site -Type A | Select-Object -First 1).IPAddress
Check 'başlangıçta site açılıyor' (Works $baseline) $baseline

& (Join-Path $Package 'gedik.exe') install --owner-sid $sid
Check 'kurulum' ($LASTEXITCODE -eq 0)
Check 'hizmet kayıtlı ve kapalı' ((Get-Service Gedik).Status -eq 'Stopped')

$on = AsUser 'on'
Check 'yönetici olmayan kullanıcı açabiliyor' ($on.StartsWith('0 ')) $on
$text = Fetch $site
Check 'açıkken site açılıyor' (Works $text) $text
$slow = Start-Process curl.exe -ArgumentList '-sN', '--limit-rate', '1k', '-o', 'NUL', '-m', '8', "https://$site/" -PassThru -WindowStyle Hidden
Start-Sleep 3
$relayed = @(netstat -n -p tcp | Select-String ':40\d{3}\s+(\S+):\d+\s+ESTABLISHED')
Check 'bağlantı aktarıcıdan geçti' ($relayed.Count -gt 0) "$($relayed.Count) bağlantı"
$slow.WaitForExit()
Check 'başka kullanıcı ayarları okuyamaz' (-not ((icacls (Join-Path $env:ProgramData 'Gedik')) -match 'Users|Everyone'))

Write-Host '-- adres engelleme ve DNS seçimi'
function Lookup([string] $Name) {
    ipconfig /flushdns | Out-Null
    "$((Resolve-DnsName $Name -Type A -DnsOnly -ErrorAction SilentlyContinue | Where-Object IPAddress | Select-Object -First 1).IPAddress)"
}
$filter = AsUser 'block on'
Check 'liste indi' ($filter -match '\d{2,3}\.\d{3} adres') $filter
$address = Lookup 'doubleclick.net'
Check 'listedeki adres engelleniyor' ($address -eq '0.0.0.0') $address
$allowed = AsUser 'allow add doubleclick.net'
$address = Lookup 'doubleclick.net'
Check 'izin verilen adres açılıyor' ($address -and $address -ne '0.0.0.0') "$allowed $address"
$off = AsUser 'block off'
Check 'engelleme kapandı' ($off -match 'kapalı') $off
foreach ($server in 'cloudflare', 'google', 'adguard', 'dnssb', 'opendns') { AsUser "dns off $server" | Out-Null }
$dns = AsUser 'test'
Check 'DNS sunucusu seçildi' ($dns -match 'Açık' -and $dns -notmatch 'ulaşılamıyor') $dns
foreach ($server in 'cloudflare', 'google', 'adguard', 'dnssb', 'opendns') { AsUser "dns on $server" | Out-Null }

Write-Host '-- sorunlu ağ'
$drop = Start-Process $Dropper -ArgumentList $site -PassThru -WindowStyle Hidden
Start-Sleep 3
Check 'taklit ağ çalışıyor' (-not $drop.HasExited)
$text = Fetch $site
Check 'açıkken site yine açılıyor' (Works $text) $text
$test = AsUser "test $site"
Check 'paket bölünerek bağlanıldı' ($test -match 'yöntem') $test
$status = AsUser 'status'
Check 'durum bölünen siteyi sayıyor' ($status -match '1 alan') $status
$off = AsUser 'off'
Check 'yönetici olmayan kullanıcı kapatabiliyor' ($off.StartsWith('0 ')) $off
$text = Fetch $site
Check 'kapalıyken site açılmıyor' (-not (Works $text)) $text
$address = (Resolve-DnsName $site -Type A -DnsOnly -ErrorAction SilentlyContinue | Select-Object -First 1).IPAddress
if (-not $address) { $address = $known }
$text = "$(& curl.exe -sS -o NUL -m 8 --resolve "${site}:443:$address" -w '%{http_code} %{ssl_verify_result}' "https://$site/" 2>&1)"
Check 'kapalıyken doğru adresle de açılmıyor' (-not (Works $text)) $text
Stop-Process $drop -Force
Start-Sleep 1
$text = Fetch $site
Check 'kapalıyken olağan ağ bozulmadı' (Works $text) $text

Write-Host '-- çökme'
AsUser 'on' | Out-Null
$daemon = Get-CimInstance Win32_Service -Filter "Name='Gedik'"
Stop-Process -Id $daemon.ProcessId -Force
$text = Fetch $site
Check 'çökünce internet çalışıyor' (Works $text) $text
Start-Sleep 5
Check 'hizmet kendiliğinden geri geldi' ((Get-Service Gedik).Status -eq 'Running')
$text = Fetch $site
Check 'geri gelince site açılıyor' (Works $text) $text

Write-Host '-- tepsi ve Firefox'
$tray = Join-Path $env:ProgramFiles 'Gedik\gedik-tray.exe'
$icon = Start-Process $tray -PassThru
Start-Sleep 4
Check 'tepsi simgesi çalışıyor' (-not $icon.HasExited)
$known = Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue |
    Where-Object { $_.GetValue('ExecutablePath') -match 'gedik-tray' }
Check 'Windows simgeyi kaydetti' ($null -ne $known) "$(if ($known) { $known[0].GetValue('InitialTooltip') })"
$known | ForEach-Object { Set-ItemProperty $_.PSPath IsPromoted 1 }
Start-Sleep 2
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$image = [System.Drawing.Bitmap]::new($bounds.Width, $bounds.Height)
try { [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size); $image.Save("$PWD\windows-tray.png") }
catch { Write-Host "ekran görüntüsü alınamadı: $_" }
$firefox = Join-Path $env:ProgramFiles 'Mozilla Firefox\firefox.exe'
$profile = New-Item -ItemType Directory -Force (Join-Path $env:TEMP 'gedik-firefox')
$page = Start-Process $firefox -ArgumentList '--headless', '--no-remote', '--profile', $profile, '--window-size', '1200,800', '--screenshot', "$PWD\windows-firefox.png", 'https://www.rust-lang.org/' -PassThru
$page.WaitForExit(60000) | Out-Null
Check 'Firefox sayfayı açtı' ((Test-Path windows-firefox.png) -and (Get-Item windows-firefox.png).Length -gt 20000)
Start-Process $tray -Wait
Check 'ikinci tıklama kapattı' ((Get-Service Gedik).Status -eq 'Stopped')
Start-Process $tray -Wait
Check 'üçüncü tıklama açtı' ((Get-Service Gedik).Status -eq 'Running')

Write-Host '-- kaldırma'
& $gedik uninstall
Check 'kaldırma' ($LASTEXITCODE -eq 0)
Start-Sleep 6
Check 'hizmet silindi' (-not (Get-Service Gedik -ErrorAction SilentlyContinue))
Check 'klasörler silindi' (-not ((Test-Path (Split-Path $gedik)) -or (Test-Path (Join-Path $env:ProgramData 'Gedik'))))
Check 'güvenlik duvarı kuralı silindi' (-not (Get-NetFirewallRule -DisplayName Gedik -ErrorAction SilentlyContinue))
$text = Fetch $site
Check 'kaldırınca site açılıyor' (Works $text) $text

if ($failed) { throw "$failed denetim başarısız" }
