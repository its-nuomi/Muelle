// Photorealistic WebGL2 Wildflower Meadow renderer for the Hero backdrop.
// Renders 5 instanced opaque depth-tested pipelines over a transparent canvas
// so the meadow blends seamlessly with both light and dark site themes.

type Rng = () => number;

interface MeshData {
  vertices: Float32Array;
  indices: Uint16Array;
}

interface AttribSpec {
  loc: number;
  size: number;
  offset: number;
}

interface Pipeline {
  program: WebGLProgram;
  vao: WebGLVertexArrayObject;
  vbo: WebGLBuffer;
  ibo: WebGLBuffer;
  instVbo: WebGLBuffer;
  indexCount: number;
  instanceCount: number;
  uTime: WebGLUniformLocation | null;
  uAspect: WebGLUniformLocation | null;
  uGeoScale: WebGLUniformLocation | null;
  uWindAmp: WebGLUniformLocation | null;
}

interface MeadowSceneData {
  grassData: Float32Array;
  grassCount: number;
  spikeData: Float32Array;
  spikeCount: number;
  leafData: Float32Array;
  leafCount: number;
  petalData: Float32Array;
  petalCount: number;
  discData: Float32Array;
  discCount: number;
}

// =========================================================================
// 1. DETERMINISTIC PRNG (Mulberry32) & MATH UTILITIES
// =========================================================================

