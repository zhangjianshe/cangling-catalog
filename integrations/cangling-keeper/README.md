# Cangling Keeper 桌面端集成套件

本目录提供将 `cangling-catalog` 集成至桌面端 `cangling-keeper`（Agent 工作台 + 原生 WGPU 三维地球 `earth-workbench`）的即插即用组件，无需单独开发第三方重型桌面壳。

## 1. 组件清单

- `mcp-server.json`：面向 `cangling-keeper` 的 Streamable HTTP MCP（协议版本 `2025-06-18`）标准连接描述。
- `skills/cangling-catalog/SKILL.md`：可直接复制到 `cangling-keeper/skills/cangling-catalog/SKILL.md` 的智能体技能包，指导 Agent 协同调用 `cangling-catalog` 的 6 个 MCP 工具与 Keeper 的 `earth_*` 三维地球工具。
- `catalog_keeper_cli.py`：零第三方依赖（纯 Python 3 标准库）的桌面端桥接 CLI：
  - `upload`：流式 SHA-256 秒传去重 + HMAC Lease 分片断点续传导入本地大型 GeoTIFF；
  - `stage-earth`：将服务端已重投影至 `EPSG:4326` 北向上的透明贴图（`earth-overlay.png`）与精确边界（`footprint.geojson`）暂存至 Keeper 项目的 `resources/images/previews/` 与 `resources/vectors/`，并直接输出 `earth_add_geojson_layer`、`earth_add_image_layer` 和 `earth_fly_to` 参数；
  - `export-asset`：导出标准 `visual_cog` 原图或 `derived_mask` 无损 PNG 分割掩膜并在本地校验 SHA-256。

## 2. 快速接入步骤

1. **在 Keeper 中注册 MCP 服务**：
   在 `cangling-keeper` 的“模型工具 / MCP 服务设置”中添加 HTTP 类型服务：
   - 名称：`Cangling Catalog`
   - 地址：`http://127.0.0.1:7605/mcp`（或实际部署地址）
   发现成功后将自动挂载 6 个工具：
   - `list_constellations_and_satellites`
   - `search_catalog_items`
   - `get_catalog_item`
   - `inspect_item_quicklook`（返回 `image/webp` 多模态图像块）
   - `get_keeper_earth_overlay`（返回北向上 `EPSG:4326` 贴图参数与有序四角 `earthImagePolygon`）
   - `create_model_dataset`

2. **安装 Keeper 技能包**：
   ```bash
   cp -r integrations/cangling-keeper/skills/cangling-catalog /path/to/cangling-keeper/skills/
   ```
