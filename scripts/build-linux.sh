#!/usr/bin/env bash
# Builds the Linux packages of Click Trading and Click Widget (.deb, .rpm and .AppImage, x86_64)
# in Docker and copies them to release/<version>/linux/ under their release names.
#
#   scripts/build-linux.sh        or: pnpm release:linux
#
# The image comes from scripts/linux/Dockerfile (Ubuntu 22.04, so the binaries run on glibc 2.35
# and newer). The working tree is copied into a fresh container without target, node_modules,
# dist, release and .git, so uncommitted changes are included. Cargo, pnpm and Tauri caches live in
# named Docker volumes, which makes later builds incremental. Needs Docker and Node.js; works on
# Linux, macOS and Windows (Git Bash). scripts/build-linux.ps1 does the same from PowerShell.
#
# Environment:
#   CT_DOCKER_IMAGE          image tag (default: click-trading-linux:22.04)
#   CT_DOCKER_VOLUME_PREFIX  prefix of the cache volumes (default: click-trading)
#   CARGO_BUILD_JOBS         parallel compiler jobs (default: what Docker's memory allows)
set -euo pipefail

die() {
  printf 'build-linux: %s\n' "$*" >&2
  exit 1
}

step() {
  printf '\n==> %s\n' "$*"
}

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo"

image=${CT_DOCKER_IMAGE:-click-trading-linux:22.04}
prefix=${CT_DOCKER_VOLUME_PREFIX:-click-trading}

# docker.exe on Windows needs Windows paths and must get "container:/path" arguments untouched.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    export MSYS_NO_PATHCONV=1 MSYS2_ARG_CONV_EXCL='*'
    host_path() { cygpath -m "$1"; }
    ;;
  *)
    host_path() { printf '%s\n' "$1"; }
    ;;
esac

command -v docker >/dev/null 2>&1 || die "Docker is not installed (https://docs.docker.com/get-docker/)."
docker info >/dev/null 2>&1 || die "Docker is not running. Start Docker Desktop or the Docker service and try again."
command -v node >/dev/null 2>&1 || die "Node.js is not installed; it reads the release version (https://nodejs.org/)."
command -v tar >/dev/null 2>&1 || die "tar is not installed."

version=$(node scripts/release.mjs version) || exit 1
out="$repo/release/$version/linux"

# A Rust release build needs roughly 1 to 1.5 GB of memory per parallel compiler job, and Docker's
# VM is often much smaller than the machine (Docker Desktop settings, .wslconfig on Windows). With
# cargo's default of one job per CPU, rustc gets killed for lack of memory, so the job count
# follows Docker's memory: 2 for a VM of about 2 GB, one more per 1.5 GB above that.
memory=$(docker info --format '{{.MemTotal}}')
cpus=$(docker info --format '{{.NCPU}}')
if [ -n "${CARGO_BUILD_JOBS:-}" ]; then
  jobs=$CARGO_BUILD_JOBS
elif [ "$memory" -lt 1610612736 ]; then
  jobs=1
else
  jobs=$((memory / 1610612736))
  [ "$jobs" -ge 2 ] || jobs=2
  [ "$jobs" -le "$cpus" ] || jobs=$cpus
fi

step "Click Trading and Click Widget $version for Linux (image $image)"
printf 'Docker: %s MB memory, %s CPUs; building with %s parallel job(s) (CARGO_BUILD_JOBS overrides).\n' \
  "$((memory / 1048576))" "$cpus" "$jobs"
docker build --platform linux/amd64 -t "$image" -f scripts/linux/Dockerfile scripts/linux

work=$(mktemp -d "${TMPDIR:-/tmp}/ct-linux.XXXXXX")
container="ct-linux-build-$$"
cleanup() {
  docker rm -f "$container" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

step "Copying the source into the build container"
# Written through stdout: GNU tar would read a "C:/..." archive path as host "C".
tar -c -f - --exclude=./.git --exclude=./release --exclude=target --exclude=node_modules --exclude=dist . \
  >"$work/source.tar"
docker rm -f "$container" >/dev/null 2>&1 || true
docker create --platform linux/amd64 --name "$container" \
  -e CI=true -e CARGO_BUILD_JOBS="$jobs" \
  -v "$prefix-cargo-registry:/usr/local/cargo/registry" \
  -v "$prefix-cargo-git:/usr/local/cargo/git" \
  -v "$prefix-target:/work/target" \
  -v "$prefix-pnpm-store:/pnpm-store" \
  -v "$prefix-tauri-cache:/root/.cache/tauri" \
  "$image" \
  bash -c 'set -euo pipefail; tar -xf /tmp/source.tar -C /work; rm -f /tmp/source.tar; exec bash scripts/linux/build-in-container.sh' \
  >/dev/null
docker cp "$(host_path "$work/source.tar")" "$container:/tmp/source.tar"

step "Building (the first run compiles everything and takes a while; later runs reuse the caches)"
docker start --attach "$container" || die "the build failed inside the container; see the log above."

mkdir -p "$out"
docker cp "$container:/out/." "$(host_path "$out")"

step "Done: release/$version/linux"
ls -l "$out"
