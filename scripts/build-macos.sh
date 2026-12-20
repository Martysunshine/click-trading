#!/usr/bin/env bash
# Builds the macOS installers of Click Trading and Click Widget: one universal .dmg per app
# (Apple Silicon and Intel in one file), ad-hoc signed, copied to release/<version>/macos/ under
# their release names. Run it on a Mac:
#
#   scripts/build-macos.sh        or: pnpm release:macos
#
# Needs the Xcode Command Line Tools, rustup, Node.js 22 and pnpm. The Release workflow
# (.github/workflows/release.yml) runs this same script on a GitHub-hosted Mac.
set -euo pipefail

die() {
  printf 'build-macos: %s\n' "$*" >&2
  exit 1
}

step() {
  printf '\n==> %s\n' "$*"
}

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo"

[ "$(uname -s)" = Darwin ] || die "this script runs on macOS only."
xcode-select -p >/dev/null 2>&1 \
  || die "the Xcode Command Line Tools are missing: run 'xcode-select --install', then try again."
for tool in node pnpm rustup; do
  command -v "$tool" >/dev/null 2>&1 || die "$tool is not installed (see docs/release.md)."
done

version=$(node scripts/release.mjs version) || exit 1
toolchain=$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' rust-toolchain.toml)
[ -n "$toolchain" ] || die "rust-toolchain.toml names no channel."

step "Click Trading and Click Widget $version for macOS (universal, Rust $toolchain)"
rustup toolchain install "$toolchain" --profile minimal --component rustfmt,clippy
rustup target add --toolchain "$toolchain" aarch64-apple-darwin x86_64-apple-darwin

step "pnpm install"
pnpm install --frozen-lockfile

bundle="${CARGO_TARGET_DIR:-target}/universal-apple-darwin/release/bundle/macos"

# Checks one app bundle: signature, hardened runtime, both architectures; for Click Widget also the
# menu-bar-only flag and what it needs to drive Terminal through osascript (Apple Events).
check_app() {
  local app="$bundle/$1.app" executable signature archs
  [ -d "$app" ] || die "$app was not built."
  executable=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")
  codesign --verify --deep --strict "$app" || die "$1.app: the code signature does not verify."
  signature=$(codesign --display --verbose=2 "$app" 2>&1)
  printf '%s\n' "$signature" | grep -q '^Signature=adhoc' \
    || die "$1.app is not ad-hoc signed (bundle > macOS > signingIdentity)."
  printf '%s\n' "$signature" | grep -q 'flags=.*runtime' \
    || die "$1.app lacks the hardened runtime (bundle > macOS > hardenedRuntime)."
  archs=$(lipo -archs "$app/Contents/MacOS/$executable")
  case "$archs" in
    *x86_64*arm64* | *arm64*x86_64*) ;;
    *) die "$1.app is not universal (architectures: $archs)." ;;
  esac
  printf '%s.app: ad-hoc signed, hardened runtime, %s\n' "$1" "$archs"

  if [ "$1" = "Click Widget" ]; then
    [ "$(/usr/libexec/PlistBuddy -c 'Print :LSUIElement' "$app/Contents/Info.plist" 2>/dev/null)" = true ] \
      || die "Click Widget.app has no LSUIElement (apps/widget/src-tauri/Info.plist), so it would show in the Dock."
    /usr/libexec/PlistBuddy -c 'Print :NSAppleEventsUsageDescription' "$app/Contents/Info.plist" >/dev/null 2>&1 \
      || die "Click Widget.app has no NSAppleEventsUsageDescription (apps/widget/src-tauri/Info.plist)."
    codesign --display --entitlements - "$app" 2>&1 | grep -q 'com.apple.security.automation.apple-events' \
      || die "Click Widget.app lacks the Apple Events entitlement (apps/widget/src-tauri/macos/entitlements.plist)."
    echo "Click Widget.app: LSUIElement, Apple Events usage text and entitlement present"
  fi
}

# Build, check and collect one app at a time: both share the target folder, and Tauri's DMG
# bundler empties bundle/dmg before it starts.
for app in widget trading; do
  step "tauri build (@click/$app, universal-apple-darwin)"
  pnpm --filter "@click/$app" tauri build --target universal-apple-darwin
  product=$(node -p "require('./apps/$app/src-tauri/tauri.conf.json').productName")
  check_app "$product"
  node scripts/release.mjs collect macos --app "$app"
done

step "Done: release/$version/macos"
ls -l "release/$version/macos"
