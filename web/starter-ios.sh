#!/bin/sh
# Run the component preview in a fresh iPhone Simulator. No physical or existing device is accepted.
set -eu
port=${1:-5194}
case "$port" in ''|*[!0-9]*) echo 'Expected a loopback port' >&2; exit 2;; esac
[ "$#" -le 1 ] && [ "$port" -gt 0 ] && [ "$port" -le 65535 ] || exit 2
url="http://127.0.0.1:$port/zh/developers"
curl -fsS --max-time 8 --noproxy '*' "$url" -o /dev/null

src=$(cd "$(dirname "$0")/mobile-ios" && pwd)
out=$(mktemp -d "${TMPDIR:-/tmp}/starter-ios.XXXXXX")
printf 'Safari evidence: %s\n' "$out"
device=
cleanup() {
  if [ -n "$device" ]; then
    xcrun simctl shutdown "$device" >/dev/null 2>&1 || :
    xcrun simctl delete "$device" || echo "Could not delete simulator $device" >&2
  fi
  [ ! -d "$out/Derived" ] || rm -r "$out/Derived"
}
trap cleanup EXIT
trap 'exit 130' HUP INT TERM

# Xcode writes workspace metadata next to its project. Keep the checkout clean.
mkdir "$out/Safari.xcodeproj"
cp "$src/Safari.xcodeproj/project.pbxproj" "$out/Safari.xcodeproj/"
cp "$src/StarterTests.swift" "$out/"
cd "$out"
device=$(xcrun simctl create "Starter Safari $$" com.apple.CoreSimulator.SimDeviceType.iPhone-16e)
xcrun simctl bootstatus "$device" -b >boot.log 2>&1 || { tail -20 boot.log >&2; exit 1; }
xcrun simctl openurl "$device" "$url"
status=0
xcodebuild test -project Safari.xcodeproj -scheme SafariTests \
  -destination "platform=iOS Simulator,id=$device" -parallel-testing-enabled NO \
  -derivedDataPath ./Derived -only-testing:SafariTests/StarterTests/testStarter \
  -resultBundlePath starter.xcresult >xcode.log 2>&1 || status=$?
tail -18 xcode.log

# Keep screenshots on a failed assertion too. Xcode exports attachments under UUIDs.
if [ -d starter.xcresult ]; then
  xcrun xcresulttool export attachments --path starter.xcresult --output-path attachments >export.log
  index=0
  while file=$(plutil -extract "0.attachments.$index.exportedFileName" raw -o - attachments/manifest.json 2>/dev/null); do
    name=$(plutil -extract "0.attachments.$index.suggestedHumanReadableName" raw -o - attachments/manifest.json)
    case "$name" in 0[1-7]-*.png) cp "attachments/$file" "${name%%_*}.png";; esac
    index=$((index + 1))
  done
fi
[ "$status" -eq 0 ] || exit "$status"
for step in 01-zh 02-en 03-landscape 04-keyboard 05-submitted 06-submitted-landscape 07-reset; do
  [ -s "$step.png" ] || { echo "Missing Safari evidence: $step" >&2; exit 1; }
done