function createPRNG(seed: number): Rng {
  let a = seed >>> 0;
  return function rand() {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const randRange = (rng: Rng, min: number, max: number): number => min + (max - min) * rng();
const clamp = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v);

/**
 * Meadow upper silhouette height profile: taller on the left and right edges,
 * with a gentle valley in the center so it frames the hero mockup naturally.
 */
function getMeadowCrest(x: number): number {
  const leftRise = 0.095 * Math.exp(-Math.pow((x - 0.14) / 0.24, 2));
  const rightRise = 0.085 * Math.exp(-Math.pow((x - 0.86) / 0.24, 2));
  const centerDip = -0.045 * Math.exp(-Math.pow((x - 0.49) / 0.2, 2));
  const organicRipple =
    0.018 * Math.sin(x * 19.0 + 0.5) +
    0.012 * Math.sin(x * 37.0 - 1.2) +
    0.008 * Math.cos(x * 61.0 + 2.1);
  return clamp(0.455 + leftRise + rightRise + centerDip + organicRipple, 0.36, 0.62);
}

// =========================================================================
// 2. SHARED GLSL ES 3.00 SHADER CHUNKS (PROJECTION & WIND)
// =========================================================================

const COMMON_VERT_GLSL = /* glsl */ `
  uniform float uTime;
  uniform float uAspect;
  uniform float uGeoScale;
  uniform float uWindAmp;

  vec3 computeWind(vec2 anchor, float height, float v, float phase, float stiffness) {
    float spatialGust = 0.65 + 0.35 * sin(uTime * 0.42 + anchor.x * 2.9);
    float w1 = sin(uTime * 1.12 + anchor.x * 5.2 + phase * 0.35);
    float w2 = sin(uTime * 2.08 - anchor.x * 9.4 + anchor.y * 3.1 + phase) * 0.42;
    float w3 = sin(uTime * 3.65 + anchor.x * 17.5 + phase * 2.2) * 0.13;
    float windForce = (w1 + w2 + w3) * spatialGust * uWindAmp;

    float bend = v * v;
    float flex = height / max(stiffness, 0.25);
    float dx = windForce * bend * flex * 0.042;
    float dy = -0.45 * (dx * dx) / max(height, 0.06);
    float slope = (windForce * 2.0 * v * flex * 0.042) / max(height, 0.08);
    return vec3(dx, dy, slope);
  }

  vec4 worldToClip(vec3 anchor, vec2 localOffset) {
    float cx = (anchor.x - 0.5) * 2.0 + localOffset.x * (2.0 / uAspect) * uGeoScale;
    float cy = -1.0 + (anchor.y * 2.0 + localOffset.y * 2.0) * uGeoScale;
    float cz = -clamp(anchor.z, -1.0, 1.0) * 0.92;
    return vec4(cx, cy, cz, 1.0);
  }
`;

// =========================================================================
// 3. SHADER SOURCES (5 SPECIALIZED INSTANCED PIPELINES)
// =========================================================================

const GRASS_VERT = /* glsl */ `#version 300 es
  precision highp float;
  ${COMMON_VERT_GLSL}

  layout(location = 0) in vec2 aUV;
  layout(location = 1) in vec3 aBase;
  layout(location = 2) in vec4 aDim;
  layout(location = 3) in vec4 aStyle;

  out vec2 vUV;
  out float vDepth;
  out float vHue;
  out float vBright;
  out float vType;
  out float vCurveSlope;
  out float vWorldY;

  void main() {
    float v = aUV.y;
    float height = aDim.x;
    float width = aDim.y;
    float lean = aDim.z;
    float tipCurve = aDim.w;
    float bType = aStyle.z;
    float phase = aStyle.w;

    float stiffness = (bType > 0.5) ? 1.35 : 0.92;
    vec3 wind = computeWind(aBase.xy, height, v, phase, stiffness);

    float archX = lean * v + tipCurve * v * v * v + wind.x;
    float archY = height * v - 0.28 * abs(tipCurve) * v * v * v + wind.y;

    float dArchX = lean + 3.0 * tipCurve * v * v + wind.z * height * 0.5;
    float dArchY = max(height - 0.84 * abs(tipCurve) * v * v, 0.02);
    vec2 tang = normalize(vec2(dArchX, dArchY));
    vec2 norm = vec2(-tang.y, tang.x);

    float taper;
    if (bType < 0.5) {
      taper = pow(max(1.0 - v, 0.0), 0.72) * (1.0 - 0.22 * smoothstep(0.0, 0.18, v) + 0.12 * sin(v * 3.14159));
    } else {
      taper = mix(1.0, 0.42, v);
    }

    vec2 localPos = vec2(archX, archY) + norm * (aUV.x * width * 0.5 * taper);

    vUV = aUV;
    vDepth = aBase.z;
    vHue = aStyle.x;
    vBright = aStyle.y;
    vType = bType;
    vCurveSlope = tang.x;
    vWorldY = aBase.y + archY;

    gl_Position = worldToClip(aBase, localPos);
  }
`;

const GRASS_FRAG = /* glsl */ `#version 300 es
  precision highp float;

  in vec2 vUV;
  in float vDepth;
  in float vHue;
  in float vBright;
  in float vType;
  in float vCurveSlope;
  in float vWorldY;

  out vec4 fragColor;

  void main() {
    float u = vUV.x;
    float v = vUV.y;

    float edgeDist = 1.0 - abs(u);
    float fw = max(fwidth(edgeDist), 0.02);
    float alpha = smoothstep(0.0, fw * 1.4, edgeDist);
    if (alpha < 0.05) discard;

    float midrib = exp(-abs(u) * 9.0);
    float fibers = 0.5 + 0.5 * sin(u * 26.0 + vHue * 12.0) * 0.4 + 0.5 * sin(u * 52.0) * 0.25;

    vec3 deepShadow = vec3(0.031, 0.102, 0.012);
    vec3 midGreen   = vec3(0.239, 0.541, 0.078);
    vec3 lushGreen  = vec3(0.302, 0.639, 0.102);
    vec3 sunlitTip  = vec3(0.624, 0.890, 0.133);
    vec3 backlit    = vec3(0.769, 0.941, 0.259);

    if (vType > 1.5) {
      lushGreen = vec3(0.42, 0.56, 0.14);
      sunlitTip = vec3(0.76, 0.78, 0.36);
    }

    vec3 baseCol = mix(midGreen, lushGreen, clamp(0.5 + vHue * 0.5, 0.0, 1.0));
    baseCol = mix(baseCol, sunlitTip, smoothstep(0.32, 0.96, v) * (0.55 + 0.35 * vBright));

    float depthAO = smoothstep(-1.0, 0.65, vDepth);
    float rootAO = smoothstep(0.0, 0.42, v);
    float heightLight = smoothstep(0.06, 0.48, vWorldY);
    float ao = mix(0.14, 1.0, rootAO * (0.35 + 0.65 * depthAO) * (0.45 + 0.55 * heightLight));

    vec3 col = mix(deepShadow, baseCol, ao);

    col *= (0.88 + 0.18 * fibers);
    col += vec3(0.08, 0.14, 0.02) * midrib * ao * vBright;

    float edgeRim = pow(abs(u), 2.4) * smoothstep(0.25, 0.92, v);
    col = mix(col, backlit, edgeRim * 0.42 * vBright * depthAO);

    float spec = pow(clamp(1.0 - abs(vCurveSlope - 0.38) * 1.9, 0.0, 1.0), 6.0)
               * smoothstep(0.25, 0.85, v) * (0.4 + 0.6 * midrib) * depthAO;
    col += vec3(0.78, 0.95, 0.35) * spec * 0.38 * vBright;

    float tipHighlight = smoothstep(0.86, 1.0, v) * (0.3 + 0.4 * vBright);
    col = mix(col, vec3(0.82, 0.93, 0.32), tipHighlight * 0.35);

    fragColor = vec4(col, 1.0);
  }
`;

const SPIKELET_VERT = /* glsl */ `#version 300 es
  precision highp float;
  ${COMMON_VERT_GLSL}

  layout(location = 0) in vec2 aUV;
  layout(location = 1) in vec4 aCulmBase;
  layout(location = 2) in vec4 aCulmCurve;
  layout(location = 3) in vec4 aSpike;

  out vec2 vUV;
  out float vShade;

  void main() {
    float vAttach = aCulmCurve.w;
    float h = aCulmBase.w;
    float lean = aCulmCurve.x;
    float tipCurve = aCulmCurve.y;
    float phase = aCulmCurve.z;

    vec3 wind = computeWind(aCulmBase.xy, h, vAttach, phase, 1.35);
    float ax = lean * vAttach + tipCurve * vAttach * vAttach * vAttach + wind.x;
    float ay = h * vAttach - 0.28 * abs(tipCurve) * vAttach * vAttach * vAttach + wind.y;

    float ang = aSpike.x + wind.z * 0.65;
    float c = cos(ang);
    float s = sin(ang);
    float taper = sin(aUV.y * 3.14159) * (1.0 - 0.25 * aUV.y);
    vec2 p = vec2(aUV.x * aSpike.z * taper, aUV.y * aSpike.y);
    vec2 rotP = vec2(p.x * c - p.y * s, p.x * s + p.y * c);

    vUV = aUV;
    vShade = aSpike.w;
    gl_Position = worldToClip(aCulmBase.xyz, vec2(ax, ay) + rotP);
  }
`;

const SPIKELET_FRAG = /* glsl */ `#version 300 es
  precision highp float;
  in vec2 vUV;
  in float vShade;
  out vec4 fragColor;

  void main() {
    float edge = 1.0 - abs(vUV.x);
    if (edge < 0.05) discard;
    vec3 darkOlive = vec3(0.45, 0.52, 0.14);
    vec3 goldOlive = vec3(0.784, 0.800, 0.384);
    vec3 brightTip = vec3(0.878, 0.871, 0.525);
    vec3 col = mix(darkOlive, goldOlive, smoothstep(0.0, 0.7, vUV.y) * vShade);
    col = mix(col, brightTip, smoothstep(0.65, 1.0, vUV.y) * 0.75);
    col *= (0.78 + 0.28 * edge);
    fragColor = vec4(col, 1.0);
  }
`;

const LEAF_VERT = /* glsl */ `#version 300 es
  precision highp float;
  ${COMMON_VERT_GLSL}

  layout(location = 0) in vec2 aUV;
  layout(location = 1) in vec4 aPos;
  layout(location = 2) in vec4 aGeom;
  layout(location = 3) in vec4 aStyle;

  out vec2 vUV;
  out float vType;
  out float vBright;
  out float vHue;
  out float vDepth;
  out float vTilt;

  void main() {
    float h = aStyle.w;
    vec3 wind = computeWind(aPos.xy, h, 1.0, aStyle.z, 1.25);

    float ang = aGeom.y + wind.z * 0.45;
    float c = cos(ang);
    float s = sin(ang);

    vec2 local = vec2(aUV.x * aPos.w, (aUV.y - 0.15) * aGeom.x);
    local.y *= aGeom.z;
    vec2 rot = vec2(local.x * c - local.y * s, local.x * s + local.y * c);

    vUV = aUV;
    vType = aGeom.w;
    vBright = aStyle.x;
    vHue = aStyle.y;
    vDepth = aPos.z;
    vTilt = aGeom.z;

    gl_Position = worldToClip(aPos.xyz, rot + wind.xy);
  }
`;

const LEAF_FRAG = /* glsl */ `#version 300 es
  precision highp float;

  in vec2 vUV;
  in float vType;
  in float vBright;
  in float vHue;
  in float vDepth;
  in float vTilt;

  out vec4 fragColor;

  void main() {
    vec2 p = vec2(vUV.x, vUV.y * 2.0 - 1.0);
    float r, mask, vein;

    if (vType < 0.5) {
      vec2 q = vec2(p.x * 1.08, p.y - 0.08 * p.x * p.x);
      r = length(q);
      float notch = smoothstep(0.65, 1.0, p.y) * exp(-abs(p.x) * 6.5) * 0.08;
      mask = 0.94 - notch - r;
      float midrib = exp(-abs(p.x) * 14.0) * smoothstep(-0.85, 0.75, p.y);
      float sideVeins = pow(0.5 + 0.5 * sin((p.y * 10.0 - abs(p.x) * 9.0)), 6.0) * 0.25;
      float chevron = exp(-pow(abs(p.y - 0.05 + abs(p.x) * 0.45) * 9.0, 2.0)) * 0.22;
      vein = midrib * 0.45 + sideVeins + chevron;
    } else {
      vec2 q = p;
      float ang = atan(q.x, q.y);
      float scollop = 0.032 * sin(ang * 14.0);
      float baseNotch = exp(-abs(q.x) * 4.5) * smoothstep(0.0, -0.95, q.y) * 0.42;
      r = length(vec2(q.x * 1.02, q.y * 1.05));
      mask = 0.92 + scollop - baseNotch - r;
      float radVein = pow(0.5 + 0.5 * cos(ang * 9.0), 10.0) * smoothstep(0.1, 0.85, r);
      float fineNet = 0.5 + 0.5 * sin(q.x * 28.0) * sin(q.y * 28.0);
      vein = radVein * 0.55 + fineNet * 0.08;
    }

    if (mask < 0.0) discard;

    vec3 darkLeaf   = vec3(0.09, 0.27, 0.04);
    vec3 midLeaf    = vec3(0.27, 0.56, 0.11);
    vec3 brightLeaf = vec3(0.56, 0.80, 0.18);
    vec3 rimGlow    = vec3(0.76, 0.93, 0.28);

    float depthLight = smoothstep(-0.9, 0.7, vDepth);
    float topLight = smoothstep(-0.7, 0.85, p.y) * 0.65 + 0.35;
    float grad = clamp(topLight * vBright * (0.45 + 0.55 * depthLight), 0.0, 1.0);

    vec3 col = mix(darkLeaf, midLeaf, smoothstep(0.0, 0.55, grad));
    col = mix(col, brightLeaf, smoothstep(0.45, 1.0, grad));

    col.r *= (1.0 + vHue * 0.12);
    col.g *= (1.0 + vHue * 0.06);

    col += vec3(0.14, 0.20, 0.04) * vein * (0.5 + 0.5 * grad);
    float margin = smoothstep(0.18, 0.0, mask);
    col = mix(col, rimGlow, margin * 0.48 * vBright * depthLight);

    float spec = exp(-length(p - vec2(0.22, 0.32)) * 2.4) * 0.24 * vBright * depthLight;
    col += vec3(0.75, 0.88, 0.55) * spec;

    fragColor = vec4(col, 1.0);
  }
`;

const PETAL_VERT = /* glsl */ `#version 300 es
  precision highp float;
  ${COMMON_VERT_GLSL}

  layout(location = 0) in vec2 aUV;
  layout(location = 1) in vec4 aStemAnchor;
  layout(location = 2) in vec4 aStemCurve;
  layout(location = 3) in vec4 aPetalLocal;
  layout(location = 4) in vec4 aPetalStyle;

  out vec2 vUV;
  out float vSpecies;
  out float vShade;
  out float vRadialSin;
  out float vRadialCos;
  out float vElev;

  void main() {
    float u = aUV.x;
    float v = aUV.y;
    float h = aStemAnchor.w;
    float lean = aStemCurve.x;
    float phase = aStemCurve.y;
    float stiff = aStemCurve.z;

    vec3 wind = computeWind(aStemAnchor.xy, h, 1.0, phase, stiff);
    vec2 tipOffset = vec2(lean + wind.x, h + wind.y);

    float ang = aPetalLocal.x + wind.z * 0.45;
    float len = aPetalLocal.y;
    float wid = aPetalLocal.z;
    float elev = aPetalLocal.w;
    float species = aPetalStyle.x;
    float baseR = aPetalStyle.w;

    float r = baseR + v * len;
    float droop = 0.0;
    float widthProfile = 1.0;

    if (species < 0.5) {
      droop = -0.18 * v * v * len + sin(v * 3.14159) * 0.06 * len;
      widthProfile = sin(pow(v, 0.65) * 3.14159) * (0.85 + 0.15 * (1.0 - v));
    } else if (species < 1.5) {
      droop = (elev * v - 0.25 * v * v) * len;
      widthProfile = mix(0.65, 1.0, smoothstep(0.0, 0.35, v)) * (1.0 - 0.25 * smoothstep(0.8, 1.0, v));
    } else if (species < 2.5) {
      droop = (elev * v + 0.12 * v * v) * len;
      widthProfile = mix(0.55, 1.05, sin(v * 2.5)) * (1.0 - 0.55 * smoothstep(0.65, 1.0, v));
    } else if (species < 3.5) {
      droop = (elev * v - 0.12 * v * v) * len;
      widthProfile = sin(pow(v, 0.55) * 3.14159);
    } else {
      droop = (elev * v - 0.32 * v * v) * len;
      widthProfile = (1.0 - v * 0.82);
    }

    float ca = cos(ang);
    float sa = sin(ang);

    vec3 p3 = vec3(
      ca * r - sa * (u * wid * 0.5 * widthProfile),
      sa * r + ca * (u * wid * 0.5 * widthProfile),
      droop + (1.0 - u * u) * 0.004
    );

    float tx = aStemCurve.w;
    float ty = aPetalStyle.z;
    float ctx = cos(tx), stx = sin(tx);
    vec3 pPitch = vec3(p3.x, p3.y * ctx - p3.z * stx, p3.y * stx + p3.z * ctx);
    float cty = cos(ty), sty = sin(ty);
    vec3 pRot = vec3(pPitch.x * cty + pPitch.z * sty, pPitch.y, -pPitch.x * sty + pPitch.z * cty);

    vec3 anchorWithZ = vec3(aStemAnchor.x, aStemAnchor.y, clamp(aStemAnchor.z + pRot.z * 0.45, -0.99, 0.99));

    vUV = aUV;
    vSpecies = species;
    vShade = aPetalStyle.y;
    vRadialSin = sa;
    vRadialCos = ca;
    vElev = elev;

    gl_Position = worldToClip(anchorWithZ, tipOffset + pRot.xy);
  }
`;

const PETAL_FRAG = /* glsl */ `#version 300 es
  precision highp float;

  in vec2 vUV;
  in float vSpecies;
  in float vShade;
  in float vRadialSin;
  in float vRadialCos;
  in float vElev;

  out vec4 fragColor;

  void main() {
    float u = vUV.x;
    float v = vUV.y;

    float sunDir = 0.55 + 0.45 * (vRadialCos * 0.45 + vRadialSin * 0.89);
    vec3 col;

    if (vSpecies < 0.5) {
      float notch = smoothstep(0.86, 1.0, v) * exp(-abs(u) * 5.5) * 0.14;
      if (v > 1.0 - notch) discard;
      float crease = 0.5 + 0.5 * cos(u * 6.28318);
      vec3 pureWhite  = vec3(0.99, 0.995, 1.0);
      vec3 coolShadow = vec3(0.76, 0.81, 0.86);
      vec3 baseTint   = vec3(0.84, 0.86, 0.78);
      col = mix(coolShadow, pureWhite, smoothstep(0.05, 0.55, v) * (0.65 + 0.35 * sunDir) * vShade);
      col = mix(baseTint, col, smoothstep(0.0, 0.22, v));
      col *= (0.94 + 0.06 * crease);
    } else if (vSpecies < 1.5) {
      float teeth = smoothstep(0.88, 1.0, v) * (0.06 * abs(sin(u * 9.42)));
      if (v > 1.0 - teeth) discard;
      vec3 amberCore  = vec3(0.812, 0.463, 0.0);
      vec3 goldenMid  = vec3(1.0, 0.706, 0.0);
      vec3 sunlitGold = vec3(1.0, 0.847, 0.055);
      float lit = clamp(smoothstep(0.05, 0.85, v) * vShade * (0.7 + 0.3 * sunDir), 0.0, 1.0);
      col = mix(amberCore, goldenMid, smoothstep(0.0, 0.55, lit));
      col = mix(col, sunlitGold, smoothstep(0.45, 1.0, lit));
      col *= (0.92 + 0.10 * (1.0 - abs(u)));
    } else if (vSpecies < 2.5) {
      vec3 wineCore    = vec3(0.275, 0.059, 0.180);
      vec3 magentaMid  = vec3(0.831, 0.239, 0.576);
      vec3 lavenderTip = vec3(0.973, 0.714, 0.894);
      float grad = clamp(v * 0.92 + 0.08 * sunDir, 0.0, 1.0);
      col = mix(wineCore, magentaMid, smoothstep(0.05, 0.62, grad) * vShade);
      col = mix(col, lavenderTip, smoothstep(0.58, 0.98, grad) * (0.65 + 0.35 * vShade));
      float tube = sqrt(max(1.0 - u * u * 0.75, 0.15));
      col *= (0.72 + 0.34 * tube);
    } else if (vSpecies < 3.5) {
      vec3 deepViolet  = vec3(0.196, 0.310, 0.816);
      vec3 cornflower  = vec3(0.345, 0.502, 1.0);
      vec3 periwinkle  = vec3(0.557, 0.690, 1.0);
      vec3 whiteEye    = vec3(0.94, 0.96, 1.0);
      col = mix(deepViolet, cornflower, smoothstep(0.15, 0.65, v) * vShade);
      col = mix(col, periwinkle, smoothstep(0.60, 1.0, v) * (0.6 + 0.4 * sunDir));
      float eye = smoothstep(0.30, 0.0, v) * exp(-abs(u) * 2.5);
      col = mix(col, whiteEye, eye * 0.85);
    } else {
      vec3 darkCalyx  = vec3(0.12, 0.28, 0.05);
      vec3 lightCalyx = vec3(0.38, 0.60, 0.13);
      col = mix(darkCalyx, lightCalyx, smoothstep(0.1, 0.9, v) * vShade);
    }

    fragColor = vec4(col, 1.0);
  }
`;

const DISC_VERT = /* glsl */ `#version 300 es
  precision highp float;
  ${COMMON_VERT_GLSL}

  layout(location = 0) in vec2 aUV;
  layout(location = 1) in vec4 aStemAnchor;
  layout(location = 2) in vec4 aStemCurve;
  layout(location = 3) in vec4 aDiscGeom;

  out vec2 vUV;
  out float vBright;
  out float vStyle;

  void main() {
    float h = aStemAnchor.w;
    vec3 wind = computeWind(aStemAnchor.xy, h, 1.0, aStemCurve.y, aStemCurve.z);
    vec2 tipOffset = vec2(aStemCurve.x + wind.x, h + wind.y);

    float r = aDiscGeom.x;
    float tx = aStemCurve.w;
    float ty = aDiscGeom.y;

    vec3 p3 = vec3(aUV.x * r, aUV.y * r, 0.008);
    float ctx = cos(tx), stx = sin(tx);
    vec3 pPitch = vec3(p3.x, p3.y * ctx - p3.z * stx, p3.y * stx + p3.z * ctx);
    float cty = cos(ty), sty = sin(ty);
    vec3 pRot = vec3(pPitch.x * cty + pPitch.z * sty, pPitch.y, -pPitch.x * sty + pPitch.z * cty);

    vec3 anchorZ = vec3(aStemAnchor.x, aStemAnchor.y, clamp(aStemAnchor.z + 0.015 + pRot.z * 0.45, -0.99, 0.99));

    vUV = aUV;
    vBright = aDiscGeom.z;
    vStyle = aDiscGeom.w;

    gl_Position = worldToClip(anchorZ, tipOffset + pRot.xy);
  }
`;

const DISC_FRAG = /* glsl */ `#version 300 es
  precision highp float;

  in vec2 vUV;
  in float vBright;
  in float vStyle;

  out vec4 fragColor;

  void main() {
    float r2 = dot(vUV, vUV);
    if (r2 > 1.0) discard;

    float r = sqrt(r2);
    float nz = sqrt(max(1.0 - r2, 0.0));
    vec3 N = normalize(vec3(vUV.x * 0.85, vUV.y * 0.85, nz));
    vec3 L = normalize(vec3(0.35, 0.65, 0.68));
    float diff = max(dot(N, L), 0.0);

    float ang = atan(vUV.y, vUV.x);
    float spiral1 = sin(r * 42.0 - ang * 13.0);
    float spiral2 = sin(r * 42.0 + ang * 21.0);
    float florets = smoothstep(-0.3, 0.85, spiral1 * spiral2);

    vec3 ochreRim   = vec3(0.769, 0.478, 0.0);
    vec3 brightGold = vec3(0.969, 0.761, 0.043);
    vec3 sunlitPeak = vec3(1.0, 0.90, 0.30);
    vec3 centerTint = vec3(0.68, 0.56, 0.06);

    vec3 col = mix(ochreRim, brightGold, smoothstep(0.0, 0.75, diff) * (0.75 + 0.25 * (1.0 - r)));
    col = mix(col, centerTint, smoothstep(0.28, 0.0, r) * 0.35);
    col *= (0.82 + 0.26 * florets);
    col = mix(col, sunlitPeak, pow(diff, 4.0) * florets * 0.45 * vBright);
    col = mix(col, ochreRim * 0.75, smoothstep(0.78, 1.0, r) * 0.55);

    fragColor = vec4(col, 1.0);
  }
`;

// =========================================================================
// 4. BASE MESH GENERATORS (STATIC GPU GEOMETRY)
// =========================================================================

function createRibbonMesh(segmentsY: number, segmentsX = 1): MeshData {
  const verts: number[] = [];
  const indices: number[] = [];
  for (let iy = 0; iy <= segmentsY; iy++) {
    const v = iy / segmentsY;
    for (let ix = 0; ix <= segmentsX; ix++) {
      const u = (ix / segmentsX) * 2 - 1;
      verts.push(u, v);
    }
  }
  const stride = segmentsX + 1;
  for (let iy = 0; iy < segmentsY; iy++) {
    for (let ix = 0; ix < segmentsX; ix++) {
      const a = iy * stride + ix;
      const b = a + 1;
      const c = a + stride;
      const d = c + 1;
      indices.push(a, b, c, b, d, c);
    }
  }
  return {
    vertices: new Float32Array(verts),
    indices: new Uint16Array(indices),
  };
}

function createQuadMesh(): MeshData {
  return {
    vertices: new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]),
    indices: new Uint16Array([0, 1, 2, 1, 3, 2]),
  };
}

