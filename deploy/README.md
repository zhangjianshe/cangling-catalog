# Cangling Catalog 全栈统一部署模板 (`deploy/`)

本目录提供面向生产环境的单机/节点统一 Docker Compose 部署模板，前置 Nginx 统一反向代理，并集成空间数据编目、分布式预处理计算终端、瓦片缓存、消息总线以及统一身份认证中心。

## 1. 服务拓扑与统一路径映射

| 服务名称 | 容器镜像 | 内部端口 | Nginx 前置路由 (`catalog.cangling.cn`) | 说明 |
| --- | --- | --- | --- | --- |
| `nginx` | `harbor.cangling.cn:22002/cangling/nginx-rtmp:v4.2.35` | `80` (宿主机 `7600`) | 统一入口 | 支持 `20GB` 原图流式上传、WebSocket 升级与多子路径分发 |
| `cangling-catalog` | `harbor.cangling.cn:22002/cangling/cangling-catalog:0.2.14` | `7605` | `/` | 空间数据编目中心、STAC 1.0、MCP、流水线调度、模型训练编排与实时瓦片渲染 |
| `cangling-auth` | `harbor.cangling.cn:22002/cangling/cangling-auth:0.1.6` | `7608` | `/auth/`（Issuer: `https://catalog.cangling.cn/auth`） | 统一 OIDC 1.0 / OAuth 2.1 认证中心（子路径挂载与 RP-Initiated Logout 联动退出） |
| `openldap` | `hub.cangling.cn/cangling/openldap:latest` | `1389` / `1636` | 内网 LDAP | 企业多级组织（OU）与人员目录源 |
| `cangling-data-worker` | `harbor.cangling.cn:22002/cangling/cangling-data:0.1.8` | Worker 拉取模式 | 挂载于编目流水线 | 自动拉取 L1A 景执行 RPC+DEM 正射精校正与 COG 封装 |
| `cangling-tile` | `harbor.cangling.cn:22002/cangling/cangling-tile:0.1.24` | `7601` | `/tilecache/` | SQLite 分片持久化栅格瓦片缓存与管理面板 |
| `cangling-broker` | `harbor.cangling.cn:22002/cangling/cangling-broker:0.1.75` | `7501` / `7500` / `7883` / `8083` | `/msg/`、`/events/mqtt` | 持久化 gRPC + MQTT 消息调度中心与监控面板 |
| `postgis` | `harbor.cangling.cn:22002/cangling/postgis:17` | `5432` | 内部数据库网络 | PostgreSQL 17 + PostGIS 3.5 空间元数据库 |

## 2. 快速部署步骤

1. **准备存储目录（建议放置在大容量数据盘）**：
   ```bash
   export DATA_ROOT=/data/cangling-catalog
   export BASE_DATA_DIR=/data/cangling-base-data

   mkdir -p "${DATA_ROOT}"/{postgis,catalog-data,ingest,tiledata,tile-config,broker,worker-work}
   mkdir -p "${BASE_DATA_DIR}"/{dem,geoid,ref}
   # 容器内非特权应用账号默认运行于 UID 10001
   chown -R 10001:10001 "${DATA_ROOT}"/{catalog-data,ingest,tiledata,tile-config,broker}
   ```

2. **放置空间基准数据（可随时热补充，无需重启容器）**：
   将高程模型、大地水准面与参考正射底图放入 `${BASE_DATA_DIR}` 对应子目录：
   - `${BASE_DATA_DIR}/dem/`（如 `china_cop30.vrt` 及切片、`global_etopo2022.vrt`）
   - `${BASE_DATA_DIR}/geoid/`（如 `egm96_15.gtx`、`us_nga_egm08_25.tif`）
   - `${BASE_DATA_DIR}/ref/`（如 `google_base.vrt` 及参考 DOM 切片）

3. **配置环境变量并启动服务栈**：
   ```bash
   cp .env.example .env
   # 编辑 .env 填入强随机密钥与 OIDC 客户端凭证
   docker compose up -d
   ```

4. **接入外层 Traefik TLS 网关**：
   - 将 `traefik-catalog.cangling.cn.yml` 放入 Traefik 动态配置目录（如 `/root/traefik/config/dynamic/catalog.cangling.cn.yml`）。
   - 在 DNS（如 Cloudflare）中将 `catalog.cangling.cn` 解析至网关公网 IP，Traefik 将自动签发 Let's Encrypt 证书并转发至 `http://10.0.0.150:7600`。

5. **启用 Webhook 自动同步部署（`/_deploy/webhook`）**：
   - 在部署主机（`10.0.0.150`）上执行 `sudo bash deploy/webhook/install.sh`，安装并启动 `cangling-catalog-webhook.service`（监听宿主机 `9605` 端口，由前置 Nginx `location = /_deploy/webhook` 反向代理，使用 `/etc/cangling-catalog-webhook/webhook.secret` 进行 `X-Hub-Signature-256` HMAC-SHA256 验签）。
   - 在 GitHub 仓库 Settings -> Webhooks 中配置 Payload URL 为 `https://catalog.cangling.cn/_deploy/webhook`（Content type: `application/json`，Events: `Pushes` + `Releases`）。每次发布新版本标签 `vX.Y.Z` 或 GitHub Release 并推送 Harbor 镜像后，`10.0.0.150` 将自动拉取对应语义化版本镜像、滚动重建 `cangling-catalog` 并校验 `/health` 健康状态。
