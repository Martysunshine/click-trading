# Build environment for the Linux packages of Click Trading and Click Widget (.deb, .rpm, .AppImage).
#
# Ubuntu 22.04 on purpose: binaries built against its glibc (2.35) also run on newer
# distributions, which is what an AppImage or .deb release needs. Used by scripts/build-linux.sh
# and scripts/build-linux.ps1 (which run scripts/linux/build-in-container.sh in it); the source is
# copied in at build time, so this image holds toolchains only. The Release workflow installs the
# same apt packages on its ubuntu-22.04 runner: keep the two lists in step.

# Node.js comes from the official image (same binaries as nodejs.org), copied in below.
FROM node:22.15.0-bookworm-slim AS node

FROM ubuntu:22.04

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:/usr/local/bin:/usr/bin:/bin \
    # linuxdeploy (used for the AppImage) is itself an AppImage; containers have no FUSE.
    APPIMAGE_EXTRACT_AND_RUN=1

# Tauri 2 prerequisites for Ubuntu 22.04, plus libudev (hidapi) and libdbus (Secret Service
# keyring), and Xvfb for headless smoke tests.
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        build-essential ca-certificates curl file pkg-config wget xz-utils \
        libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
        libudev-dev libdbus-1-dev \
        xvfb xauth dbus-x11 \
    && rm -rf /var/lib/apt/lists/*

# Rust, the version pinned in rust-toolchain.toml: rustup-init straight from static.rust-lang.org,
# checksum-verified.
ARG RUST_VERSION=1.99.1
RUN cd /tmp \
    && base=https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu \
    && curl -fsSLO "$base/rustup-init" \
    && echo "$(curl -fsSL "$base/rustup-init.sha256" | cut -d' ' -f1)  rustup-init" | sha256sum -c - \
    && chmod +x rustup-init \
    && ./rustup-init -y --no-modify-path --profile minimal \
        --default-toolchain ${RUST_VERSION} --component rustfmt,clippy \
    && rm rustup-init \
    && rustc --version && cargo --version

# Node.js and npm from the official image, then pnpm, the versions the repo pins.
ARG PNPM_VERSION=11.1.0
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
    && npm install -g pnpm@${PNPM_VERSION} \
    && node --version && pnpm --version

WORKDIR /work
