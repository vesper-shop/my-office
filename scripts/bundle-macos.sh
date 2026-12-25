#!/bin/sh
# Builds Office.app in target/release/bundle, with the four engine CLIs at the revisions the root
# Cargo.toml pins. With --install, copies it to /Applications, registers its document types and
# links the CLIs into ~/.local/bin.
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

clis="wordcraft gridcraft deckcraft pdfcraft"
for engine in $clis; do
	pin=$(grep "^$engine-engine = " "$root/Cargo.toml")
	git=$(echo "$pin" | sed 's/.*git = "\([^"]*\)".*/\1/')
	rev=$(echo "$pin" | sed 's/.*rev = "\([^"]*\)".*/\1/')
	cargo install --quiet --locked --force --git "$git" --rev "$rev" \
		--root "$root/target/engine-cli" --target-dir "$root/target/engine-cli/build" "$engine-cli"
	cp "$root/target/engine-cli/bin/$engine-cli" "$app/Contents/MacOS/$engine-cli"
done
sed "s/@VERSION@/$version/g" "$desktop/bundle/Info.plist" > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

work=$(mktemp -d)
iconset="$work/AppIcon.iconset"
mkdir -p "$iconset"
sips -s format png "$desktop/bundle/icon.svg" --out "$work/icon.png" >/dev/null
for size in 16 32 128 256 512; do
	sips -z $size $size "$work/icon.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
	double=$((size * 2))
	sips -z $double $double "$work/icon.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$work"

# Ad-hoc signature: enough to run locally, not notarized.
for engine in $clis; do
	codesign --force --sign - "$app/Contents/MacOS/$engine-cli"
done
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

	bin="$HOME/.local/bin"
	mkdir -p "$bin"
	for engine in $clis; do
		link="$bin/$engine-cli"
		if [ -e "$link" ] && [ ! -L "$link" ]; then
			echo "$link exists and is not a link; leaving it alone." >&2
			continue
		fi
		ln -sf "$target/Contents/MacOS/$engine-cli" "$link"
	done
	echo "Linked the engine CLIs into $bin"
fi
