# `cangling-catalog` 开源遥感 AI 模型端到端实测脚本

本目录提供独立于核心编目服务进程的 Python/GPU 验证脚本 `test_catalog_ai.py`，用于测试三类代表性开源遥感预训练模型如何通过 `cangling-catalog` 的标准供数接口（`/patch` 切片接口、`/presign` S3 Range 流式窗口读取）执行 GPU 推理，并可选将结果通过 `/derived-assets` 回写归档。

## 涵盖的三类实测模型

1. **`obb`（旋转框目标检测：`YOLO11m-OBB`）**
   - DOTA-v1.0 遥感预训练权重（舰船、飞机、大型车辆、储油罐、港口、球场、桥梁等 15 类）；
   - 通过 `GET /api/v1/model/items/{id}/patch` 拉取 `1024×1024` 8-bit 拉伸切片，输出左右对比图与 `EPSG:4326` 旋转多边形 GeoJSON。
2. **`sam2`（亚米级零样本全要素分割：`SAM 2.1 Base`）**
   - 适用于高分七号（`0.65m`）/ 高分二号（`0.8m`）等高清影像的农业大棚、房屋、地块、坑塘零样本实例提取；
   - 输出「原图 | 分割叠加 | 无损掩膜」三联图、RGBA 无损 PNG 及矢量化 `EPSG:4326` GeoJSON（附椭球近似面积 $m^2$）。
3. **`farmland`（4 波段近红外农田与地块边界提取：`FTW - Fields of The World v3.1`）**
   - 微软 AI for Good 开源 CC-BY 权重（`prue_efnetb3_ccby_checkpoint.ckpt`）；
   - 通过 `GET /api/v1/items/{id}/assets/analytic_cog/presign` 获取预签名直链，基于 HTTP Range **零整景下载**直接流式读取 `512×512` 16-bit `[Red, Green, Blue, NIR]` 四波段窗口，自动解析 `CANGLING_COMMON_NAME` 波段顺序，输出「真彩色 | 耕地+田埂边界叠加 | 三类分类图」及耕地矢量斑块（含面积与亩数）。

## 快速运行

```bash
cd /zjs/satway/dev/cangling-catalog/scripts/ai_model_demo

# 一键运行全部 3 类开源模型实测（自动从本机 7605 编目库优选影像）
.venv/bin/python test_catalog_ai.py --task all

# 指定单景影像并测试将解译掩膜回写至编目中心资产列表
.venv/bin/python test_catalog_ai.py --task farmland --item-id <ITEM_UUID> --write-back
```
