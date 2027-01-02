// Canonical swirl + monochrome logo compositing core.
// Shared between GLES 3.00 (Linux / Android) and Desktop GL 3.30 Core (Windows).
// Required target preamble macros:
//   SWIRL_FRAC(x), SWIRL_ATAN2(y, x), SWIRL_CAST2(x), SWIRL_CAST3(x), SWIRL_CAST4(x),
//   SWIRL_SAMPLE_ATLAS(uv), SWIRL_SAMPLE_ATLAS_LOD(uv, lod), SWIRL_ATLAS_SIZE
// Required emitted lookup helper:
//   void getAtlasSlot(int slot, out vec4 uvRect, out float aspect);

#define SWIRL_TWO_PI 6.283185307
#define SWIRL_LOOP_PERIOD 360.0
#define SWIRL_MIN_DIM 96.0
#define SWIRL_DITHER_SPREAD 0.55
#define SWIRL_INV_TWO_ORB_SIGMA_SQ 32.0

float swirlMod1(float x, float y) {
    return x - y * floor(x / y);
}

vec2 swirlMod2(vec2 x, float y) {
    return x - y * floor(x / y);
}

float bayer2(vec2 a) {
    return a.x * 2.0 + a.y * 3.0 - a.x * a.y * 4.0;
}

float bayer4(vec2 cell) {
    vec2 p = floor(swirlMod2(cell, 4.0));
    return 4.0 * bayer2(swirlMod2(p, 2.0)) + bayer2(floor(p * 0.5));
}

float conicPhase(float px, float py, float fromTurns) {
    if (abs(px) + abs(py) < 0.000001) {
        return 0.0;
    }
    float u = SWIRL_ATAN2(px, -py) / SWIRL_TWO_PI - fromTurns;
    return SWIRL_FRAC(u);
}

float evalShapeSwirl(vec2 p, float elapsed) {
    float px = p.x;
    float py = p.y;

    // Layer 1 (24s CW)
    float a1 = elapsed * (SWIRL_TWO_PI / 24.0);
    float c1 = cos(a1);
    float s1 = sin(a1);
    float p1x = px * c1 + py * s1;
    float p1y = -px * s1 + py * c1;
    float r1 = length(vec2(p1x, p1y));
    float u1 = conicPhase(p1x, p1y, 0.0);
    float g1 = smoothstep(0.0, 0.4, u1) * (1.0 - smoothstep(0.6, 1.0, u1));
    g1 = 0.6 + (g1 - 0.6) * smoothstep(0.0, 0.24, r1);
    float l1 = g1 * (1.0 - smoothstep(0.62, 0.86, r1)) * 0.62;

    // Layer 2 (18s CCW, off-center)
    float a2 = -elapsed * (SWIRL_TWO_PI / 18.0);
    float c2 = cos(a2);
    float s2 = sin(a2);
    float p2x = px * c2 + py * s2;
    float p2y = -px * s2 + py * c2;
    float c2x = p2x + 0.13;
    float c2y = p2y - 0.13;
    float u2 = conicPhase(c2x, c2y, 0.25);
    float g2 = smoothstep(0.0, 0.3, u2) * (1.0 - smoothstep(0.3, 0.6, u2));
    g2 = 0.3 + (g2 - 0.3) * smoothstep(0.0, 0.24, length(vec2(c2x, c2y)));
    float l2 = g2 * (1.0 - smoothstep(0.52, 0.76, length(vec2(p2x, p2y)))) * 0.52;

    // Layer 3 (30s CW, off-center double-lobe)
    float a3 = elapsed * (SWIRL_TWO_PI / 30.0);
    float c3 = cos(a3);
    float s3 = sin(a3);
    float p3x = px * c3 + py * s3;
    float p3y = -px * s3 + py * c3;
    float c3x = p3x - 0.11;
    float c3y = p3y + 0.11;
    float u3 = conicPhase(c3x, c3y, 0.5);
    float g3 = smoothstep(0.0, 0.2, u3) * (1.0 - smoothstep(0.2, 0.4, u3))
             + smoothstep(0.4, 0.6, u3) * (1.0 - smoothstep(0.6, 0.8, u3));
    g3 = 0.4 + (g3 - 0.4) * smoothstep(0.0, 0.24, length(vec2(c3x, c3y)));
    float l3 = g3 * (1.0 - smoothstep(0.42, 0.66, length(vec2(p3x, p3y)))) * 0.48;

    return (1.0 - l1) * (1.0 - l2) * (1.0 - l3);
}

