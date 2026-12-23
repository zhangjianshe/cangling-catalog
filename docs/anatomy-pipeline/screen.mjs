// Live graphic rendered inside the tilted recessed CRT/OLED inspection bezel on the right console.
// Uses dedicated `.cp-scr-*` classes (never `.iso-line`) and closed/clipped geometry so all lines
// live strictly inside the double-clipped monitor opening in true 3D perspective.

export const SCREEN_SPEC = {
  W: 176,
  H: 124,
};

export function buildScreenSvg() {
  const { W, H } = SCREEN_SPEC;
  const grid = [];
  for (let x = 16; x < W; x += 20) grid.push(`M${x} 20V${H - 22}`);
  for (let y = 24; y < H - 22; y += 16) grid.push(`M10 ${y}H${W - 10}`);

  // 8 stage-specific vector diagrams toggled via `[data-stage-view="0..7"]`
  const views = [
    // 01: unpack_and_probe — raw tilted L1A PAN + MSS frames + RPC00B polynomial grid
    `<g class="cp-stage-view" data-stage-view="0">
      <path class="cp-scr-dim" d="M36 30L106 25L98 86L28 91Z"/>
      <path class="cp-scr-mid" d="M46 35L124 29L115 89L37 95Z"/>
      <path class="cp-scr-lit" d="M52 39L118 34L110 84L44 89Z"/>
      <path class="cp-scr-dim" d="M48 54L114 49M46 69L112 64M70 37L62 87M94 35L86 85"/>
      <circle class="cp-scr-dot" cx="52" cy="39" r="2.1"/>
      <circle class="cp-scr-dot" cx="118" cy="34" r="2.1"/>
      <circle class="cp-scr-dot" cx="110" cy="84" r="2.1"/>
      <circle class="cp-scr-dot" cx="44" cy="89" r="2.1"/>
    </g>`,

    // 02: load_dem — COP30 + EGM2008 terrain contours + +25m safety padded canvas
    `<g class="cp-stage-view" data-stage-view="1">
      <rect class="cp-scr-dim" x="28" y="27" width="120" height="66" rx="2"/>
      <path class="cp-scr-mid" d="M34 76C54 58 72 82 94 64C112 49 128 62 142 50"/>
      <path class="cp-scr-mid" d="M34 62C56 44 76 66 98 48C115 36 129 48 142 38"/>
      <path class="cp-scr-lit" d="M34 49C58 32 78 52 102 36C118 28 130 37 142 31"/>
      <path class="cp-scr-lit" d="M46 33L126 29L119 88L39 92Z"/>
    </g>`,

    // 03: auto_coregister — ZNCC tie-point displacement vectors snapping 4.60m -> 2.25m
    `<g class="cp-stage-view" data-stage-view="2">
      <path class="cp-scr-dim" d="M40 35L118 30L110 89L32 94Z"/>
      <path class="cp-scr-lit" d="M47 32L125 27L117 86L39 91Z"/>
      <path class="cp-scr-mid" d="M54 44L61 41M84 42L91 39M108 45L114 42M50 64L57 61M81 61L88 58M104 65L111 62M48 80L55 77M78 79L85 76M101 80L108 77"/>
      <circle class="cp-scr-dot" cx="61" cy="41" r="2"/>
      <circle class="cp-scr-dot" cx="91" cy="39" r="2"/>
      <circle class="cp-scr-dot" cx="114" cy="42" r="2"/>
      <circle class="cp-scr-dot" cx="57" cy="61" r="2"/>
      <circle class="cp-scr-dot" cx="88" cy="58" r="2.3"/>
      <circle class="cp-scr-dot" cx="111" cy="62" r="2"/>
      <circle class="cp-scr-dot" cx="55" cy="77" r="2"/>
      <circle class="cp-scr-dot" cx="85" cy="76" r="2"/>
      <circle class="cp-scr-dot" cx="108" cy="77" r="2"/>
    </g>`,

    // 04: fit_pan_fusion — 4-band B1(485)/B2(555)/B3(660)/B4(830) spectral bars -> PAN Gram-Schmidt
    `<g class="cp-stage-view" data-stage-view="3">
      <rect class="cp-scr-b" x="28" y="42" width="16" height="46" rx="1.5"/>
      <rect class="cp-scr-g" x="50" y="34" width="16" height="54" rx="1.5"/>
      <rect class="cp-scr-r" x="72" y="38" width="16" height="50" rx="1.5"/>
      <rect class="cp-scr-mid-fill" x="94" y="28" width="16" height="60" rx="1.5"/>
      <path class="cp-scr-mid" d="M115 58H127"/>
      <rect class="cp-scr-lit" x="130" y="28" width="20" height="60" rx="2"/>
      <path class="cp-scr-lit" d="M134 43H146M134 58H146M134 73H146"/>
    </g>`,

    // 05: ortho_and_fuse — 1024x1024 GPU tile mesh inside sharp 90-deg PAN ∩ MSS 4-corner swath
    `<g class="cp-stage-view" data-stage-view="4">
      <rect class="cp-scr-dim" x="26" y="26" width="124" height="68" rx="2"/>
      <path class="cp-scr-dim" d="M57 26V94M88 26V94M119 26V94M26 49H150M26 72H150"/>
      <path class="cp-scr-lit-fill" d="M46 31L130 27L122 89L38 93Z"/>
      <path class="cp-scr-lit" d="M46 31L130 27L122 89L38 93Z"/>
      <rect class="cp-scr-lit" x="88" y="49" width="31" height="23"/>
    </g>`,

    // 06: radiometric_and_gpu_overviews — pyramid 1/2..1/64 + Level-0 corners + CANGLING_JSON stamp
    `<g class="cp-stage-view" data-stage-view="5">
      <rect class="cp-scr-lit" x="24" y="32" width="48" height="54" rx="1.5"/>
      <rect class="cp-scr-mid" x="78" y="44" width="28" height="32" rx="1.5"/>
      <rect class="cp-scr-mid" x="112" y="54" width="16" height="18" rx="1"/>
      <rect class="cp-scr-dim" x="133" y="61" width="9" height="10" rx="1"/>
      <rect class="cp-scr-tag" x="78" y="28" width="74" height="13" rx="2"/>
      <text class="cp-scr-tag-txt" x="115" y="37.5" text-anchor="middle">TAG 42112 · 1.46KB</text>
    </g>`,

    // 07: encode_cog_and_quicklook — Dual ZSTD COG files (UInt16 BGRN + UInt8 RGBA) + HTML report
    `<g class="cp-stage-view" data-stage-view="6">
      <rect class="cp-scr-lit" x="22" y="30" width="58" height="58" rx="2.5"/>
      <text class="cp-scr-txt" x="51" y="49" text-anchor="middle">UInt16</text>
      <text class="cp-scr-sub" x="51" y="63" text-anchor="middle">B1..B4 BGRN</text>
      <text class="cp-scr-sub" x="51" y="77" text-anchor="middle">ZSTD · COG</text>
      <rect class="cp-scr-mid" x="86" y="30" width="44" height="58" rx="2.5"/>
      <text class="cp-scr-txt" x="108" y="49" text-anchor="middle">UInt8</text>
      <text class="cp-scr-sub" x="108" y="63" text-anchor="middle">RGBA 8b</text>
      <text class="cp-scr-sub" x="108" y="77" text-anchor="middle">VISUAL</text>
      <rect class="cp-scr-dim" x="135" y="30" width="21" height="58" rx="2"/>
      <text class="cp-scr-sub" x="145.5" y="62" text-anchor="middle">HTML</text>
    </g>`,

    // 08: catalog_archive_and_tiles — S3 + PostGIS cc_* + EPSG:3857 XYZ 2x2 quadtree tiles (3.9ms)
    `<g class="cp-stage-view" data-stage-view="7">
      <rect class="cp-scr-mid" x="24" y="31" width="54" height="56" rx="2"/>
      <path class="cp-scr-mid" d="M24 49H78M24 68H78"/>
      <text class="cp-scr-sub" x="51" y="43" text-anchor="middle">cc_items</text>
      <text class="cp-scr-sub" x="51" y="62" text-anchor="middle">S3 6.5GB</text>
      <text class="cp-scr-sub" x="51" y="80" text-anchor="middle">L2 TILE</text>
      <path class="cp-scr-lit" d="M81 59H93"/>
      <rect class="cp-scr-lit" x="96" y="30" width="27" height="27" rx="1.5"/>
      <rect class="cp-scr-lit" x="126" y="30" width="27" height="27" rx="1.5"/>
      <rect class="cp-scr-mid" x="96" y="60" width="27" height="27" rx="1.5"/>
      <rect class="cp-scr-lit-fill" x="126" y="60" width="13" height="13" rx="1"/>
      <rect class="cp-scr-lit" x="140" y="60" width="13" height="13" rx="1"/>
      <rect class="cp-scr-lit" x="126" y="74" width="13" height="13" rx="1"/>
      <rect class="cp-scr-lit" x="140" y="74" width="13" height="13" rx="1"/>
    </g>`,
  ].join("");

  return `<g class="cp-scr-root">
    <rect class="cp-scr-bg" x="0" y="0" width="${W}" height="${H}" rx="5"/>
    <path class="cp-scr-grid" d="${grid.join("")}"/>
    <rect class="cp-scr-head" x="8" y="7" width="${W - 16}" height="14" rx="2"/>
    <text class="cp-scr-title" data-scr-title x="13" y="16.8">01 解包探查</text>
    <text class="cp-scr-pct" data-scr-pct x="${W - 13}" y="16.8" text-anchor="end">2%</text>
    ${views}
    <rect class="cp-scr-bar-track" x="10" y="${H - 21}" width="${W - 20}" height="4.2" rx="2"/>
    <rect class="cp-scr-bar-fill" data-scr-bar x="10" y="${H - 21}" width="8" height="4.2" rx="2"/>
    <text class="cp-scr-foot" data-scr-sub x="11" y="${H - 6.5}">PAN 0.65m + MSS 2.60m</text>
    <text class="cp-scr-foot" data-scr-rmse x="${W - 11}" y="${H - 6.5}" text-anchor="end">4.60m</text>
  </g>`;
}
