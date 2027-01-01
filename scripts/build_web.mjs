#!/usr/bin/env node
/**
 * ImageBot 前端极速构建与压缩脚本 (esbuild)
 *
 * 用法：
 *   node scripts/build_web.mjs
 *
 * 产物输出至 crates/catalog-server/web/dist/：
 *   - app.min.js    （打包 app.js + js/core/* + js/modules/* + training.js + arch_topology.js 并 Minify）
 *   - styles.min.css（压缩 styles.css）
 *
 * 生产模式（未设置 CATALOG_WEB_DIR）下，catalog-server 会自动优先提供 dist/*.min.* + Brotli/Gzip；
 * 开发模式（设置 CATALOG_WEB_DIR=crates/catalog-server/web）下，直接从磁盘热读取原始 ES Modules。
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const webDir = path.join(repoRoot, "crates", "catalog-server", "web");
const distDir = path.join(webDir, "dist");

fs.mkdirSync(distDir, { recursive: true });

function resolveEsbuildBin() {
  const localBin = path.join(repoRoot, "node_modules", ".bin", "esbuild");
  if (fs.existsSync(localBin)) return { cmd: localBin, prefix: [] };
  return { cmd: "npx", prefix: ["--yes", "esbuild"] };
}

const { cmd, prefix } = resolveEsbuildBin();
const t0 = Date.now();

execFileSync(
  cmd,
  [
    ...prefix,
    path.join(webDir, "app.js"),
    "--bundle",
    "--format=esm",
    "--target=es2022",
    "--minify",
    "--legal-comments=none",
    `--outfile=${path.join(distDir, "app.min.js")}`,
  ],
  { stdio: "inherit", cwd: repoRoot }
);

execFileSync(
  cmd,
  [
    ...prefix,
    path.join(webDir, "styles.css"),
    "--bundle",
    "--minify",
    "--external:/ui/*",
    "--external:*.woff2",
    "--external:*.svg",
    "--external:*.png",
    `--outfile=${path.join(distDir, "styles.min.css")}`,
  ],
  { stdio: "inherit", cwd: repoRoot }
);

const jsSize = fs.statSync(path.join(distDir, "app.min.js")).size;
const cssSize = fs.statSync(path.join(distDir, "styles.min.css")).size;
const rawJsSize =
  fs.statSync(path.join(webDir, "app.js")).size +
  fs.statSync(path.join(webDir, "training.js")).size +
  fs.statSync(path.join(webDir, "arch_topology.js")).size +
  fs.statSync(path.join(webDir, "js/core/utils.js")).size +
  fs.statSync(path.join(webDir, "js/core/task_paradigm_select.js")).size +
  fs.statSync(path.join(webDir, "js/modules/date_picker.js")).size +
  fs.statSync(path.join(webDir, "js/modules/inference.js")).size +
  fs.statSync(path.join(webDir, "js/modules/compute.js")).size +
  fs.statSync(path.join(webDir, "js/modules/ml_assist.js")).size +
  fs.statSync(path.join(webDir, "js/modules/sample_set_import.js")).size +
  fs.statSync(path.join(webDir, "js/modules/gb_standards.js")).size;
const rawCssSize = fs.statSync(path.join(webDir, "styles.css")).size;

const kb = (n) => `${(n / 1024).toFixed(1)} KB`;
const mb = (n) => `${(n / (1024 * 1024)).toFixed(2)} MB`;

// 预压缩三维地球 WASM (Brotli-11 + Gzip-9)，服务端零 CPU 直接返回，减少 ~65% 首屏传输体积
let wasmReport = "";
const wasmSrc = path.join(webDir, "earth", "pkg", "cangling_desktop_bg.wasm");
if (fs.existsSync(wasmSrc)) {
  const wasmStat = fs.statSync(wasmSrc);
  const wasmBr = path.join(distDir, "cangling_desktop_bg.wasm.br");
  const wasmGz = path.join(distDir, "cangling_desktop_bg.wasm.gz");
  const needBr = !fs.existsSync(wasmBr) || fs.statSync(wasmBr).mtimeMs < wasmStat.mtimeMs;
  const needGz = !fs.existsSync(wasmGz) || fs.statSync(wasmGz).mtimeMs < wasmStat.mtimeMs;
  if (needBr || needGz) {
    const rawWasm = fs.readFileSync(wasmSrc);
    if (needBr) {
      const brBuf = zlib.brotliCompressSync(rawWasm, {
        params: {
          [zlib.constants.BROTLI_PARAM_MODE]: zlib.constants.BROTLI_MODE_GENERIC,
          [zlib.constants.BROTLI_PARAM_QUALITY]: 11,
          [zlib.constants.BROTLI_PARAM_SIZE_HINT]: rawWasm.length,
        },
      });
      fs.writeFileSync(wasmBr, brBuf);
    }
    if (needGz) {
      const gzBuf = zlib.gzipSync(rawWasm, { level: 9 });
      fs.writeFileSync(wasmGz, gzBuf);
    }
  }
  const brSize = fs.statSync(wasmBr).size;
  const gzSize = fs.statSync(wasmGz).size;
  wasmReport = `\n  WASM: ${mb(wasmStat.size)} -> br ${mb(brSize)} (-${(
    (1 - brSize / wasmStat.size) *
    100
  ).toFixed(1)}%) / gz ${mb(gzSize)} (-${((1 - gzSize / wasmStat.size) * 100).toFixed(1)}%)`;
}

console.log(
  `[build_web] 完成 (${Date.now() - t0} ms)\n` +
    `  JS : ${kb(rawJsSize)} -> ${kb(jsSize)} (-${((1 - jsSize / rawJsSize) * 100).toFixed(1)}%)\n` +
    `  CSS: ${kb(rawCssSize)} -> ${kb(cssSize)} (-${((1 - cssSize / rawCssSize) * 100).toFixed(1)}%)` +
    wasmReport
);
