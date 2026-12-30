#!/bin/sh
# Derlenmiş programdan Gedik.app paketini üretir: bundle.sh <program> <hedef klasör>
# Ayarlar penceresi (gedik-settings) programla aynı klasörde olmalıdır.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
app="$2/Gedik.app"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -1)"
icons="$(mktemp -d)/gedik.iconset"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
for size in 16 32 128 256 512; do
	sips -z $size $size "$here/gedik.png" --out "$icons/icon_${size}x${size}.png" >/dev/null
	sips -z $((size * 2)) $((size * 2)) "$here/gedik.png" --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/gedik.icns"
sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
cp "$1" "$app/Contents/MacOS/gedik"
cp "$(dirname "$1")/gedik-settings" "$app/Contents/MacOS/gedik-settings"
cp "$here/launch" "$app/Contents/MacOS/launch"
codesign --force --deep --sign - "$app"
ditto -c -k --keepParent "$app" "$2/Gedik.zip"
