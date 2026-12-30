#!/usr/bin/env bash
set -euo pipefail

# 切换到仓库根目录
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

VERSION_FILE="VERSION"
REMOTE="${REMOTE:-origin}"
BUMP_TYPE="patch"
CUSTOM_MSG=""

usage() {
  cat <<EOF
用法: ./release.sh [patch|minor|major] [-m "发布说明" | "发布说明"]

功能:
  每次执行自动递增版本号（默认递增修订号 patch），同步更新 VERSION 与 Cargo.toml，
  执行 Rust 编译与测试预检，提交当前变更、打 Git Tag 并推送到远端仓库。

参数:
  patch          递增修订版本号 x.y.Z (默认)
  minor          递增次版本号   x.Y.0
  major          递增主版本号   X.0.0
  -m, --message  附加自定义提交/发布说明
  -h, --help     显示帮助信息

示例:
  ./release.sh
  ./release.sh "初始化 Phase 1 工程骨架"
  ./release.sh minor -m "新增多源 Connector 采集模块"
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    patch|minor|major|--patch|--minor|--major)
      BUMP_TYPE="${1#--}"
      shift
      ;;
    -m|--message)
      if [[ $# -lt 2 ]]; then
        echo "错误: $1 需要提供说明内容" >&2
        exit 1
      fi
      CUSTOM_MSG="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      if [[ -z "$CUSTOM_MSG" ]]; then
        CUSTOM_MSG="$1"
      else
        CUSTOM_MSG="${CUSTOM_MSG} $1"
      fi
      shift
      ;;
  esac
done

# 校验 Git 环境与分支
if ! git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "错误: 当前目录不是有效的 Git 仓库" >&2
  exit 1
fi

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
if [[ "$BRANCH" == "HEAD" ]]; then
  echo "错误: 当前处于游离 HEAD 状态 (detached HEAD)，请先切换到具体分支后再发布" >&2
  exit 1
fi

if ! git remote get-url "$REMOTE" >/dev/null 2>&1; then
  echo "错误: 未找到远端仓库 '$REMOTE'" >&2
  exit 1
fi

# 读取当前版本号
if [[ -f "$VERSION_FILE" ]]; then
  CURRENT_VERSION="$(tr -d '[:space:]' < "$VERSION_FILE")"
  CURRENT_VERSION="${CURRENT_VERSION#v}"
elif [[ -f "Cargo.toml" ]]; then
  CURRENT_VERSION="$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"/\1/p' Cargo.toml | head -n 1)"
else
  CURRENT_VERSION="0.1.0"
fi

if [[ ! "$CURRENT_VERSION" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
  echo "错误: 当前版本号 '$CURRENT_VERSION' 不符合语义化版本格式 (MAJOR.MINOR.PATCH)" >&2
  exit 1
fi

MAJOR="${BASH_REMATCH[1]}"
MINOR="${BASH_REMATCH[2]}"
PATCH="${BASH_REMATCH[3]}"

case "$BUMP_TYPE" in
  major)
    MAJOR=$((MAJOR + 1))
    MINOR=0
    PATCH=0
    ;;
  minor)
    MINOR=$((MINOR + 1))
    PATCH=0
    ;;
  patch)
    PATCH=$((PATCH + 1))
    ;;
esac

NEW_VERSION="${MAJOR}.${MINOR}.${PATCH}"
TAG_NAME="v${NEW_VERSION}"

if git rev-parse "$TAG_NAME" >/dev/null 2>&1; then
  echo "错误: 本地已存在标签 '$TAG_NAME'，请检查 $VERSION_FILE 与 Git 标签是否一致" >&2
  exit 1
fi

echo "==> 当前版本: v${CURRENT_VERSION}"
echo "==> 目标版本: ${TAG_NAME} (分支: ${BRANCH} -> 远端: ${REMOTE})"

# 同步写入 VERSION、Cargo.toml、Dockerfile.ci、deploy 模板及前端初始版本号占位
printf '%s\n' "$NEW_VERSION" > "$VERSION_FILE"
if [[ -f "crates/catalog-server/web/index.html" ]]; then
  sed -i "s/<span id=\"app-ver\" class=\"app-ver\">v[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*<\/span>/<span id=\"app-ver\" class=\"app-ver\">v${NEW_VERSION}<\/span>/" crates/catalog-server/web/index.html
fi
if [[ -f "Dockerfile.ci" ]]; then
  sed -i "s/^ARG APP_VERSION=.*/ARG APP_VERSION=${NEW_VERSION}/" Dockerfile.ci
fi
if [[ -f "deploy/.env.example" ]]; then
  sed -i "s/^CATALOG_IMAGE_TAG=.*/CATALOG_IMAGE_TAG=${NEW_VERSION}/" deploy/.env.example
fi
if [[ -f "deploy/docker-compose.yaml" ]]; then
  sed -i "s/\${CATALOG_IMAGE_TAG:-[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*}/\${CATALOG_IMAGE_TAG:-${NEW_VERSION}}/g" deploy/docker-compose.yaml
fi
if [[ -f "deploy/README.md" ]]; then
  sed -i "s/cangling\/cangling-catalog:[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*/cangling\/cangling-catalog:${NEW_VERSION}/g" deploy/README.md
fi
if [[ -f "scripts/build_web.mjs" ]] && command -v node >/dev/null 2>&1; then
  echo "==> 执行 esbuild 前端静态资源打包与压缩..."
  node scripts/build_web.mjs
fi
if [[ -f "Cargo.toml" ]]; then
  sed -i "0,/^version = \"[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\"/s//version = \"${NEW_VERSION}\"/" Cargo.toml
  echo "==> 执行 Cargo 编译、单元测试与 Release 二进制构建..."
  cargo check --workspace
  cargo test --workspace
  cargo build --release -p catalog-server
fi

# 先构建并推送 Harbor 镜像，使后续 Git 标签推送触发 10.0.0.150 Webhook 时可立即拉取新版本镜像
HARBOR_IMAGE="harbor.cangling.cn:22002/cangling/cangling-catalog"
if command -v docker >/dev/null 2>&1 && [[ -f "Dockerfile.ci" ]]; then
  echo "==> 构建并推送 Harbor 镜像: ${HARBOR_IMAGE}:${NEW_VERSION} ..."
  docker build -f Dockerfile.ci --build-arg "APP_VERSION=${NEW_VERSION}" \
    -t "${HARBOR_IMAGE}:${NEW_VERSION}" \
    -t "${HARBOR_IMAGE}:latest" .
  docker push "${HARBOR_IMAGE}:${NEW_VERSION}"
  docker push "${HARBOR_IMAGE}:latest"
fi

# 暂存变更并生成发布提交
git add -A
echo "==> 本次提交包含的变更:"
git status --short

if [[ -n "$CUSTOM_MSG" ]]; then
  COMMIT_MSG="chore(release): ${TAG_NAME} - ${CUSTOM_MSG}"
else
  COMMIT_MSG="chore(release): ${TAG_NAME}"
fi

git commit -m "$COMMIT_MSG"
git tag -a "$TAG_NAME" -m "$COMMIT_MSG"

echo "==> 正在推送到远端 ${REMOTE}（将自动触发 10.0.0.150 Webhook 同步部署）..."
git push "$REMOTE" "$BRANCH" "$TAG_NAME"

if command -v gh >/dev/null 2>&1; then
  gh release create "$TAG_NAME" --title "cangling-catalog ${TAG_NAME}" --generate-notes || true
fi

echo "==> 发布完成: ${TAG_NAME}"
