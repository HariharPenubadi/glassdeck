import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, 'ascii');
  const body = Buffer.concat([t, data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}

function writeSupersampledPng(filePath, w, h, samples, sampleFn) {
  const raw = Buffer.alloc((w * 4 + 1) * h);
  const inv = 1 / (samples * samples);
  for (let y = 0; y < h; y++) {
    const row = y * (w * 4 + 1);
    raw[row] = 0;
    for (let x = 0; x < w; x++) {
      let sr = 0, sg = 0, sb = 0, sa = 0;
      for (let sy = 0; sy < samples; sy++) {
        for (let sx = 0; sx < samples; sx++) {
          const nx = ((x + (sx + 0.5) / samples) - w / 2) / (w / 2);
          const ny = ((y + (sy + 0.5) / samples) - h / 2) / (h / 2);
          const [r, g, b, a] = sampleFn(nx, ny);
          const af = a / 255;
          sr += r * af;
          sg += g * af;
          sb += b * af;
          sa += a;
        }
      }
      const alpha = sa * inv;
      const off = row + 1 + x * 4;
      if (alpha > 0.001) {
        const aNorm = alpha / 255;
        raw[off] = clamp((sr * inv) / aNorm);
        raw[off + 1] = clamp((sg * inv) / aNorm);
        raw[off + 2] = clamp((sb * inv) / aNorm);
        raw[off + 3] = clamp(alpha);
      } else {
        raw[off] = raw[off + 1] = raw[off + 2] = raw[off + 3] = 0;
      }
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const png = Buffer.concat([
    sig,
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
  fs.writeFileSync(filePath, png);
}

function clamp(v, lo = 0, hi = 255) {
  return Math.max(lo, Math.min(hi, Math.round(v)));
}

function smoothstep(e0, e1, x) {
  const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
}

function mix(a, b, t) {
  return a + (b - a) * Math.max(0, Math.min(1, t));
}

function sdRoundBox(px, py, bx, by, r) {
  const qx = Math.abs(px) - bx + r;
  const qy = Math.abs(py) - by + r;
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

function sdCircle(px, py, r) {
  return Math.hypot(px, py) - r;
}

function sdSegment(px, py, ax, ay, bx, by) {
  const pax = px - ax, pay = py - ay;
  const bax = bx - ax, bay = by - ay;
  const h = Math.max(0, Math.min(1, (pax * bax + pay * bay) / (bax * bax + bay * bay)));
  return Math.hypot(pax - bax * h, pay - bay * h);
}

const outDir = path.resolve('src-tauri/icons');
fs.mkdirSync(outDir, { recursive: true });

// 1. Flagship 1024x1024 Braun / Teenage Engineering Hardware Console Icon (2x2 SSAA)
writeSupersampledPng(path.join(outDir, 'app-icon.png'), 1024, 1024, 2, (nx, ny) => {
  const outer = sdRoundBox(nx, ny, 0.85, 0.85, 0.235);
  if (outer > 0.008) return [0, 0, 0, 0];
  const outerA = (1 - smoothstep(-0.004, 0.006, outer)) * 255;

  // Obsidian anodized body + overhead studio spotlight
  const spot = Math.max(0, 1 - Math.hypot(nx * 0.75, (ny + 0.88) * 0.65));
  let c = 7 + spot * 17 - ny * 3;

  // Subtle metallic outer bevel rim (brighter along top edge)
  const rimBand = smoothstep(-0.028, -0.003, outer);
  const rimTone = mix(32, 118, smoothstep(0.35, -0.75, ny));
  c = mix(c, rimTone, rimBand * 0.65);

  // Recessed CNC deck cavity
  const well = sdRoundBox(nx, ny, 0.67, 0.67, 0.145);
  if (well < 0.014) {
    const wellIn = 1 - smoothstep(-0.005, 0.005, well);
    const wellFloor = 4.5 + Math.max(0, 1 - Math.hypot(nx, ny + 0.6)) * 5.5;
    c = mix(c, wellFloor, wellIn);
    // Hairline bottom-lip catchlight of recessed well
    const wellRim = (1 - Math.abs(well) / 0.012);
    if (wellRim > 0) {
      const catchVal = ny > 0 ? 52 : 18;
      c = mix(c, catchVal, wellRim * 0.55);
    }
  }

  let r = c, g = c, b = c + 1.5;

  // --- MODULE 1 (LEFT): SMOKED-GLASS MEDIA MONOLITH ---
  const mCx = -0.325, mCy = 0.0, mBx = 0.245, mBy = 0.555, mR = 0.088;
  const dMono = sdRoundBox(nx - mCx, ny - mCy, mBx, mBy, mR);
  // Contact shadow
  if (dMono > 0 && dMono < 0.06) {
    const sh = (1 - dMono / 0.06) * 0.45;
    r *= 1 - sh; g *= 1 - sh; b *= 1 - sh;
  }
  if (dMono <= 0.005) {
    const cov = 1 - smoothstep(-0.003, 0.004, dMono);
    // Smoked glass vertical gradient
    let mc = 22 + smoothstep(0.55, -0.55, ny - mCy) * 18;
    // Diagonal frosted reflection inside monolith
    const diag = smoothstep(0.32, -0.18, (nx - mCx) * 0.9 + (ny - mCy) * 0.55);
    mc += diag * 9;
    // Top specular glass edge highlight
    const edge = smoothstep(-0.018, 0.0, dMono);
    const edgeLight = mix(42, 138, smoothstep(0.3, -0.55, ny - mCy));
    mc = mix(mc, edgeLight, edge * 0.78);

    // Glowing pure-white micro status LED (top-left of monolith)
    const ledD = sdCircle(nx - (mCx - 0.135), ny - (mCy - 0.435), 0.025);
    const ledGlow = Math.exp(-Math.max(0, ledD) * 26) * 95;
    mc += ledGlow;
    if (ledD < 0.004) {
      mc = mix(mc, 255, 1 - smoothstep(-0.004, 0.004, ledD));
    }

    // Minimalist 3-bar studio equalizer near bottom of monolith
    const bars = [
      { bx: mCx - 0.085, h: 0.095 },
      { bx: mCx, h: 0.155 },
      { bx: mCx + 0.085, h: 0.065 },
    ];
    for (const bar of bars) {
      const bd = sdRoundBox(nx - bar.bx, ny - (mCy + 0.41 - bar.h / 2), 0.022, bar.h / 2, 0.014);
      if (bd < 0.004) {
        const bc = 1 - smoothstep(-0.003, 0.004, bd);
        mc = mix(mc, 225, bc * 0.85);
      }
    }

    r = mix(r, mc, cov);
    g = mix(g, mc, cov);
    b = mix(b, mc + 2, cov);
  }

  // --- MODULE 2 (TOP-RIGHT): INVERTED MATTE-WHITE HERO KEYCAP ---
  const kCx = 0.285, kCy = -0.285, kBx = 0.27, kBy = 0.27, kR = 0.092;
  const dKey = sdRoundBox(nx - kCx, ny - kCy, kBx, kBy, kR);
  // Ambient glow + drop shadow
  if (dKey > 0 && dKey < 0.09) {
    const glow = Math.exp(-dKey * 22) * 28;
    r += glow; g += glow; b += glow;
  }
  if (dKey <= 0.005) {
    const cov = 1 - smoothstep(-0.003, 0.004, dKey);
    // Ceramic matte white vertical shading
    let kc = 250 - smoothstep(-0.27, 0.27, ny - kCy) * 34;
    // Crisp top bevel specular
    const innerEdge = smoothstep(-0.022, 0.0, dKey);
    kc = mix(kc, ny < kCy ? 255 : 185, innerEdge * 0.65);

    // Subtle recessed dish in center of keycap
    const dish = sdRoundBox(nx - kCx, ny - kCy, 0.19, 0.19, 0.055);
    if (dish < 0) {
      kc -= smoothstep(0, -0.05, dish) * 7;
    }

    // Precision black hardware indicator pip (top-right corner)
    const pip = sdCircle(nx - (kCx + 0.145), ny - (kCy - 0.145), 0.027);
    if (pip < 0.005) {
      kc = mix(kc, 14, 1 - smoothstep(-0.003, 0.004, pip));
    }

    r = mix(r, kc, cov);
    g = mix(g, kc, cov);
    b = mix(b, kc, cov);
  }

  // --- MODULE 3 (BOTTOM-RIGHT): LEICA / BRAUN KNURLED JOG DIAL ---
  const jCx = 0.285, jCy = 0.285;
  const jdx = nx - jCx, jdy = ny - jCy;
  const jDist = Math.hypot(jdx, jdy);
  const jAngle = Math.atan2(jdy, jdx);

  // Outer recessed dial bezel + 18 precision radial ticks
  if (jDist <= 0.285) {
    const ringCov = 1 - smoothstep(0.272, 0.282, jDist);
    // Deep recessed dial track
    let jc = 12;

    // Outer metallic ring wall
    const outerWall = smoothstep(0.245, 0.275, jDist);
    jc = mix(jc, mix(34, 86, smoothstep(0.25, -0.25, jdy)), outerWall);

    // 18 machined radial knurl ticks in collar (r: 0.205..0.245)
    if (jDist > 0.195 && jDist < 0.25) {
      const tickWave = Math.cos(jAngle * 18);
      const tickMask = smoothstep(0.55, 0.88, tickWave) *
        smoothstep(0.198, 0.206, jDist) *
        (1 - smoothstep(0.238, 0.246, jDist));
      jc = mix(jc, 110, tickMask * 0.72);
    }

    // Raised inner anodized rotary knob (r <= 0.192)
    if (jDist <= 0.198) {
      const capCov = 1 - smoothstep(0.186, 0.195, jDist);
      // Conical brushed dark aluminum sheen
      let cap = 26 + smoothstep(0.19, -0.19, jdy) * 20;
      const radialSheen = Math.pow(Math.max(0, Math.cos(jAngle + 0.9)), 3) * 16;
      cap += radialSheen;
      // Razor-sharp machined chamfer edge
      const chamfer = smoothstep(0.168, 0.188, jDist);
      cap = mix(cap, mix(52, 165, smoothstep(0.18, -0.18, jdy)), chamfer * 0.82);

      // Subtle inner concentric groove
      const groove = 1 - Math.min(1, Math.abs(jDist - 0.132) / 0.008);
      cap = mix(cap, 10, groove * 0.65);

      // Pure-white machined position notch at ~1:30 o'clock (-45 deg)
      const notchAngle = -Math.PI / 4;
      const ax = Math.cos(notchAngle) * 0.082;
      const ay = Math.sin(notchAngle) * 0.082;
      const bx = Math.cos(notchAngle) * 0.155;
      const by = Math.sin(notchAngle) * 0.155;
      const nd = sdSegment(jdx, jdy, ax, ay, bx, by) - 0.015;
      if (nd < 0.005) {
        cap = mix(cap, 255, 1 - smoothstep(-0.003, 0.004, nd));
      }

      jc = mix(jc, cap, capCov);
    }

    r = mix(r, jc, ringCov);
    g = mix(g, jc, ringCov);
    b = mix(b, jc + 1.5, ringCov);
  }

  // Ultra-subtle diagonal studio glass highlight sweeping across top-left
  const glassSweep = smoothstep(0.35, -0.95, nx * 0.75 + ny) * 9;
  r += glassSweep;
  g += glassSweep;
  b += glassSweep;

  return [clamp(r), clamp(g), clamp(b), outerA];
});

// 2. Crisp 44x44 Swiss Hardware Menu Bar / System Tray Template Icon (4x4 SSAA)
// Unified stroke weights: left outlined Media Monolith + top-right solid Hero Key + bottom-right Rotary Ring
writeSupersampledPng(path.join(outDir, 'tray-icon.png'), 44, 44, 4, (nx, ny) => {
  let alpha = 0;

  // Left: Tall outlined Media Monolith
  const dLeftOuter = sdRoundBox(nx - (-0.42), ny, 0.28, 0.72, 0.16);
  const dLeftInner = sdRoundBox(nx - (-0.42), ny, 0.13, 0.57, 0.06);
  const dLeftStroke = Math.max(dLeftOuter, -dLeftInner);
  alpha = Math.max(alpha, 1 - smoothstep(-0.03, 0.03, dLeftStroke));

  // Top-Right: Solid Hero Keycap
  const dTopRight = sdRoundBox(nx - 0.36, ny - (-0.38), 0.34, 0.34, 0.15);
  alpha = Math.max(alpha, 1 - smoothstep(-0.03, 0.03, dTopRight));

  // Bottom-Right: Precision Rotary Jog Ring
  const dRing = Math.abs(sdCircle(nx - 0.36, ny - 0.38, 0.265)) - 0.078;
  alpha = Math.max(alpha, 1 - smoothstep(-0.03, 0.03, dRing));

  return [255, 255, 255, clamp(alpha * 255)];
});

console.log('Generated Awwwards hardware app-icon.png (1024x1024) and tray-icon.png (44x44)');