float evalShapeSpiral(vec2 p, float elapsed) {
    float px = p.x;
    float py = p.y;

    // Layer 1 (24s CW Archimedean spiral)
    float a1 = elapsed * (SWIRL_TWO_PI / 24.0);
    float c1 = cos(a1);
    float s1 = sin(a1);
    float p1x = px * c1 + py * s1;
    float p1y = -px * s1 + py * c1;
    float r1 = length(vec2(p1x, p1y));
    float u1 = SWIRL_FRAC(conicPhase(p1x, p1y, 0.0) + 1.35 * r1);
    float g1 = smoothstep(0.0, 0.4, u1) * (1.0 - smoothstep(0.6, 1.0, u1));
    g1 = 0.6 + (g1 - 0.6) * smoothstep(0.0, 0.24, r1);
    float l1 = g1 * (1.0 - smoothstep(0.62, 0.86, r1)) * 0.62;

    // Layer 2 (18s CCW counter-twisted off-center spiral)
    float a2 = -elapsed * (SWIRL_TWO_PI / 18.0);
    float c2 = cos(a2);
    float s2 = sin(a2);
    float p2x = px * c2 + py * s2;
    float p2y = -px * s2 + py * c2;
    float c2x = p2x + 0.13;
    float c2y = p2y - 0.13;
    float rc2 = length(vec2(c2x, c2y));
    float u2 = SWIRL_FRAC(conicPhase(c2x, c2y, 0.25) - 1.65 * rc2);
    float g2 = smoothstep(0.0, 0.3, u2) * (1.0 - smoothstep(0.3, 0.6, u2));
    g2 = 0.3 + (g2 - 0.3) * smoothstep(0.0, 0.24, rc2);
    float l2 = g2 * (1.0 - smoothstep(0.52, 0.76, length(vec2(p2x, p2y)))) * 0.52;

    // Layer 3 (30s CW double-lobe spiral)
    float a3 = elapsed * (SWIRL_TWO_PI / 30.0);
    float c3 = cos(a3);
    float s3 = sin(a3);
    float p3x = px * c3 + py * s3;
    float p3y = -px * s3 + py * c3;
    float c3x = p3x - 0.11;
    float c3y = p3y + 0.11;
    float rc3 = length(vec2(c3x, c3y));
    float u3 = SWIRL_FRAC(conicPhase(c3x, c3y, 0.5) + 1.15 * rc3);
    float g3 = smoothstep(0.0, 0.2, u3) * (1.0 - smoothstep(0.2, 0.4, u3))
             + smoothstep(0.4, 0.6, u3) * (1.0 - smoothstep(0.6, 0.8, u3));
    g3 = 0.4 + (g3 - 0.4) * smoothstep(0.0, 0.24, rc3);
    float l3 = g3 * (1.0 - smoothstep(0.42, 0.66, length(vec2(p3x, p3y)))) * 0.48;

    return (1.0 - l1) * (1.0 - l2) * (1.0 - l3);
}

float evalShapeWarped(vec2 p, float elapsed) {
    float wt1 = elapsed * (SWIRL_TWO_PI / 20.0);
    float wt2 = elapsed * (SWIRL_TWO_PI / 30.0);
    float wt3 = elapsed * (SWIRL_TWO_PI / 45.0);
    vec2 pw = p + vec2(sin(p.y * 5.2 + wt1), cos(p.x * 5.2 - wt2)) * 0.11;
    vec2 q = pw + vec2(sin(pw.y * 9.0 - wt3), cos(pw.x * 9.0 + wt1)) * 0.035;
    return evalShapeSwirl(q, elapsed);
}

