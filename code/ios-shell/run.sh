#!/bin/bash
# Build the Rust library, generate the Xcode project, then build and start the app in the iPad simulator:
#
#   code/ios-shell/run.sh                                   # on the iPad Pro 13-inch (M5)
#   DEVICE="iPad Air 11-inch (M3)" code/ios-shell/run.sh    # another simulator (xcrun simctl list devices shows their names)
set -e
# Homebrew's folder, in case this Terminal doesn't have it on PATH yet
[ -d /opt/homebrew/bin ] && export PATH="/opt/homebrew/bin:$PATH"
if ! command -v xcodegen >/dev/null 2>&1; then
  echo "XcodeGen is missing: run  brew install xcodegen  (Homebrew: https://brew.sh), then run.sh again."
  exit 1
fi
DEVICE="${DEVICE:-iPad Pro 13-inch (M5)}"
# that simulator not installed on this Mac: take the first iPad one that is
if ! xcrun simctl list devices available | grep -qF "    $DEVICE ("; then
  DEVICE="$(xcrun simctl list devices available | grep -m1 -E "^ +iPad" | sed -E "s/^ +//; s/ \([0-9A-F-]{36}\).*//")"
  [ -n "$DEVICE" ] || { echo "No iPad simulator installed: Xcode > Settings > Components (or Platforms) > iOS."; exit 1; }
  echo "Using the simulator $DEVICE"
fi
cd "$(dirname "$0")"
./build-rust.sh
xcodegen generate
rm -rf build/derived/Build/Products   # no stale files (an old Resources/ folder) left in the app
xcodebuild -project CommanderPractice.xcodeproj -scheme CommanderPractice -configuration Debug \
  -destination "platform=iOS Simulator,name=$DEVICE" -derivedDataPath build/derived build
APP=build/derived/Build/Products/Debug-iphonesimulator/CommanderPractice.app
xcrun simctl boot "$DEVICE" 2>/dev/null || true
open -a Simulator
xcrun simctl install "$DEVICE" "$APP"
xcrun simctl launch "$DEVICE" com.josephlauigan.commander-ipad
