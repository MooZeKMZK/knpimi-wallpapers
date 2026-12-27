// Canonical swirl + monochrome logo compositing core.
// Shared between Linux GLES 3.00 and Wallpaper Engine (HLSL / Android GLES 3.0).
// Required target preamble macros:
//   SWIRL_FRAC(x), SWIRL_ATAN2(y, x), SWIRL_CAST2(x), SWIRL_CAST3(x), SWIRL_CAST4(x),
//   SWIRL_SAMPLE_ATLAS(uv)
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
    out vec2 snappedUv
) {
    vec2 res = max(resIn, SWIRL_CAST2(1.0));
    float safePixelSize = max(pixelSize, 1.0);
    float safeMaxDim = max(maxDim, SWIRL_MIN_DIM);
    float scale = min(1.0 / safePixelSize, safeMaxDim / max(res.x, res.y));
    vec2 vRes = max(SWIRL_CAST2(SWIRL_MIN_DIM), floor(res * scale + SWIRL_CAST2(0.5)));

    vec2 clampedUv = clamp(uvTopDown, SWIRL_CAST2(0.0), SWIRL_CAST2(1.0));
    vec2 cell = clamp(floor(clampedUv * vRes), SWIRL_CAST2(0.0), vRes - SWIRL_CAST2(1.0));
    snappedUv = (cell + SWIRL_CAST2(0.5)) / vRes;

    float vmax = max(vRes.x, vRes.y);
    vec2 aspectScale = vRes / vmax;
    vec2 p = (snappedUv - SWIRL_CAST2(0.5)) * aspectScale;
    float px = p.x;
    float py = p.y;

    float elapsed = swirlMod1(elapsedIn, SWIRL_LOOP_PERIOD);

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

    // Layer 4 (pointer/touch Gaussian orb)
    float mouseStrength = 0.65 * clamp(orbAlpha, 0.0, 1.0);
    float l4 = 0.0;
    if (mouseStrength > 0.002) {
        vec2 mp = (pointerTopDown - SWIRL_CAST2(0.5)) * aspectScale;
        vec2 dm = p - mp;
        l4 = exp(-dot(dm, dm) * SWIRL_INV_TWO_ORB_SIGMA_SQ) * mouseStrength;
    }

    float raw = 1.0 - (1.0 - l1) * (1.0 - l2) * (1.0 - l3) * (1.0 - l4);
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
    int slot,
    int posMode,
    float scale,
    float opacity,
    int pixelated
) {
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

    if (localUv.x < 0.0 || localUv.x > 1.0 || localUv.y < 0.0 || localUv.y > 1.0) {
        return baseCol;
    }

    vec2 atlasUv = mix(slotUvRect.xy, slotUvRect.zw, localUv);
    float mask = SWIRL_SAMPLE_ATLAS(atlasUv);
    return mix(baseCol, SWIRL_CAST3(1.0), mask * clamp(opacity, 0.0, 1.0));
}