// =========================================================================
// 5. PROCEDURAL BOTANICAL SCENE GENERATOR (DETERMINISTIC)
// =========================================================================

function buildMeadowSceneData(qualityTier: 0 | 1 | 2): MeadowSceneData {
  const rng = createPRNG(20260417);

  const grassTarget = qualityTier === 2 ? 7800 : qualityTier === 1 ? 5600 : 3800;
  const leafTarget = qualityTier === 2 ? 340 : qualityTier === 1 ? 260 : 190;

  const grassArr: number[] = [];
  const spikeArr: number[] = [];
  const leafArr: number[] = [];
  const petalArr: number[] = [];
  const discArr: number[] = [];

  const pushGrass = (
    x: number,
    y: number,
    z: number,
    h: number,
    w: number,
    lean: number,
    tipCurve: number,
    hue: number,
    bright: number,
    type: number,
    phase: number,
  ) => {
    grassArr.push(x, y, z, h, w, lean, tipCurve, hue, bright, type, phase);
  };

  // A. Dense multi-layered grass (3 depth tiers)
  for (let i = 0; i < grassTarget; i++) {
    const x = randRange(rng, -0.04, 1.04);
    const crest = getMeadowCrest(clamp(x, 0, 1));
    const tierRoll = rng();

    let z: number;
    let y: number;
    let h: number;
    let w: number;
    let lean: number;
    let tipCurve: number;
    let hue: number;
    let bright: number;

    if (tierRoll < 0.34) {
      z = randRange(rng, -0.95, -0.35);
      y = randRange(rng, -0.04, crest * 0.38);
      h = randRange(rng, 0.2, crest - y + 0.04);
      w = randRange(rng, 0.0028, 0.0052);
      lean = randRange(rng, -0.055, 0.055);
      tipCurve = randRange(rng, -0.05, 0.05);
      hue = randRange(rng, -0.7, 0.3);
      bright = randRange(rng, 0.42, 0.78);
    } else if (tierRoll < 0.78) {
      z = randRange(rng, -0.35, 0.38);
      y = randRange(rng, -0.05, crest * 0.28);
      h = randRange(rng, 0.18, crest - y + 0.06);
      w = randRange(rng, 0.0038, 0.0072);
      lean = randRange(rng, -0.085, 0.085);
      tipCurve = randRange(rng, -0.075, 0.075);
      hue = randRange(rng, -0.5, 0.85);
      bright = randRange(rng, 0.65, 1.15);
    } else {
      z = randRange(rng, 0.38, 0.92);
      y = randRange(rng, -0.06, 0.1);
      h = randRange(rng, 0.14, crest * 0.82);
      w = randRange(rng, 0.0048, 0.0095);
      lean = randRange(rng, -0.11, 0.11);
      tipCurve = randRange(rng, -0.09, 0.09);
      hue = randRange(rng, -0.4, 1.0);
      bright = randRange(rng, 0.75, 1.25);
    }

    pushGrass(x, y, z, h, w, lean, tipCurve, hue, bright, 0.0, rng() * 6.28318);
  }

  // Prominent sweeping low-arching foreground blades across bottom-left
  pushGrass(0.015, -0.01, 0.95, 0.21, 0.0105, 0.14, 0.11, 0.65, 1.22, 0.0, 0.4);
  pushGrass(0.035, -0.02, 0.93, 0.17, 0.0085, 0.12, 0.09, 0.45, 1.1, 0.0, 0.55);

  // B. Tall slender grass seedheads / culms
  const culmSpecs = [
    { x: 0.042, y: 0.02, z: 0.25, h: 0.76, lean: 0.028, tip: 0.012 },
    { x: 0.215, y: 0.04, z: 0.12, h: 0.67, lean: 0.048, tip: 0.018 },
    { x: 0.285, y: 0.03, z: 0.05, h: 0.67, lean: 0.038, tip: 0.014 },
    { x: 0.185, y: 0.08, z: -0.15, h: 0.6, lean: -0.012, tip: -0.008 },
    { x: 0.335, y: 0.06, z: -0.22, h: 0.58, lean: 0.016, tip: 0.01 },
    { x: 0.552, y: 0.04, z: -0.05, h: 0.53, lean: -0.024, tip: -0.01 },
    { x: 0.59, y: 0.05, z: -0.12, h: 0.57, lean: -0.015, tip: -0.006 },
    { x: 0.695, y: 0.04, z: -0.08, h: 0.54, lean: 0.012, tip: 0.008 },
    { x: 0.732, y: 0.05, z: 0.02, h: 0.62, lean: -0.022, tip: -0.01 },
    { x: 0.762, y: 0.04, z: -0.18, h: 0.59, lean: 0.02, tip: 0.008 },
    { x: 0.858, y: 0.02, z: 0.22, h: 0.71, lean: 0.052, tip: 0.02 },
    { x: 0.905, y: 0.06, z: -0.1, h: 0.64, lean: 0.018, tip: 0.01 },
    { x: 0.095, y: 0.05, z: -0.3, h: 0.56, lean: -0.02, tip: -0.008 },
    { x: 0.145, y: 0.05, z: -0.2, h: 0.59, lean: 0.018, tip: 0.006 },
    { x: 0.455, y: 0.04, z: -0.28, h: 0.5, lean: -0.016, tip: -0.008 },
    { x: 0.635, y: 0.05, z: -0.25, h: 0.52, lean: 0.014, tip: 0.006 },
    { x: 0.815, y: 0.04, z: -0.15, h: 0.58, lean: -0.012, tip: -0.006 },
    { x: 0.955, y: 0.04, z: -0.05, h: 0.56, lean: 0.022, tip: 0.01 },
  ];

  for (const c of culmSpecs) {
    const phase = rng() * 6.28318;
    pushGrass(c.x, c.y, c.z, c.h, 0.0038, c.lean, c.tip, 0.4, 1.05, 2.0, phase);
    const numSpikes = 14 + Math.floor(rng() * 8);
    for (let s = 0; s < numSpikes; s++) {
      const t = s / (numSpikes - 1);
      const vAttach = 0.65 + t * 0.35;
      const side = s % 2 === 0 ? 1 : -1;
      const angleOffset = side * randRange(rng, 0.18, 0.42);
      const len = randRange(rng, 0.012, 0.022) * (1.0 - 0.35 * t);
      const wid = randRange(rng, 0.0032, 0.0052);
      const shade = randRange(rng, 0.78, 1.15);
      spikeArr.push(
        c.x, c.y, c.z + 0.002, c.h,
        c.lean, c.tip, phase, vAttach,
        angleOffset, len, wid, shade,
      );
    }
  }

  // C. Broad clover & meadow leaves
  const pushLeaf = (
    x: number,
    y: number,
    z: number,
    sx: number,
    sy: number,
    rot: number,
    tiltY: number,
    type: number,
    bright: number,
    hue: number,
    phase: number,
    stemH: number,
  ) => {
    leafArr.push(x, y, z, sx, sy, rot, tiltY, type, bright, hue, phase, stemH);
  };

  const heroRightLeaves = [
    { x: 0.895, y: 0.145, z: 0.78, s: 0.044, rot: -0.35, tilt: 0.86, bright: 1.05 },
    { x: 0.945, y: 0.215, z: 0.72, s: 0.04, rot: 0.25, tilt: 0.82, bright: 1.12 },
    { x: 0.862, y: 0.265, z: 0.64, s: 0.036, rot: -0.55, tilt: 0.78, bright: 1.0 },
    { x: 0.915, y: 0.31, z: 0.58, s: 0.034, rot: 0.18, tilt: 0.8, bright: 1.08 },
    { x: 0.825, y: 0.175, z: 0.66, s: 0.035, rot: -0.2, tilt: 0.84, bright: 0.92 },
    { x: 0.975, y: 0.14, z: 0.74, s: 0.038, rot: 0.45, tilt: 0.85, bright: 0.98 },
  ];
  for (const hl of heroRightLeaves) {
    pushLeaf(
      hl.x, hl.y, hl.z, hl.s, hl.s * 1.02, hl.rot, hl.tilt, 1.0,
      hl.bright, randRange(rng, -0.1, 0.3), rng() * 6.28, hl.y + 0.08,
    );
  }

  for (let i = 0; i < leafTarget; i++) {
    const zoneRoll = rng();
    let x: number;
    let y: number;
    let z: number;
    let isRound: boolean;

    if (zoneRoll < 0.38) {
      x = randRange(rng, 0.0, 0.27);
      y = randRange(rng, 0.08, 0.44);
      z = randRange(rng, -0.15, 0.78);
      isRound = rng() < 0.28;
    } else if (zoneRoll < 0.78) {
      x = randRange(rng, 0.75, 1.01);
      y = randRange(rng, 0.05, 0.45);
      z = randRange(rng, -0.1, 0.8);
      isRound = rng() < 0.45;
    } else {
      x = randRange(rng, 0.25, 0.76);
      y = randRange(rng, 0.06, 0.34);
      z = randRange(rng, -0.35, 0.55);
      isRound = rng() < 0.18;
    }

    const phase = rng() * 6.28318;
    const bright = randRange(rng, 0.65, 1.18);
    const hue = randRange(rng, -0.3, 0.45);

    if (isRound) {
      const s = randRange(rng, 0.02, 0.036);
      pushLeaf(
        x, y, z, s, s * randRange(rng, 0.92, 1.08),
        randRange(rng, -1.2, 1.2), randRange(rng, 0.62, 0.92),
        1.0, bright, hue, phase, y + 0.05,
      );
    } else {
      const s = randRange(rng, 0.014, 0.024);
      const baseRot = randRange(rng, -0.8, 0.8);
      const tilt = randRange(rng, 0.58, 0.9);
      for (let k = -1; k <= 1; k++) {
        const lRot = baseRot + k * 1.15 + randRange(rng, -0.12, 0.12);
        pushLeaf(
          x, y, z + k * 0.003, s, s * 1.18, lRot, tilt,
          0.0, bright * (0.92 + 0.08 * k), hue, phase, y + 0.05,
        );
      }
    }
  }

  // D. Yellow dandelions (Taraxacum)
  function addDandelion(
    headX: number,
    headY: number,
    z: number,
    scale: number,
    tiltX: number,
    tiltY: number,
    lean: number,
  ) {
    const stemBaseY = Math.max(-0.02, headY - randRange(rng, 0.34, 0.56));
    const stemH = headY - stemBaseY;
    const stemBaseX = headX - lean;
    const phase = rng() * 6.28318;
    const stiff = 1.35;

    pushGrass(stemBaseX, stemBaseY, z - 0.015, stemH, 0.0052 * scale, lean, 0.0, 0.25, 0.92, 1.0, phase);

    for (let b = 0; b < 12; b++) {
      const ang = (b / 12) * 6.28318 + randRange(rng, -0.12, 0.12);
      petalArr.push(
        stemBaseX, stemBaseY, z - 0.008, stemH,
        lean, phase, stiff, tiltX,
        ang, 0.026 * scale, 0.0075 * scale, -0.55,
        4.0, randRange(rng, 0.75, 1.05), tiltY, 0.004 * scale,
      );
    }

    const rings = [
      { count: 28, len: 0.044, wid: 0.0052, elev: -0.12, baseR: 0.008, shade: 1.08 },
      { count: 26, len: 0.039, wid: 0.0048, elev: 0.14, baseR: 0.006, shade: 1.0 },
      { count: 22, len: 0.031, wid: 0.0044, elev: 0.42, baseR: 0.004, shade: 0.86 },
      { count: 16, len: 0.022, wid: 0.004, elev: 0.72, baseR: 0.001, shade: 0.68 },
    ];
    for (const ring of rings) {
      for (let p = 0; p < ring.count; p++) {
        const ang = (p / ring.count) * 6.28318 + randRange(rng, -0.09, 0.09);
        const len = ring.len * scale * randRange(rng, 0.88, 1.12);
        const wid = ring.wid * scale * randRange(rng, 0.85, 1.15);
        petalArr.push(
          stemBaseX, stemBaseY, z, stemH,
          lean, phase, stiff, tiltX,
          ang, len, wid, ring.elev + randRange(rng, -0.08, 0.08),
          1.0, ring.shade * randRange(rng, 0.9, 1.08), tiltY, ring.baseR * scale,
        );
      }
    }
  }

  addDandelion(0.105, 0.675, 0.42, 1.05, 0.78, -0.15, 0.024);
  addDandelion(0.185, 0.56, 0.36, 0.98, 0.74, 0.1, 0.012);
  addDandelion(0.2, 0.39, 0.22, 0.76, 0.82, -0.08, -0.01);
  addDandelion(0.78, 0.37, 0.18, 0.62, 0.65, 0.22, 0.008);

  // E. White oxeye daisies (Leucanthemum)
  function addDaisy(
    headX: number,
    headY: number,
    z: number,
    scale: number,
    tiltX: number,
    tiltY: number,
    lean: number,
    petalCount = 22,
  ) {
    const stemBaseY = Math.max(-0.02, headY - randRange(rng, 0.25, 0.44));
    const stemH = headY - stemBaseY;
    const stemBaseX = headX - lean;
    const phase = rng() * 6.28318;
    const stiff = 1.42;

    pushGrass(stemBaseX, stemBaseY, z - 0.015, stemH, 0.0044 * scale, lean, 0.0, 0.15, 0.88, 1.0, phase);

    const discR = 0.0155 * scale;
    for (let p = 0; p < petalCount; p++) {
      const isBack = p % 2 === 1;
      const ang = (p / petalCount) * 6.28318 + randRange(rng, -0.06, 0.06);
      const len = 0.036 * scale * randRange(rng, 0.88, 1.12);
      const wid = 0.0095 * scale * randRange(rng, 0.88, 1.12);
      petalArr.push(
        stemBaseX, stemBaseY, z - (isBack ? 0.004 : 0.0), stemH,
        lean, phase, stiff, tiltX,
        ang, len, wid, isBack ? -0.05 : 0.05,
        0.0, isBack ? randRange(rng, 0.88, 0.96) : randRange(rng, 0.96, 1.04), tiltY, discR * 0.78,
      );
    }

    discArr.push(
      stemBaseX, stemBaseY, z, stemH,
      lean, phase, stiff, tiltX,
      discR, tiltY, randRange(rng, 0.92, 1.12), 0.0,
    );
  }

  addDaisy(0.265, 0.475, 0.45, 0.96, 0.88, -0.14, 0.014, 22);
  addDaisy(0.278, 0.42, 0.28, 0.56, 0.65, 0.1, -0.008, 18);
  addDaisy(0.405, 0.405, 0.16, 0.44, 0.78, -0.08, 0.006, 16);
  addDaisy(0.49, 0.405, 0.12, 0.42, 0.62, 0.12, -0.006, 16);
  addDaisy(0.535, 0.38, 0.08, 0.36, 0.72, -0.1, 0.005, 16);
  addDaisy(0.535, 0.345, 0.1, 0.34, 0.68, 0.08, -0.005, 16);
  addDaisy(0.515, 0.26, 0.52, 0.64, 0.55, -0.12, 0.01, 18);
  addDaisy(0.59, 0.32, 0.38, 0.68, 0.78, 0.14, -0.012, 20);
  addDaisy(0.72, 0.4, 0.56, 1.12, 0.32, -0.12, 0.01, 24);
  addDaisy(0.685, 0.3, 0.62, 0.94, 0.22, 0.08, -0.008, 22);
  addDaisy(0.835, 0.6, 0.34, 0.8, 0.68, -0.18, 0.018, 16);
  addDaisy(0.812, 0.64, 0.28, 0.4, 0.75, 0.15, 0.012, 12);

  const smallWhiteBlossoms: [number, number, number, number, number][] = [
    [0.2, 0.64, 0.2, 0.38, 0.68],
    [0.71, 0.49, 0.22, 0.46, 0.72],
    [0.77, 0.5, 0.18, 0.4, 0.7],
    [0.765, 0.56, 0.14, 0.36, 0.66],
    [0.94, 0.465, 0.26, 0.44, 0.6],
  ];
  for (const [bx, by, bz, bs, bt] of smallWhiteBlossoms) {
    addDaisy(bx, by, bz, bs, bt, randRange(rng, -0.2, 0.2), randRange(rng, -0.01, 0.01), 14);
  }

  // F. Pink / magenta red clover (Trifolium pratense)
  function addPinkClover(
    headX: number,
    headY: number,
    z: number,
    scale: number,
    lean: number,
    brightBoost = 1.0,
  ) {
    const stemBaseY = Math.max(-0.02, headY - randRange(rng, 0.28, 0.48));
    const stemH = headY - stemBaseY;
    const stemBaseX = headX - lean;
    const phase = rng() * 6.28318;
    const stiff = 1.38;

    pushGrass(stemBaseX, stemBaseY, z - 0.015, stemH, 0.0052 * scale, lean, 0.0, 0.1, 0.85, 1.0, phase);

    for (let c = 0; c < 8; c++) {
      const ang = -1.57 + (c / 7 - 0.5) * 2.2;
      petalArr.push(
        stemBaseX, stemBaseY, z - 0.006, stemH,
        lean, phase, stiff, 0.25,
        ang, 0.022 * scale, 0.008 * scale, -0.45,
        4.0, randRange(rng, 0.72, 1.05), 0.0, 0.005 * scale,
      );
    }

    const numFlorets = 78;
    const goldenAngle = 2.3999632;
    for (let f = 0; f < numFlorets; f++) {
      const t = (f + 0.5) / numFlorets;
      const ang = f * goldenAngle + randRange(rng, -0.15, 0.15);
      const rNorm = Math.sqrt(t);
      const len = (0.026 + 0.012 * (1.0 - t * 0.4)) * scale * randRange(rng, 0.85, 1.15);
      const wid = 0.0062 * scale * randRange(rng, 0.85, 1.15);
      const baseR = rNorm * 0.014 * scale;
      const elev = (1.0 - t) * 0.55 - 0.15;
      const shade = (0.72 + 0.38 * (1.0 - t * 0.55)) * brightBoost * randRange(rng, 0.88, 1.12);
      const zOff = (1.0 - rNorm) * 0.012;

      petalArr.push(
        stemBaseX, stemBaseY, z + zOff, stemH,
        lean, phase, stiff, 0.28,
        ang, len, wid, elev,
        2.0, shade, 0.0, baseR,
      );
    }
  }

  addPinkClover(0.052, 0.27, 0.68, 0.96, -0.012, 1.04);
  addPinkClover(0.325, 0.325, 0.38, 0.66, 0.008, 0.9);
  addPinkClover(0.655, 0.555, 0.44, 0.92, -0.01, 1.12);
  addPinkClover(0.825, 0.37, 0.64, 1.12, 0.01, 1.06);
  addPinkClover(0.995, 0.37, 0.58, 0.88, 0.015, 1.02);

  // G. Blue / violet flower spike
  {
    const baseX = 0.39;
    const baseY = 0.08;
    const z = 0.32;
    const totalH = 0.51;
    const lean = 0.012;
    const phase = rng() * 6.28318;
    const stiff = 1.45;

    pushGrass(baseX, baseY, z - 0.01, totalH, 0.0038, lean, 0.004, -0.1, 0.85, 1.0, phase);

    const tiers = 8;
    for (let t = 0; t < tiers; t++) {
      const frac = t / (tiers - 1);
      const flY = 0.49 + frac * 0.105;
      const flH = flY - baseY;
      const flLean = lean * (flH / totalH);
      const side = (t % 2 === 0 ? 1 : -1) * randRange(rng, 0.004, 0.011) * (1.0 - frac * 0.4);
      const flScale = (1.0 - frac * 0.32) * randRange(rng, 0.88, 1.12);

      petalArr.push(
        baseX + side, baseY, z - 0.004, flH,
        flLean, phase, stiff, 0.35,
        -1.57 + side * 20.0, 0.012 * flScale, 0.0045 * flScale, -0.3,
        4.0, 0.72, 0.0, 0.0,
      );

      for (let p = 0; p < 5; p++) {
        const ang = (p / 5) * 6.28318 + t * 0.7 + randRange(rng, -0.15, 0.15);
        petalArr.push(
          baseX + side, baseY, z + 0.002, flH,
          flLean, phase, stiff, 0.35,
          ang, 0.0135 * flScale, 0.0072 * flScale, 0.12,
          3.0, randRange(rng, 0.88, 1.12), 0.0, 0.0015,
        );
      }
    }
  }

  return {
    grassData: new Float32Array(grassArr),
    grassCount: grassArr.length / 11,
    spikeData: new Float32Array(spikeArr),
    spikeCount: spikeArr.length / 12,
    leafData: new Float32Array(leafArr),
    leafCount: leafArr.length / 12,
    petalData: new Float32Array(petalArr),
    petalCount: petalArr.length / 16,
    discData: new Float32Array(discArr),
    discCount: discArr.length / 12,
  };
}

