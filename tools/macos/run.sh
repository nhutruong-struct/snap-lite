#!/bin/sh
# Builds SnapLite, puts rust/target/SnapLite.app together, signs it and opens it. macOS gives permissions to a signed app only, and
# to whoever started it: so never `cargo run`, and never the program inside the app.
#
#   tools/macos/run.sh [--debug] [--no-open] [what to hand on to `open`, such as --env SNAPLITE_TRACE=/tmp/snaplite.txt]
#
# SNAPLITE_SIGN names another certificate than the first "Apple Development".
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
rust=$here/../../rust
profile=release
open=yes
while [ $# -gt 0 ]; do
    case $1 in
        --debug) profile=dev ;;
        --no-open) open=no ;;
        *) break ;;
    esac
    shift
done

cd "$rust"
export MACOSX_DEPLOYMENT_TARGET=15.0
cargo build --locked -p snaplite --profile "$profile"
[ "$profile" = dev ] && built=debug || built=release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
app=$(pwd -P)/target/SnapLite.app

# Only the copy that runs from here, asked to close as the system does it.
if pkill -TERM -f "^$app/Contents/MacOS/SnapLite"; then sleep 1; fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$built/snaplite" "$app/Contents/MacOS/SnapLite"
cp "$here/SnapLite.icns" "$app/Contents/Resources/"
sed "s/@VERSION@/$version/" "$here/Info.plist" > "$app/Contents/Info.plist"
codesign --force --options runtime --entitlements "$here/SnapLite.entitlements" --sign "${SNAPLITE_SIGN:-Apple Development}" "$app"
if [ "$open" = yes ]; then open "$@" "$app"; else echo "$app"; fi
