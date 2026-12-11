# Cross-build image: Linux host -> macOS .app + .dmg for a Rune app.
# Base ships zig and cargo-zigbuild, plus a macOS 11.3 SDK that is too old for Rune
# (rune-media links CVBufferCopyAttachment, macOS 12+), so the 27.2 SDK replaces it below.
FROM ghcr.io/rust-cross/cargo-zigbuild:latest

# Rune pins this toolchain in its rust-toolchain.toml.
RUN rustup toolchain install 1.99.1 --profile minimal \
      -t aarch64-apple-darwin -t x86_64-apple-darwin \
 && rustup default 1.99.1

RUN apt-get update && apt-get install -y --no-install-recommends \
      cmake make g++ zlib1g-dev libbz2-dev liblzma-dev xorriso 7zip zip \
      libxkbcommon0 libwayland-client0 ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*

# dmg (libdmg-hfsplus): wrap the xorriso-built HFS+ image as a compressed UDIF .dmg.
RUN git clone --depth 1 https://github.com/mozilla/libdmg-hfsplus /tmp/ldh \
 && cmake -S /tmp/ldh -B /tmp/ldh/build -DCMAKE_BUILD_TYPE=Release \
 && cmake --build /tmp/ldh/build -j"$(nproc)" \
 && install -m755 /tmp/ldh/build/dmg/dmg /tmp/ldh/build/hfs/hfsplus /usr/local/bin/ \
 && rm -rf /tmp/ldh

# rcodesign: ad-hoc sign the bundle off-Mac.
RUN curl -fsSL -o /tmp/rc.tgz https://github.com/indygreg/apple-platform-rs/releases/download/apple-codesign/0.29.0/apple-codesign-0.29.0-x86_64-unknown-linux-musl.tar.gz \
 && curl -fsSL https://github.com/indygreg/apple-platform-rs/releases/download/apple-codesign/0.29.0/apple-codesign-0.29.0-x86_64-unknown-linux-musl.tar.gz.sha256 | awk '{print $1"  /tmp/rc.tgz"}' | sha256sum -c - \
 && tar -xzf /tmp/rc.tgz -C /tmp && install -m755 /tmp/apple-codesign-*/rcodesign /usr/local/bin/ \
 && rm -rf /tmp/rc.tgz /tmp/apple-codesign-*

# Software Vulkan (lavapipe) so headless `--snap` renders work in the container.
RUN apt-get update && apt-get install -y --no-install-recommends mesa-vulkan-drivers libvulkan1 \
 && rm -rf /var/lib/apt/lists/*

# macOS 27.2 SDK (framework stubs to link against), from Apple's own software-update CDN: the SDK
# package of Command Line Tools for Xcode 27.2. The deployment target stays 13.0. The checksum is of
# a copy whose Apple signature was verified; Apple may retire this URL when newer tools ship.
COPY pkgpayload.py /usr/local/lib/pkgpayload.py
RUN apt-get update && apt-get install -y --no-install-recommends cpio && rm -rf /var/lib/apt/lists/* \
 && curl -fsSL -o /tmp/sdk.pkg https://swcdn.apple.com/content/downloads/53/49/142-50405-A_WOBLDDXP4W/wk3d2yw94ir1jieuddcu9b9tffxrb09bq8/CLTools_macOSNMOS_SDK.pkg \
 && echo "1eb5196e069ad6e0abde1d750d967b7ea58f5b97f179dbf07aee2d00ca6c813e  /tmp/sdk.pkg" | sha256sum -c - \
 && mkdir /tmp/sdk && cd /tmp/sdk \
 && python3 -I /usr/local/lib/pkgpayload.py /tmp/sdk.pkg | cpio -id --no-absolute-filenames --quiet \
 && mv /tmp/sdk/Library/Developer/CommandLineTools/SDKs/MacOSX27.2.sdk /opt/ \
 && test -f /opt/MacOSX27.2.sdk/SDKSettings.json && rm -rf /tmp/sdk /tmp/sdk.pkg
ENV SDKROOT=/opt/MacOSX27.2.sdk

# Lints: `./dev cargo clippy` (the minimal toolchain profile above leaves clippy out).
RUN rustup component add clippy --toolchain 1.99.1
