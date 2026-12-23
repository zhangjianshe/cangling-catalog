# syntax=docker/dockerfile:1
# 直接复用 cangling-base 构建的 Ubuntu 26.04 LTS + GDAL 3.13.4 统一空间底座镜像（免去重复编译 GDAL，Builder 与 Runtime 保持 100% 同源 GLIBC 2.43 与 libgdal.so.39 ABI）
# 构建命令（需挂载 GitHub SSH Agent 以拉取组内 cangling-gdal 依赖）:
#   DOCKER_BUILDKIT=1 docker build --ssh default -t harbor.cangling.cn:22002/cangling/cangling-catalog:latest .

ARG GDAL_BASE_IMAGE=harbor.cangling.cn:22002/cangling/gdal-base:v4.2.37
FROM ${GDAL_BASE_IMAGE} AS builder

ARG RUST_TOOLCHAIN=stable
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential clang curl git libclang-dev openssh-client pkg-config \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH \
    PKG_CONFIG_PATH=/usr/local/lib/pkgconfig

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "${RUST_TOOLCHAIN}" \
    && rustc --version && cargo --version

RUN mkdir -p -m 0700 /root/.ssh \
    && ssh-keyscan github.com >> /root/.ssh/known_hosts

WORKDIR /src
COPY .cargo ./.cargo
COPY Cargo.toml Cargo.lock VERSION ./
COPY migrations ./migrations
COPY crates ./crates

RUN --mount=type=ssh \
    --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p catalog-server \
    && cp /src/target/release/cangling-catalog /usr/local/bin/cangling-catalog

FROM ${GDAL_BASE_IMAGE} AS runtime
RUN useradd --system --uid 10001 --home-dir /app --create-home app \
    && mkdir -p /app/data \
    && chown -R app:app /app

COPY --from=builder /usr/local/bin/cangling-catalog /usr/local/bin/cangling-catalog

ENV CATALOG_LISTEN_ADDR=0.0.0.0:7605 \
    CATALOG_DATA_DIR=/app/data

USER app
WORKDIR /app
VOLUME ["/app/data"]
EXPOSE 7605

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
  CMD ["cangling-catalog", "healthcheck"]

ENTRYPOINT ["cangling-catalog"]
CMD []