float evalShapeMoire(vec2 p, float elapsed) {
    float o1 = elapsed * (SWIRL_TWO_PI / 36.0);
    float o2 = -elapsed * (SWIRL_TWO_PI / 45.0) + 2.1;
    float o3a = elapsed * (SWIRL_TWO_PI / 60.0);
    float o3b = elapsed * (SWIRL_TWO_PI / 30.0);

    vec2 c1 = vec2(cos(o1) * 0.24, sin(o1) * 0.18);
    vec2 c2 = vec2(cos(o2) * 0.26, sin(o2) * 0.20);
    vec2 c3 = vec2(sin(o3a) * 0.20, sin(o3b) * 0.16);

    float w1 = 0.5 + 0.5 * sin(length(p - c1) * 20.0 - elapsed * (SWIRL_TWO_PI / 12.0));
    float w2 = 0.5 + 0.5 * sin(length(p - c2) * 16.0 - elapsed * (SWIRL_TWO_PI / 15.0));
    float w3 = 0.5 + 0.5 * sin(length(p - c3) * 13.0 + elapsed * (SWIRL_TWO_PI / 18.0));

    float wave = w1 * 0.40 + w2 * 0.35 + w3 * 0.25;
    float shaped = smoothstep(0.18, 0.86, wave);
    float vig = 1.0 - smoothstep(0.42, 0.78, length(p)) * 0.45;
    return 1.0 - clamp(shaped * vig * 0.86, 0.0, 0.95);
}

float evalShapeMetaballs(vec2 p, float elapsed) {
    vec2 b1 = vec2(
        cos(elapsed * (SWIRL_TWO_PI / 24.0)) * 0.34,
        sin(elapsed * (SWIRL_TWO_PI / 36.0)) * 0.22
    );
    vec2 b2 = vec2(
        cos(-elapsed * (SWIRL_TWO_PI / 30.0) + 2.1) * 0.35,
        sin(elapsed * (SWIRL_TWO_PI / 20.0) + 0.7) * 0.24
    );
    vec2 b3 = vec2(
        sin(elapsed * (SWIRL_TWO_PI / 45.0) + 3.8) * 0.24,
        cos(elapsed * (SWIRL_TWO_PI / 30.0) + 1.4) * 0.34
    );
    vec2 b4 = vec2(
        cos(elapsed * (SWIRL_TWO_PI / 60.0) + 4.9) * 0.32,
        sin(-elapsed * (SWIRL_TWO_PI / 40.0) + 2.6) * 0.30
    );
    vec2 b5 = vec2(
        sin(-elapsed * (SWIRL_TWO_PI / 36.0) + 1.0) * 0.16,
        cos(-elapsed * (SWIRL_TWO_PI / 45.0) + 4.2) * 0.18
    );

    vec2 d1 = p - b1;
    vec2 d2 = p - b2;
    vec2 d3 = p - b3;
    vec2 d4 = p - b4;
    vec2 d5 = p - b5;

    float m1 = exp(-dot(d1, d1) * 34.0) * 0.84;
    float m2 = exp(-dot(d2, d2) * 40.0) * 0.82;
    float m3 = exp(-dot(d3, d3) * 38.0) * 0.80;
    float m4 = exp(-dot(d4, d4) * 46.0) * 0.78;
    float m5 = exp(-dot(d5, d5) * 30.0) * 0.76;

    return (1.0 - m1) * (1.0 - m2) * (1.0 - m3) * (1.0 - m4) * (1.0 - m5);
}

