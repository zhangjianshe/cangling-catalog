# Cangling Catalog 本地集成测试环境 (`test/`)

本目录提供与宿主机现有服务端口互不冲突的隔离测试环境，基于团队统一的 `hub.cangling.cn` 基础镜像编排：

| 组件 | 默认镜像 | 宿主机映射端口 | 用途 |
| :--- | :--- | :--- | :--- |
| `postgis` | `hub.cangling.cn/cangling/postgis:17` | `127.0.0.1:15432` | PostgreSQL 17 + PostGIS 3.5 元数据与时空分区库 |
| `cangling-tile` | `hub.cangling.cn/cangling/cangling-tile:latest` | `127.0.0.1:17601` | 持久化瓦片缓存服务（验证 Read-Through / Write-Back） |
| `cangling-broker` | `hub.cangling.cn/cangling/cangling-broker:latest` | `127.0.0.1:17500` (gRPC) / `17501` (Web) | ImageBot 消息与分布式租约协调总线 |

---

## 1. 启动与销毁依赖环境

```bash
# 启动测试基础设施并等待健康检查就绪
docker compose -f test/docker-compose.yml up -d --wait

# 查看运行状态
docker compose -f test/docker-compose.yml ps

# 停止并彻底清理测试数据卷（恢复干净初始态）
docker compose -f test/docker-compose.yml down -v
```

> 如需自定义端口或镜像源，可将 `test/.env.example` 复制为 `test/.env` 修改（`.env` 已在 `.gitignore` 中忽略）。

---

## 2. 一键执行端到端冒烟测试

[`smoke-test.sh`](./smoke-test.sh) 会自动拉起 Compose 依赖、启动 `cangling-catalog` 执行数据库自动迁移，并串联测试：
1. PostGIS 建表、年度分区与全球星座字典初始化；
2. 常规光学景与**跨太平洋 `±180°` 反子午线 SAR 景**空间清洗入库；
3. 基于 PostGIS `::geography` 的 AOI 真实椭球覆盖率检索；
4. `POST /mcp` (`2025-06-18`) 工具调用与 PostGIS `ST_AsMVT` 景框矢量瓦片直出。

```bash
./test/smoke-test.sh
```
