#!/usr/bin/env bash
# Runs inside the click-trading-linux image (scripts/linux/Dockerfile), started by
# scripts/build-linux.sh or scripts/build-linux.ps1 with the source in /work: installs the
# workspace, builds the Linux bundles of both apps and copies them, under their release names,
# to /out. The Cargo registry, the target folder, the pnpm store and Tauri's tool cache are Docker
# volumes, so repeated builds are incremental.
set -euo pipefail
cd /work

# Parallel compiler jobs. Cargo's default (one per CPU) gets rustc killed for lack of memory in a
# small Docker VM: a Rust release build needs roughly 1 to 1.5 GB per job, and Docker Desktop VMs
# often have 2 GB. build-linux.sh and build-linux.ps1 pass a value sized to Docker's memory; 2 is
# the default when this script runs on its own. Set CARGO_BUILD_JOBS=1 if even that runs out.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"

version=$(node scripts/release.mjs version)
os=$(. /etc/os-release && echo "$PRETTY_NAME")
echo "==> Click Trading and Click Widget $version for Linux"
echo "    $os, $(rustc --version), node $(node --version), pnpm $(pnpm --version), $CARGO_BUILD_JOBS cargo job(s)"

echo
echo "==> pnpm install"
pnpm install --frozen-lockfile --store-dir /pnpm-store

# Collect each app right after its build: both share the target folder, and Tauri's AppImage
# bundler empties bundle/appimage before it starts. The AppImage step downloads its tools and
# runtime from GitHub, which can fail now and then, so a failed build gets one verbose retry
# (cargo has nothing left to compile by then).
for app in widget trading; do
  echo
  echo "==> tauri build (@click/$app)"
  if ! pnpm --filter "@click/$app" tauri build; then
    echo "==> tauri build (@click/$app) failed; retrying once with --verbose"
    pnpm --filter "@click/$app" tauri build --verbose
  fi
  node scripts/release.mjs collect linux --app "$app" --out /out
done