float evalShapeAurora(vec2 p, float elapsed) {
    // 30-degree diagonal coordinate frame so curtains sweep cleanly across both 16:9 and 9:20.
    vec2 q = vec2(p.x * 0.8660254 + p.y * 0.5, -p.x * 0.5 + p.y * 0.8660254);

    float d1 = q.y
        - 0.12 * sin(q.x * 5.0 + elapsed * (SWIRL_TWO_PI / 24.0))
        - 0.05 * cos(q.x * 9.0 - elapsed * (SWIRL_TWO_PI / 36.0));
    float a1 = exp(-d1 * d1 * 22.0)
        * (0.50 + 0.32 * sin(q.x * 4.0 - elapsed * (SWIRL_TWO_PI / 30.0)));

    float d2 = (q.y + 0.15)
        - 0.11 * sin(q.x * 6.0 - elapsed * (SWIRL_TWO_PI / 30.0) + 1.5)
        - 0.04 * sin(q.x * 11.0 + elapsed * (SWIRL_TWO_PI / 45.0));
    float a2 = exp(-d2 * d2 * 24.0)
        * (0.48 + 0.30 * cos(q.x * 5.0 + elapsed * (SWIRL_TWO_PI / 36.0)));

    float d3 = (q.y - 0.16)
        - 0.10 * cos(q.x * 4.5 + elapsed * (SWIRL_TWO_PI / 36.0) + 2.8)
        - 0.05 * sin(q.x * 8.0 - elapsed * (SWIRL_TWO_PI / 20.0));
    float a3 = exp(-d3 * d3 * 26.0)
        * (0.45 + 0.28 * sin(q.x * 6.0 - elapsed * (SWIRL_TWO_PI / 45.0) + 1.0));

    return (1.0 - a1) * (1.0 - a2) * (1.0 - a3);
}

float evalBackgroundInv(int shape, vec2 p, float elapsed) {
    if (shape == 1) {
        return evalShapeSpiral(p, elapsed);
    } else if (shape == 2) {
        return evalShapeWarped(p, elapsed);
    } else if (shape == 3) {
        return evalShapeMoire(p, elapsed);
    } else if (shape == 4) {
        return evalShapeMetaballs(p, elapsed);
    } else if (shape == 5) {
        return evalShapeAurora(p, elapsed);
    }
    return evalShapeSwirl(p, elapsed);
}

vec3 evalSwirl(
    vec2 uvTopDown,
    vec2 resIn,
    float elapsedIn,
    float pixelSize,
    float maxDim,
    vec2 pointerTopDown,
    float orbAlpha,
    vec3 colorFrom,
    vec3 colorTo,
    int shape,
    out vec2 snappedUv,
    out vec2 vResOut
) {
    vec2 res = max(resIn, SWIRL_CAST2(1.0));
    float safePixelSize = max(pixelSize, 1.0);
    float safeMaxDim = max(maxDim, SWIRL_MIN_DIM);
    float scale = min(1.0 / safePixelSize, safeMaxDim / max(res.x, res.y));
    vec2 vRes = max(SWIRL_CAST2(SWIRL_MIN_DIM), floor(res * scale + SWIRL_CAST2(0.5)));
    vResOut = vRes;

    vec2 clampedUv = clamp(uvTopDown, SWIRL_CAST2(0.0), SWIRL_CAST2(1.0));
    vec2 cell = clamp(floor(clampedUv * vRes), SWIRL_CAST2(0.0), vRes - SWIRL_CAST2(1.0));
    snappedUv = (cell + SWIRL_CAST2(0.5)) / vRes;

    float vmax = max(vRes.x, vRes.y);
    vec2 aspectScale = vRes / vmax;
    vec2 p = (snappedUv - SWIRL_CAST2(0.5)) * aspectScale;

    float elapsed = swirlMod1(elapsedIn, SWIRL_LOOP_PERIOD);
    float invBg = evalBackgroundInv(shape, p, elapsed);

    // Layer 4 (pointer/touch Gaussian orb)
    float mouseStrength = 0.65 * clamp(orbAlpha, 0.0, 1.0);
    float l4 = 0.0;
    if (mouseStrength > 0.002) {
        vec2 mp = (pointerTopDown - SWIRL_CAST2(0.5)) * aspectScale;
        vec2 dm = p - mp;
        l4 = exp(-dot(dm, dm) * SWIRL_INV_TWO_ORB_SIGMA_SQ) * mouseStrength;
    }

    float raw = 1.0 - invBg * (1.0 - l4);
    float norm = clamp((raw - 0.12) / 0.76, 0.0, 1.0);

    float bayerVal = bayer4(cell);
    float offset = ((bayerVal + 0.5) / 16.0 - 0.5) * SWIRL_DITHER_SPREAD;
    float band = clamp(floor(norm * 3.0 + 0.5 + offset), 0.0, 3.0);
    return mix(colorTo, colorFrom, band / 3.0);
}

