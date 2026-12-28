# WinDivert'in resmî paketini indirir, özetini doğrular ve x64 dosyalarını verilen klasöre koyar.
param([Parameter(Mandatory)] [string] $Destination)
$ErrorActionPreference = 'Stop'
$url = 'https://github.com/basil00/WinDivert/releases/download/v2.2.2/WinDivert-2.2.2-A.zip'
$expected = '63CB41763BB4B20F600B6DE04E991A9C2BE73279E317D4D82F237B150C5F3F15'
$archive = Join-Path ([IO.Path]::GetTempPath()) 'windivert.zip'
Invoke-WebRequest $url -OutFile $archive
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $expected) { throw 'WinDivert özeti uyuşmuyor' }
$unpacked = Join-Path ([IO.Path]::GetTempPath()) 'windivert'
Expand-Archive $archive $unpacked -Force
New-Item -ItemType Directory -Force $Destination | Out-Null
$root = Join-Path $unpacked 'WinDivert-2.2.2-A'
Copy-Item (Join-Path $root 'x64/WinDivert.*'), (Join-Path $root 'x64/WinDivert64.sys') $Destination
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $Destination 'WinDivert-LICENSE.txt')
