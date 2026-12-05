# Reuse the ReRAC port's pinned Rust toolchain and Fedora Mesa environment.
ARG RUST_IMAGE=docker.io/library/rust:1-bookworm@sha256:5f29c3b4cb8ad8c6f10df979595582dd67dd146ffebc70718e24ff2e5b4a194d
FROM ${RUST_IMAGE} AS rust
RUN rustup component add clippy rustfmt

FROM registry.fedoraproject.org/fedora:43
RUN dnf install -y \
        gcc gcc-c++ make pkgconf-pkg-config git ca-certificates \
        alsa-lib-devel systemd-devel \
        libX11-devel libXcursor-devel libXi-devel libXrandr-devel \
        libxkbcommon-devel libxkbcommon-x11 wayland-devel \
        mesa-libEGL-devel mesa-libGL-devel mesa-dri-drivers mesa-vulkan-drivers \
        vulkan-loader vulkan-tools glx-utils weston \
        python3 python3-pillow gdb procps-ng strace zstd \
    && dnf clean all
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo/bin /usr/local/cargo/bin
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/home/dev/.cargo \
    PATH=/usr/local/cargo/bin:${PATH}
RUN useradd --create-home --uid 1000 dev \
    && mkdir -p /home/dev/.cargo /workspace/rerac2 \
    && chown -R dev:dev /home/dev /workspace/rerac2
USER dev
WORKDIR /workspace/rerac2