vec3 compositeLogo(
    vec3 baseCol,
    vec2 uvTopDown,
    vec2 snappedUv,
    vec2 resIn,
    vec2 vRes,
    int slot,
    int posMode,
    float scale,
    float opacity,
    int pixelated
) {
    // Uniform early return: zero texture fetches when logo is disabled or invisible.
    if (slot < 0 || slot > 11 || opacity <= 0.001) {
        return baseCol;
    }

    vec4 slotUvRect = SWIRL_CAST4(0.0);
    float slotAspect = 1.0;
    getAtlasSlot(slot, slotUvRect, slotAspect);

    vec2 res = max(resIn, SWIRL_CAST2(1.0));
    float minDim = min(res.x, res.y);
    float safeScale = clamp(scale, 0.15, 0.75);
    float margin = 0.06 * minDim;
    float safeAspect = max(slotAspect, 0.01);

    float boxW = 0.0;
    float boxH = 0.0;
    if (slot >= 4) {
        // Horizontal logo with text (PL or EN)
        boxW = safeScale * res.x;
        boxH = boxW / safeAspect;
        float maxH = 0.72 * res.y;
        if (boxH > maxH) {
            boxH = maxH;
            boxW = boxH * safeAspect;
        }
        float maxW = res.x - 2.0 * margin;
        if (maxW > 1.0 && boxW > maxW) {
            boxW = maxW;
            boxH = boxW / safeAspect;
        }
    } else {
        // 1:1 sygnet
        boxW = safeScale * minDim;
        boxH = boxW / safeAspect;
    }

    vec2 boxSize = vec2(max(boxW, 1.0), max(boxH, 1.0));
    vec2 boxOrigin = 0.5 * (res - boxSize);
    if (posMode == 1) {
        boxOrigin = vec2(res.x - margin - boxSize.x, res.y - margin - boxSize.y);
    } else if (posMode == 2) {
        boxOrigin = vec2(margin, res.y - margin - boxSize.y);
    } else if (posMode == 3) {
        boxOrigin = vec2(res.x - margin - boxSize.x, margin);
    } else if (posMode == 4) {
        boxOrigin = vec2(margin, margin);
    }

    vec2 sampleScreenUv = (pixelated != 0) ? snappedUv : uvTopDown;
    vec2 fragPx = sampleScreenUv * res;
    vec2 localUv = (fragPx - boxOrigin) / boxSize;
    bool inside = (localUv.x >= 0.0 && localUv.x <= 1.0 && localUv.y >= 0.0 && localUv.y <= 1.0);

    // Sample unconditionally in uniform control flow before checking `inside` to avoid
    // DX11 HLSL X4121 gradient-in-varying-flow-control and 2x2 quad edge mip artifacts.
    vec2 clampedLocal = clamp(localUv, SWIRL_CAST2(0.0), SWIRL_CAST2(1.0));
    vec2 atlasUv = mix(slotUvRect.xy, slotUvRect.zw, clampedLocal);

    float mask = 0.0;
    if (pixelated != 0) {
        // Explicit uniform LOD from atlas slot texels vs virtual logo box size so
        // virtual-cell seams never trigger discontinuous implicit dFdx/dFdy mip levels.
        vec2 slotTexels = (slotUvRect.zw - slotUvRect.xy) * SWIRL_ATLAS_SIZE;
        vec2 virtualBox = max(boxSize * (max(vRes, SWIRL_CAST2(1.0)) / res), SWIRL_CAST2(1.0));
        float texelsPerCell = max(slotTexels.x / virtualBox.x, slotTexels.y / virtualBox.y);
        float pixLod = clamp(log2(max(texelsPerCell, 1.0)), 0.0, 4.0);
        mask = SWIRL_SAMPLE_ATLAS_LOD(atlasUv, pixLod);
    } else {
        mask = SWIRL_SAMPLE_ATLAS(atlasUv);
    }

    if (!inside) {
        return baseCol;
    }

    return mix(baseCol, SWIRL_CAST3(1.0), mask * clamp(opacity, 0.0, 1.0));
}
