#!/bin/sh
# Builds Office.app in target/release/bundle; with --install, copies it to /Applications and
# registers its document types with Launch Services.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
desktop="$root/apps/desktop"
id=me.you-find.office
app="$root/target/release/bundle/Office.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$desktop/Cargo.toml" | head -n 1)

cargo build --manifest-path "$root/Cargo.toml" -p my-office --release

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/my-office" "$app/Contents/MacOS/my-office"
sed "s/@VERSION@/$version/g" "$desktop/bundle/Info.plist" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

iconset=$(mktemp -d)/AppIcon.iconset
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
	sips -z $size $size "$desktop/bundle/icon.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
	double=$((size * 2))
	sips -z $double $double "$desktop/bundle/icon.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$iconset")"

# Ad-hoc signature: enough to run locally, not notarized.
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
echo "Built $app ($version)"

if [ "${1:-}" = "--install" ]; then
	target=/Applications/Office.app
	if [ -e "$target" ]; then
		existing=$(defaults read "$target/Contents/Info" CFBundleIdentifier 2>/dev/null || true)
		if [ "$existing" != "$id" ]; then
			echo "$target belongs to $existing, not $id; leaving it alone." >&2
			exit 1
		fi
		rm -rf "$target"
	fi
	ditto "$app" "$target"
	/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$target"
	echo "Installed $target"
fi
