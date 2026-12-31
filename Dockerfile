# syntax=docker/dockerfile:1
# 直接复用 cangling-base 构建的 Ubuntu 26.04 LTS + GDAL 3.13.4 统一空间底座镜像（免去重复编译 GDAL，Builder 与 Runtime 保持 100% 同源 GLIBC 与 libgdal ABI）
# 支持多平台 (linux/amd64, linux/arm64) 无密构建：
#   docker buildx build --platform linux/amd64,linux/arm64 \
#     --build-arg GDAL_BASE_IMAGE=docker.io/mapway/gdal-base:v4.2.37 \
#     -t harbor.cangling.cn:22002/cangling/cangling-catalog:latest --push .

ARG GDAL_BASE_IMAGE=docker.io/mapway/gdal-base:v4.2.37
FROM ${GDAL_BASE_IMAGE} AS builder

ARG RUST_TOOLCHAIN=stable
ENV DEBIAN_FRONTEND=noninteractive

RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential clang curl git libclang-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH \
    PKG_CONFIG_PATH=/usr/local/lib/pkgconfig

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "${RUST_TOOLCHAIN}" \
    && rustc --version && cargo --version

# cangling-gdal / cangling-auth 均为 GitHub 公开仓库，统一改写为 HTTPS 拉取以兼容多平台 CI 无密构建
RUN git config --global url."https://github.com/".insteadOf "ssh://git@github.com/"

WORKDIR /src
COPY .cargo ./.cargo
COPY Cargo.toml Cargo.lock VERSION ./
COPY migrations ./migrations
COPY crates ./crates

ARG GIT_COMMIT_SHA=""
ENV GIT_COMMIT_SHA=${GIT_COMMIT_SHA}

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p catalog-server \
    && cp /src/target/release/cangling-catalog /usr/local/bin/cangling-catalog

FROM ${GDAL_BASE_IMAGE} AS runtime
ARG APP_VERSION=0.0.0
ARG GIT_COMMIT_SHA=""
LABEL org.opencontainers.image.title="cangling-catalog" \
      org.opencontainers.image.version="${APP_VERSION}" \
      org.opencontainers.image.revision="${GIT_COMMIT_SHA}"

RUN useradd --system --uid 10001 --home-dir /app --create-home app \
    && mkdir -p /app/data /app/data/ai-shared /data/ingest /cangling-base-data \
    && chown -R app:app /app /data/ingest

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
