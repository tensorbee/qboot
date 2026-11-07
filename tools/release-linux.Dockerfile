# Local Linux release builder; no image or artifact is published.
# Tauri dependencies: https://v2.tauri.app/start/prerequisites/
# Build on the oldest supported glibc: https://v2.tauri.app/distribute/appimage/
ARG UBUNTU_VERSION=22.04
FROM ubuntu:${UBUNTU_VERSION}
ARG NODE_VERSION=24.16.0
ARG RUST_VERSION=1.99.0
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates build-essential curl wget file git pkg-config libssl-dev \
    libwebkit2gtk-4.1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev \
    patchelf xz-utils python3 xvfb xauth dbus-x11 \
    && rm -rf /var/lib/apt/lists/*
RUN set -eu; case "$(dpkg --print-architecture)" in arm64) arch=arm64 ;; amd64) arch=x64 ;; *) exit 1 ;; esac; \
    curl --fail --location "https://nodejs.org/dist/v${NODE_VERSION}/node-v${NODE_VERSION}-linux-${arch}.tar.xz" -o /tmp/node.tar.xz; \
    curl --fail --location "https://nodejs.org/dist/v${NODE_VERSION}/SHASUMS256.txt" -o /tmp/node-sha; \
    sum=$(awk -v filename="node-v${NODE_VERSION}-linux-${arch}.tar.xz" '$2 == filename {print $1}' /tmp/node-sha); \
    test -n "$sum"; echo "$sum  /tmp/node.tar.xz" | sha256sum --check; \
    tar -xJf /tmp/node.tar.xz -C /usr/local --strip-components=1; \
    rm /tmp/node.tar.xz /tmp/node-sha; npm install --global pnpm@11.8.0
RUN curl --proto '=https' --tlsv1.2 --fail --location https://sh.rustup.rs -o /tmp/rustup.sh \
    && sh /tmp/rustup.sh -y --profile minimal --default-toolchain "${RUST_VERSION}" \
    && /root/.cargo/bin/rustup component add clippy rustfmt \
    && rm /tmp/rustup.sh
ENV PATH="/root/.cargo/bin:${PATH}"
ENV APPIMAGE_EXTRACT_AND_RUN=1
WORKDIR /work
COPY Cargo.toml Cargo.lock clippy.toml package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY .cargo .cargo
COPY crates crates
COPY app app
COPY assets assets
COPY spec spec
COPY xtask xtask
COPY tools tools
RUN pnpm install --frozen-lockfile
RUN cargo xtask extractor
RUN cargo test --locked --workspace
RUN pnpm tauri build --bundles appimage,deb --no-sign
RUN worker_target=$(rustc -vV | sed -n 's/^host: //p') && python3 tools/smoke_embedded_extractor.py \
    --app target/release/qboot-app --payload-dir "crates/qboot-app/.extract-worker/${worker_target}/release" \
    --output /tmp/extractor-smoke.json
# Launch the actual native binary in WebKitGTK, without a model connection.
# Timeout ends this isolated smoke-test process, never an existing user app.
RUN useradd --create-home --shell /bin/bash qboot-smoke
RUN set +e; runuser -l qboot-smoke -c 'dbus-run-session -- xvfb-run -a timeout 12s /work/target/release/qboot-app' > /tmp/native-smoke.log 2>&1; \
    status=$?; cat /home/qboot-smoke/.config/qboot/log/*.log >> /tmp/native-smoke.log; \
    cat /tmp/native-smoke.log; test "$status" -eq 124 && grep -q 'first frame' /tmp/native-smoke.log && ! grep -q 'panicked' /tmp/native-smoke.log
RUN mkdir /output && cp target/release/bundle/appimage/*.AppImage target/release/bundle/deb/*.deb /output/ \
    && cp /tmp/native-smoke.log /tmp/extractor-smoke.json /output/ && cd /output && sha256sum *.AppImage *.deb > SHA256SUMS