// =========================================================================
// 6. WEBGL2 ENGINE & LIFECYCLE CONTROLLER
// =========================================================================

class MeadowRenderer {
  private readonly canvas: HTMLCanvasElement;
  private gl: WebGL2RenderingContext | null = null;
  private rafId = 0;
  private isHidden = document.hidden;
  private isInView = true;
  private reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  private elapsedTime = 0;
  private lastFrameTime = 0;
  private aspect = 16 / 9;
  private geoScale = 0.85;
  private readonly qualityTier: 0 | 1 | 2;
  private readonly maxDpr: number;
  private readonly sceneData: MeadowSceneData;
  private pipelines: Pipeline[] = [];
  private resizeObserver: ResizeObserver | null = null;
  private intersectionObserver: IntersectionObserver | null = null;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;

    const cores = navigator.hardwareConcurrency || 4;
    const isMobile = /Mobi|Android|iPhone|iPad/i.test(navigator.userAgent);
    this.qualityTier = isMobile ? (cores >= 6 ? 1 : 0) : cores >= 4 ? 2 : 1;
    this.maxDpr = this.qualityTier === 2 ? 2.0 : this.qualityTier === 1 ? 1.5 : 1.25;

    this.sceneData = buildMeadowSceneData(this.qualityTier);

    if (!this.initContext()) return;
    this.bindEvents();
    this.resize();
    this.renderFrame(0);
    this.canvas.dataset.meadowReady = "true";
    this.start();
  }

  private initContext(): boolean {
    const gl = this.canvas.getContext("webgl2", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: true,
      depth: true,
      powerPreference: "high-performance",
      preserveDrawingBuffer: false,
    });
    if (!gl) return false;
    this.gl = gl;

    // Transparent clear so the meadow grows directly over light or dark page backgrounds.
    gl.clearColor(0.0, 0.0, 0.0, 0.0);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.disable(gl.BLEND);

    const built = [
      this.buildPipeline(GRASS_VERT, GRASS_FRAG, createRibbonMesh(11, 1), this.sceneData.grassData, this.sceneData.grassCount, [
        { loc: 1, size: 3, offset: 0 },
        { loc: 2, size: 4, offset: 3 },
        { loc: 3, size: 4, offset: 7 },
      ], 11),
      this.buildPipeline(SPIKELET_VERT, SPIKELET_FRAG, createRibbonMesh(3, 1), this.sceneData.spikeData, this.sceneData.spikeCount, [
        { loc: 1, size: 4, offset: 0 },
        { loc: 2, size: 4, offset: 4 },
        { loc: 3, size: 4, offset: 8 },
      ], 12),
      this.buildPipeline(LEAF_VERT, LEAF_FRAG, createRibbonMesh(3, 2), this.sceneData.leafData, this.sceneData.leafCount, [
        { loc: 1, size: 4, offset: 0 },
        { loc: 2, size: 4, offset: 4 },
        { loc: 3, size: 4, offset: 8 },
      ], 12),
      this.buildPipeline(PETAL_VERT, PETAL_FRAG, createRibbonMesh(5, 2), this.sceneData.petalData, this.sceneData.petalCount, [
        { loc: 1, size: 4, offset: 0 },
        { loc: 2, size: 4, offset: 4 },
        { loc: 3, size: 4, offset: 8 },
        { loc: 4, size: 4, offset: 12 },
      ], 16),
      this.buildPipeline(DISC_VERT, DISC_FRAG, createQuadMesh(), this.sceneData.discData, this.sceneData.discCount, [
        { loc: 1, size: 4, offset: 0 },
        { loc: 2, size: 4, offset: 4 },
        { loc: 3, size: 4, offset: 8 },
      ], 12),
    ];

    if (built.some((p) => p === null)) {
      this.pipelines = [];
      return false;
    }
    this.pipelines = built as Pipeline[];
    return true;
  }

  private compileShader(type: number, source: string): WebGLShader | null {
    const gl = this.gl;
    if (!gl) return null;
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error(gl.getShaderInfoLog(shader));
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  private buildPipeline(
    vertSrc: string,
    fragSrc: string,
    mesh: MeshData,
    instanceData: Float32Array,
    instanceCount: number,
    attribs: AttribSpec[],
    strideFloats: number,
  ): Pipeline | null {
    const gl = this.gl;
    if (!gl) return null;
    const vs = this.compileShader(gl.VERTEX_SHADER, vertSrc);
    const fs = this.compileShader(gl.FRAGMENT_SHADER, fragSrc);
    if (!vs || !fs) return null;

    const program = gl.createProgram();
    if (!program) return null;
    gl.attachShader(program, vs);
    gl.attachShader(program, fs);
    gl.linkProgram(program);
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.error(gl.getProgramInfoLog(program));
      gl.deleteProgram(program);
      return null;
    }

    const vao = gl.createVertexArray();
    const vbo = gl.createBuffer();
    const ibo = gl.createBuffer();
    const instVbo = gl.createBuffer();
    if (!vao || !vbo || !ibo || !instVbo) return null;

    gl.bindVertexArray(vao);

    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, mesh.vertices, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.STATIC_DRAW);

    gl.bindBuffer(gl.ARRAY_BUFFER, instVbo);
    gl.bufferData(gl.ARRAY_BUFFER, instanceData, gl.STATIC_DRAW);
    const strideBytes = strideFloats * 4;
    for (const attr of attribs) {
      gl.enableVertexAttribArray(attr.loc);
      gl.vertexAttribPointer(attr.loc, attr.size, gl.FLOAT, false, strideBytes, attr.offset * 4);
      gl.vertexAttribDivisor(attr.loc, 1);
    }

    gl.bindVertexArray(null);

    return {
      program,
      vao,
      vbo,
      ibo,
      instVbo,
      indexCount: mesh.indices.length,
      instanceCount,
      uTime: gl.getUniformLocation(program, "uTime"),
      uAspect: gl.getUniformLocation(program, "uAspect"),
      uGeoScale: gl.getUniformLocation(program, "uGeoScale"),
      uWindAmp: gl.getUniformLocation(program, "uWindAmp"),
    };
  }

  private resize() {
    if (!this.gl) return;
    const rect = this.canvas.getBoundingClientRect();
    const cssWidth = Math.max(1, rect.width || this.canvas.clientWidth || window.innerWidth);
    const cssHeight = Math.max(1, rect.height || this.canvas.clientHeight || window.innerHeight);
    const dpr = Math.min(window.devicePixelRatio || 1, this.maxDpr);
    const w = Math.max(1, Math.floor(cssWidth * dpr));
    const h = Math.max(1, Math.floor(cssHeight * dpr));

    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
      this.gl.viewport(0, 0, w, h);
    }

    this.aspect = w / h;
    // Frame the meadow behind the lower half of the Hero mockup across mobile,
    // laptop, and ultrawide screens without intruding on the headline above.
    this.geoScale = clamp(this.aspect / (16 / 9), 0.5, 0.92);

    if (this.reducedMotion || !this.isInView) {
      this.renderFrame(this.elapsedTime);
    }
  }

  private renderFrame(timeSec: number) {
    const gl = this.gl;
    if (!gl || gl.isContextLost()) return;

    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    const windAmp = this.reducedMotion ? 0.0 : 1.0;

    for (let i = 0; i < this.pipelines.length; i++) {
      const p = this.pipelines[i];
      gl.useProgram(p.program);
      gl.uniform1f(p.uTime, timeSec);
      gl.uniform1f(p.uAspect, this.aspect);
      gl.uniform1f(p.uGeoScale, this.geoScale);
      gl.uniform1f(p.uWindAmp, windAmp);
      gl.bindVertexArray(p.vao);
      gl.drawElementsInstanced(gl.TRIANGLES, p.indexCount, gl.UNSIGNED_SHORT, 0, p.instanceCount);
    }
  }

  private readonly loop = (now: number) => {
    if (this.isHidden || !this.isInView || this.reducedMotion) {
      this.rafId = 0;
      return;
    }
    if (this.lastFrameTime === 0) this.lastFrameTime = now;
    const dt = Math.min((now - this.lastFrameTime) * 0.001, 0.05);
    this.lastFrameTime = now;
    this.elapsedTime += dt;

    this.renderFrame(this.elapsedTime);
    this.rafId = requestAnimationFrame(this.loop);
  };

  private start() {
    if (this.reducedMotion) {
      this.renderFrame(this.elapsedTime);
      return;
    }
    if (!this.rafId && !this.isHidden && this.isInView) {
      this.lastFrameTime = 0;
      this.rafId = requestAnimationFrame(this.loop);
    }
  }

  private stop() {
    if (this.rafId) {
      cancelAnimationFrame(this.rafId);
      this.rafId = 0;
    }
  }

  private bindEvents() {
    if (typeof ResizeObserver !== "undefined") {
      this.resizeObserver = new ResizeObserver(() => this.resize());
      this.resizeObserver.observe(this.canvas);
    } else {
      window.addEventListener("resize", () => this.resize(), { passive: true });
    }

    if (typeof IntersectionObserver !== "undefined") {
      this.intersectionObserver = new IntersectionObserver(
        (entries) => {
          this.isInView = entries.some((entry) => entry.isIntersecting);
          if (this.isInView) {
            this.start();
          } else {
            this.stop();
          }
        },
        { rootMargin: "120px 0px" },
      );
      this.intersectionObserver.observe(this.canvas);
    }

    document.addEventListener("visibilitychange", () => {
      this.isHidden = document.hidden;
      if (this.isHidden) {
        this.stop();
      } else {
        this.start();
      }
    });

    const motionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onMotionChange = (e: MediaQueryListEvent) => {
      this.reducedMotion = e.matches;
      if (this.reducedMotion) {
        this.stop();
        this.renderFrame(0);
      } else {
        this.start();
      }
    };
    motionQuery.addEventListener?.("change", onMotionChange);

    this.canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.stop();
    });
    this.canvas.addEventListener("webglcontextrestored", () => {
      if (this.initContext()) {
        this.resize();
        this.start();
      }
    });
  }
}

export function initWildflowerMeadow(selector = "[data-wildflower-meadow]") {
  const canvases = document.querySelectorAll<HTMLCanvasElement>(selector);
  for (const canvas of canvases) {
    if (canvas.dataset.meadowInit === "true") continue;
    canvas.dataset.meadowInit = "true";
    new MeadowRenderer(canvas);
  }
}
