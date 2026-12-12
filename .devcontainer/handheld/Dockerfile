# ReRAC2 AArch64 release build. Firmware libraries stay on the handheld.
FROM docker.io/library/rust:1-bookworm@sha256:5f29c3b4cb8ad8c6f10df979595582dd67dd146ffebc70718e24ff2e5b4a194d
ARG DEBIAN_SNAPSHOT=20261016T000000Z
RUN sed -i \
        -e "s|http://deb.debian.org/debian$|https://snapshot.debian.org/archive/debian/${DEBIAN_SNAPSHOT}|" \
        -e "s|http://deb.debian.org/debian-security$|https://snapshot.debian.org/archive/debian-security/${DEBIAN_SNAPSHOT}|" \
        /etc/apt/sources.list.d/debian.sources \
    && printf 'Acquire::Check-Valid-Until "false";\n' > /etc/apt/apt.conf.d/99snapshot \
    && dpkg --add-architecture arm64 \
    && apt-get update \
    && apt-get install -y --no-install-recommends \
        git python3 pkg-config gcc-aarch64-linux-gnu g++-aarch64-linux-gnu binutils-aarch64-linux-gnu \
    && mkdir -p /opt/handheld/sysroot /opt/handheld/debs \
    && apt-get install -y --download-only -o Dir::Cache::archives=/opt/handheld/debs \
        libc6-dev:arm64 libstdc++-12-dev:arm64 libasound2-dev:arm64 libudev-dev:arm64 \
        libx11-dev:arm64 libxcursor-dev:arm64 libxi-dev:arm64 libxrandr-dev:arm64 \
        libxkbcommon-dev:arm64 libwayland-dev:arm64 libegl1-mesa-dev:arm64 libgles2-mesa-dev:arm64 \
    && apt-get install -y --download-only --reinstall -o Dir::Cache::archives=/opt/handheld/debs x11proto-dev=2022.1-1 \
    && for package in /opt/handheld/debs/*.deb; do \
        case "$(dpkg-deb --field "$package" Architecture)" in \
            arm64|all) dpkg-deb --extract "$package" /opt/handheld/sysroot ;; \
        esac; \
    done \
    && dpkg-query -W > /opt/handheld/build-packages.tsv \
    && sha256sum /opt/handheld/debs/*.deb > /opt/handheld/sysroot-packages.sha256 \
    && rm -rf /opt/handheld/debs /var/lib/apt/lists/*
RUN rustup target add aarch64-unknown-linux-gnu
COPY --chmod=755 cross-tool.sh /usr/local/bin/handheld-linker
RUN ln -s handheld-linker /usr/local/bin/handheld-pkg-config \
    && ln -s handheld-linker /usr/local/bin/handheld-cxx
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=/usr/local/bin/handheld-linker \
    CC_aarch64_unknown_linux_gnu=/usr/local/bin/handheld-linker \
    CXX_aarch64_unknown_linux_gnu=/usr/local/bin/handheld-cxx \
    AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar \
    PKG_CONFIG_aarch64_unknown_linux_gnu=/usr/local/bin/handheld-pkg-config
WORKDIR /workspace/rerac2
