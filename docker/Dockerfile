# Holosmith recipe for starlight.
# Tag = digest(Dockerfile bytes + base tag), not the files COPY'd below:
# touch this file in the same commit as any Cargo.lock/dependency change.
ARG HOLOSMITH_BASE_IMAGE
FROM ${HOLOSMITH_BASE_IMAGE}

# The base image ends as USER node; package/toolchain installs need root.
USER root

ARG RUST_VERSION=1.88.0
ARG ESP_TOOLCHAIN_VERSION=1.88.0.0
ARG ESPUP_VERSION=0.19.0
ARG ESPFLASH_VERSION=4.5.0

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
        build-essential \
        ca-certificates \
        curl \
        git \
        libssl-dev \
        libudev-dev \
        pkg-config \
        xz-utils \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo
ENV PATH=/usr/local/cargo/bin:${PATH}

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rustup-init.sh \
    && sh /tmp/rustup-init.sh -y --no-modify-path --profile minimal \
        --default-toolchain "${RUST_VERSION}" \
    && rm /tmp/rustup-init.sh \
    && rustc --version \
    && cargo --version

# esp-rs fork with Xtensa support; creates the `esp` toolchain.
RUN mkdir -p /opt/esp \
    && cargo +"${RUST_VERSION}" install espup --version "${ESPUP_VERSION}" --locked \
    && HOME=/opt/esp espup install --toolchain-version "${ESP_TOOLCHAIN_VERSION}" --targets esp32 \
    && rustup default "${RUST_VERSION}" \
    && if [ -f /opt/esp/export-esp.sh ] || [ -f /root/export-esp.sh ]; then \
         src=/opt/esp/export-esp.sh; \
         [ -f "$src" ] || src=/root/export-esp.sh; \
         sed -e 's#${HOME}#/opt/esp#g' -e 's#\$HOME#/opt/esp#g' -e 's#/root#/opt/esp#g' \
             "$src" > /usr/local/bin/export-esp.sh; \
         chmod 0755 /usr/local/bin/export-esp.sh; \
       fi \
    && chmod -R a+rX /opt/esp \
    && rustup toolchain list

# Flashing/monitoring CLI for the host-side serial workflow.
RUN cargo +"${RUST_VERSION}" install espflash --version "${ESPFLASH_VERSION}" --locked

# Resolve and vendor the workspace's Cargo dependencies inside the image.
# Also vendor the Rust sysroot crates (build-std=core) so the firmware can be
# built fully offline. Keep /opt/starlight-src/Cargo.lock accessible for the
# next session.
COPY . /opt/starlight-src
WORKDIR /opt/starlight-src
RUN cargo +esp vendor --versioned-dirs /usr/local/cargo-vendor \
        --sync /usr/local/rustup/toolchains/esp/lib/rustlib/src/rust/library/Cargo.toml \
        > /tmp/vendor-config.toml \
    && cat /tmp/vendor-config.toml > /usr/local/cargo/config.toml \
    && rm /tmp/vendor-config.toml \
    && chmod -R a+rwX /usr/local/cargo /usr/local/rustup \
    && chmod -R a+rX /usr/local/cargo-vendor /opt/starlight-src

ENV CARGO_NET_OFFLINE=true

# Restore the base image's non-root default; sessions still pass --user.
USER node
