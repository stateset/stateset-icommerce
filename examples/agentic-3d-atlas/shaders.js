// Cinema-Grade GLSL ES 3.00 Shader Suite for StateSet iCommerce 3D Atlas
// Features:
//  - Cook-Torrance GGX PBR + Clearcoat Glass Lobe + Analytical Studio Softbox IBL
//  - Procedural micro-surface detail (brushed titanium, obsidian glass, gold busbars, crystal caustics)
//  - Reflective Obsidian Optical Lab Floor with fwidth-antialiased metric & polar grid + contact shadows
//  - Holographic 3D Hex-Lattice Kernel Containment Shield with dynamic impact shockwave ripple
//  - Volumetric Fiber-Optic Conduit shader with bidirectional travelling data pulses
//  - Multi-Pass HDR Post-Processing (Bright Extract + Separable 9-tap Gaussian Bloom + ACES Filmic Tone Map)

export const PBR_VERT = `#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
layout(location = 2) in vec2 aUv;

uniform mat4 uViewProj;
uniform mat4 uModel;
uniform mat3 uNormalMat;

out vec3 vWorldPos;
out vec3 vNormal;
out vec2 vUv;
out vec3 vLocalPos;

void main() {
  vec4 wp = uModel * vec4(aPos, 1.0);
  vWorldPos = wp.xyz;
  vNormal = normalize(uNormalMat * aNorm);
  vUv = aUv;
  vLocalPos = aPos;
  gl_Position = uViewProj * wp;
}
`;

export const PBR_FRAG = `#version 300 es
precision highp float;

in vec3 vWorldPos;
in vec3 vNormal;
in vec2 vUv;
in vec3 vLocalPos;

uniform vec3 uCamPos;
uniform float uTime;

// Material properties
uniform vec3 uAlbedo;
uniform float uMetalness;
uniform float uRoughness;
uniform float uClearcoat;
uniform vec3 uEmissive;
uniform float uEmissiveStrength;
uniform int uMatMode;     // 0=titanium, 1=obsidian glass, 2=optic emissive, 3=gold/copper, 4=circuit deck, 5=crystal core
uniform float uHighlight; // 0..1 hover/selection boost

// Atmosphere & dynamic lights
uniform vec3 uFogColor;
uniform vec3 uKeyColor;
uniform vec3 uRimColor;
uniform vec3 uWarmColor;
uniform vec3 uCoreColor;
uniform float uCorePulse;

out vec4 fragColor;

const float PI = 3.14159265359;

// Fast procedural hash for micro-brushed metal grain
float hash21(vec2 p) {
  p = fract(p * vec2(123.34, 456.21));
  p += dot(p, p + 45.32);
  return fract(p.x * p.y);
}

// Analytical Studio Environment Map (Softbox overhead strip + cyan rim panel + warm foundry bounce)
vec3 sampleStudioEnv(vec3 dir, float rough) {
  vec3 d = normalize(dir);
  float up = clamp(d.y * 0.5 + 0.5, 0.0, 1.0);

  // Studio base dome gradient
  vec3 zenith = uFogColor * 1.9 + vec3(0.05, 0.08, 0.13);
  vec3 horizon = uFogColor * 2.4 + vec3(0.08, 0.12, 0.18);
  vec3 nadir = uFogColor * 0.5 + vec3(0.015, 0.02, 0.03);
  vec3 env = mix(nadir, mix(horizon, zenith, smoothstep(0.45, 1.0, up)), smoothstep(0.0, 0.52, up));

  // Specular sharpness driven by roughness
  float sharpness = mix(42.0, 3.0, rough * rough);

  // Overhead precision studio softbox light bar
  vec3 boxDir = normalize(vec3(0.32, 0.91, 0.25));
  float softbox = pow(max(dot(d, boxDir), 0.0), sharpness * 0.7);
  env += uKeyColor * softbox * mix(2.4, 0.55, rough);

  // Secondary cool rim studio strip
  vec3 rimDir = normalize(vec3(-0.78, 0.35, -0.52));
  float rimStrip = pow(max(dot(d, rimDir), 0.0), sharpness * 0.55);
  env += uRimColor * rimStrip * mix(1.9, 0.45, rough);

  // Warm precision floor bounce strip
  vec3 warmDir = normalize(vec3(0.65, 0.22, 0.72));
  float warmStrip = pow(max(dot(d, warmDir), 0.0), sharpness * 0.5);
  env += uWarmColor * warmStrip * mix(1.2, 0.3, rough);

  // Crisp horizon reflection band (gives hardware-industrial edge gleam)
  float band = exp(-abs(d.y - 0.08) * mix(18.0, 3.5, rough));
  env += mix(uRimColor, uKeyColor, 0.5) * band * mix(0.48, 0.12, rough);

  return env;
}

// GGX Microfacet Distribution
float D_GGX(float NdotH, float rough) {
  float a = rough * rough;
  float a2 = a * a;
  float denom = NdotH * NdotH * (a2 - 1.0) + 1.0;
  return a2 / max(PI * denom * denom, 1e-6);
}

// Smith-Schlick Geometry
float G_SchlickGGX(float NdotV, float rough) {
  float r = rough + 1.0;
  float k = (r * r) / 8.0;
  return NdotV / max(NdotV * (1.0 - k) + k, 1e-6);
}

float G_Smith(float NdotV, float NdotL, float rough) {
  return G_SchlickGGX(NdotV, rough) * G_SchlickGGX(NdotL, rough);
}

vec3 F_Schlick(float cosTheta, vec3 F0) {
  return F0 + (1.0 - F0) * pow(clamp(1.0 - cosTheta, 0.0, 1.0), 5.0);
}

vec3 evalDirectLight(vec3 N, vec3 V, vec3 L, vec3 radiance, vec3 albedo, float metallic, float rough, vec3 F0, float clearcoat) {
  vec3 H = normalize(V + L);
  float NdotL = max(dot(N, L), 0.0);
  float NdotV = max(dot(N, V), 0.001);
  float NdotH = max(dot(N, H), 0.0);
  float HdotV = max(dot(H, V), 0.0);
  if (NdotL <= 0.0) return vec3(0.0);

  float D = D_GGX(NdotH, rough);
  float G = G_Smith(NdotV, NdotL, rough);
  vec3 F = F_Schlick(HdotV, F0);

  vec3 spec = (D * G * F) / max(4.0 * NdotV * NdotL, 1e-5);
  vec3 kD = (1.0 - F) * (1.0 - metallic);
  vec3 diffuse = kD * albedo / PI;

  // Optional glossy clearcoat layer (for obsidian glass & anodized enamel)
  vec3 ccSpec = vec3(0.0);
  if (clearcoat > 0.01) {
    float ccD = D_GGX(NdotH, 0.09);
    float ccG = G_Smith(NdotV, NdotL, 0.09);
    float ccF = 0.04 + 0.96 * pow(clamp(1.0 - HdotV, 0.0, 1.0), 5.0);
    ccSpec = vec3(ccD * ccG * ccF / max(4.0 * NdotV * NdotL, 1e-5)) * clearcoat * 0.65;
  }

  return (diffuse + spec + ccSpec) * radiance * NdotL;
}

void main() {
  vec3 N = normalize(vNormal);
  vec3 V = normalize(uCamPos - vWorldPos);

  vec3 albedo = uAlbedo;
  float metallic = uMetalness;
  float rough = clamp(uRoughness, 0.06, 0.96);
  float clearcoat = uClearcoat;
  vec3 emissive = uEmissive * uEmissiveStrength;

  // Procedural micro-surface textures by material mode
  if (uMatMode == 0) {
    // Brushed anodized titanium: fine horizontal/radial micro-grain
    float grain = sin(vLocalPos.y * 95.0 + vUv.x * 18.0) * 0.5 + 0.5;
    float micro = hash21(floor(vWorldPos.xz * 48.0 + vWorldPos.y * 48.0));
    rough = clamp(rough + (grain - 0.5) * 0.06 + (micro - 0.5) * 0.03, 0.08, 0.9);
    // Subtle precision machined panel seam line
    float seam = smoothstep(0.96, 0.995, abs(sin(vLocalPos.y * 12.0)));
    albedo *= 1.0 - seam * 0.22;
  } else if (uMatMode == 1) {
    // Smoked obsidian glass / precision server monolith
    float scan = smoothstep(0.92, 1.0, sin(vWorldPos.y * 14.0 - uTime * 1.4));
    emissive += uEmissive * scan * 0.18;
    clearcoat = max(clearcoat, 0.85);
  } else if (uMatMode == 3) {
    // Brushed architectural gold / copper busbars
    float brush = sin(vUv.x * 120.0 + vLocalPos.y * 40.0) * 0.04;
    rough = clamp(rough + brush, 0.1, 0.6);
  } else if (uMatMode == 4) {
    // Architectural Circuit Deck: glowing etched micro-traces
    vec2 g = abs(fract(vWorldPos.xz * 1.6 - 0.5) - 0.5);
    float trace = 1.0 - smoothstep(0.015, 0.04, min(g.x, g.y));
    float pulse = 0.55 + 0.45 * sin(length(vWorldPos.xz) * 1.5 - uTime * 2.2);
    emissive += uEmissive * trace * pulse * 0.42;
  } else if (uMatMode == 5) {
    // Faceted Crystalline Engine Core: internal volumetric caustics + strong Fresnel refraction look
    float fres = pow(1.0 - max(dot(N, V), 0.0), 2.6);
    float caustic = 0.5 + 0.5 * sin(vLocalPos.y * 8.0 + uTime * 2.6) * cos(vLocalPos.x * 7.0 - uTime * 1.9);
    emissive += uEmissive * (0.45 + fres * 2.1 + caustic * 0.55) * uCorePulse;
    clearcoat = 1.0;
  }

  vec3 F0 = mix(vec3(0.04), albedo, metallic);

  // 1. Key directional studio light
  vec3 L1 = normalize(vec3(0.55, 0.82, 0.48));
  vec3 Lo = evalDirectLight(N, V, L1, uKeyColor * 2.15, albedo, metallic, rough, F0, clearcoat);

  // 2. Rim accent light
  vec3 L2 = normalize(vec3(-0.72, 0.42, -0.58));
  Lo += evalDirectLight(N, V, L2, uRimColor * 1.55, albedo, metallic, rough, F0, clearcoat);

  // 3. Warm fill light
  vec3 L3 = normalize(vec3(0.62, 0.25, -0.74));
  Lo += evalDirectLight(N, V, L3, uWarmColor * 0.85, albedo, metallic, rough, F0, clearcoat);

  // 4. Dynamic Point Light emitted by the Central Kernel Core (illuminates all 6 surrounding towers!)
  vec3 corePos = vec3(0.0, 3.1, 0.0);
  vec3 toCore = corePos - vWorldPos;
  float coreDist = length(toCore);
  if (coreDist > 0.2) {
    vec3 Lc = toCore / coreDist;
    float atten = 1.0 / (1.0 + 0.045 * coreDist + 0.012 * coreDist * coreDist);
    Lo += evalDirectLight(N, V, Lc, uCoreColor * 3.8 * uCorePulse * atten, albedo, metallic, rough, F0, clearcoat);
  }

  // 5. Analytical Studio IBL (Specular + Diffuse)
  vec3 R = reflect(-V, N);
  float NdotV = max(dot(N, V), 0.0);
  vec3 F_ibl = F_Schlick(NdotV, F0);
  vec3 envSpec = sampleStudioEnv(R, rough);
  vec3 envDiff = sampleStudioEnv(N, 0.92);
  vec3 kD_ibl = (1.0 - F_ibl) * (1.0 - metallic);
  vec3 ibl = kD_ibl * albedo * envDiff * 0.55 + envSpec * F_ibl * mix(1.1, 0.32, rough);

  // Clearcoat IBL crisp reflection
  if (clearcoat > 0.01) {
    float ccF = 0.04 + 0.96 * pow(1.0 - NdotV, 5.0);
    ibl += sampleStudioEnv(R, 0.07) * ccF * clearcoat * 0.65;
  }

  // Soft Ground-Plane Contact Ambient Occlusion (grounds monuments physically onto the floor)
  float groundAO = smoothstep(-0.08, 0.85, vWorldPos.y);
  float ao = mix(0.46, 1.0, groundAO);

  vec3 color = (Lo + ibl) * ao + emissive;

  // Interactive Hover / Selected Fresnel Rim Highlight
  if (uHighlight > 0.005) {
    float rim = pow(1.0 - NdotV, 2.5);
    color += (uEmissive + vec3(0.18, 0.65, 0.95)) * (0.14 + rim * 1.15) * uHighlight;
  }

  // Subtle Exponential Distance Atmospheric Depth Fog
  float dist = length(uCamPos - vWorldPos);
  float fogFactor = 1.0 - exp(-pow(dist * 0.0185, 2.0));
  color = mix(color, uFogColor, clamp(fogFactor, 0.0, 0.92));

  fragColor = vec4(color, 1.0);
}
`;

export const FLOOR_VERT = `#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
layout(location = 2) in vec2 aUv;

uniform mat4 uViewProj;
uniform mat4 uModel;

out vec3 vWorldPos;

void main() {
  vec4 wp = uModel * vec4(aPos, 1.0);
  vWorldPos = wp.xyz;
  gl_Position = uViewProj * wp;
}
`;

export const FLOOR_FRAG = `#version 300 es
precision highp float;

in vec3 vWorldPos;

uniform vec3 uCamPos;
uniform float uTime;
uniform vec3 uFogColor;
uniform vec3 uGridColor;
uniform vec3 uCoreColor;
uniform float uCorePulse;
uniform vec3 uTowerPos[7];
uniform vec3 uTowerColor[7];

out vec4 fragColor;

// Crisp fwidth-antialiased grid line helper (zero moire aliasing at oblique angles!)
float gridLine(vec2 coord, float scale, float width) {
  vec2 p = coord / scale;
  vec2 g = abs(fract(p - 0.5) - 0.5) / max(fwidth(p), vec2(1e-4));
  float line = min(g.x, g.y);
  return 1.0 - min(line / width, 1.0);
}

void main() {
  vec2 xz = vWorldPos.xz;
  float r = length(xz);
  vec3 V = normalize(uCamPos - vWorldPos);
  vec3 N = vec3(0.0, 1.0, 0.0);
  float NdotV = max(dot(N, V), 0.001);
  float fresnel = 0.03 + 0.97 * pow(1.0 - NdotV, 4.0);

  // Dark brushed obsidian laboratory floor base
  vec3 base = uFogColor * 0.65 + vec3(0.010, 0.014, 0.022);

  // Subtle radial brushed slate sheen
  float radialBrush = 0.5 + 0.5 * sin(r * 16.0);
  base += vec3(0.004, 0.006, 0.010) * radialBrush * fresnel;

  // Dual-scale metric grid (1m fine + 4m architectural major)
  float gFine = gridLine(xz, 1.0, 0.9) * 0.22;
  float gMajor = gridLine(xz, 4.0, 1.25) * 0.52;
  float gridFade = exp(-r * 0.042);

  // Concentric precision telemetry rings at Audit Ring (4.55m), Tower Ring (9.2m), and Outer Perimeter (15.0m)
  float ringAudit = exp(-abs(r - 4.55) * 14.0) * 0.75;
  float ringTower = exp(-abs(r - 9.2) * 9.0) * 0.85;
  float ringOuter = exp(-abs(r - 15.0) * 7.0) * 0.40;
  float scanWave = exp(-abs(r - mod(uTime * 3.2, 22.0)) * 2.2) * 0.28 * gridFade;

  // 6 Radial spoke telemetry lines connecting center to the 6 towers
  float angle = atan(xz.y, xz.x);
  float spokeAngle = abs(sin((angle + 1.5707963) * 3.0));
  float spoke = (1.0 - smoothstep(0.0, 0.014 / max(r * 0.12, 0.25), spokeAngle)) * smoothstep(2.6, 4.0, r) * smoothstep(13.0, 10.6, r);

  vec3 gridGlow = uGridColor * ((gFine + gMajor) * gridFade + ringOuter * 0.65 + spoke * 0.45);
  gridGlow += uCoreColor * (ringAudit * 0.85 + ringTower * 0.55 + scanWave) * uCorePulse;

  // Soft Contact Shadows & Colored Specular Floor Reflections under all 7 Architectural Monuments!
  float shadow = 1.0;
  vec3 reflectionGlow = vec3(0.0);

  for (int i = 0; i < 7; i++) {
    vec2 d = xz - uTowerPos[i].xz;
    float dist = length(d);
    float rad = (i == 0) ? 3.2 : 2.15;

    // Contact AO shadow directly underneath each monument
    float s = smoothstep(rad * 0.45, rad * 1.45, dist);
    shadow *= mix(0.28, 1.0, s);

    // Anisotropic luminous floor pool reflection around each monument
    float pool = exp(-dist * dist / (rad * rad * (i == 0 ? 4.2 : 2.6)));
    float specBoost = 0.35 + fresnel * 1.45;
    float intensity = (i == 0) ? 0.62 * uCorePulse : 0.28;
    reflectionGlow += uTowerColor[i] * pool * intensity * specBoost;
  }

  // Horizon studio sheen reflection on wet/polished obsidian slate
  vec3 envSheen = (uFogColor * 1.8 + uGridColor * 0.22) * fresnel * 0.55;

  vec3 color = (base + envSheen) * shadow + gridGlow + reflectionGlow;

  // Smooth fade into deep obsidian atmosphere at horizon
  float camDist = length(uCamPos - vWorldPos);
  float fog = 1.0 - exp(-pow(camDist * 0.020, 2.0));
  float edgeFade = smoothstep(42.0, 22.0, r);
  color = mix(uFogColor, color, edgeFade);
  color = mix(color, uFogColor, clamp(fog, 0.0, 0.96));

  fragColor = vec4(color, 1.0);
}
`;

export const SHIELD_VERT = `#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
layout(location = 2) in vec2 aUv;

uniform mat4 uViewProj;
uniform mat4 uModel;
uniform mat3 uNormalMat;

out vec3 vWorldPos;
out vec3 vLocalPos;
out vec3 vNormal;

void main() {
  vec4 wp = uModel * vec4(aPos, 1.0);
  vWorldPos = wp.xyz;
  vLocalPos = aPos;
  vNormal = normalize(uNormalMat * aNorm);
  gl_Position = uViewProj * wp;
}
`;

export const SHIELD_FRAG = `#version 300 es
precision highp float;

in vec3 vWorldPos;
in vec3 vLocalPos;
in vec3 vNormal;

uniform vec3 uCamPos;
uniform float uTime;
uniform vec3 uShieldColor;
uniform float uOpacity;
uniform vec3 uImpactPoint;
uniform float uImpactAge; // 0..1 when deflecting a denied command, >1 inactive

out vec4 fragColor;

// Clean hexagonal lattice distance in 2D
float hexDist(vec2 p) {
  p = abs(p);
  return max(dot(p, normalize(vec2(1.0, 1.7320508))), p.x);
}

float hexGrid(vec2 uv) {
  vec2 r = vec2(1.0, 1.7320508);
  vec2 h = r * 0.5;
  vec2 a = mod(uv, r) - h;
  vec2 b = mod(uv - h, r) - h;
  vec2 gv = dot(a, a) < dot(b, b) ? a : b;
  float d = 0.5 - hexDist(gv);
  return 1.0 - smoothstep(0.025, 0.065, d);
}

void main() {
  // Trim bottom half below pedestal floor
  if (vWorldPos.y < 0.18) discard;

  vec3 N = normalize(vNormal);
  vec3 V = normalize(uCamPos - vWorldPos);
  float fresnel = pow(1.0 - abs(dot(N, V)), 2.4);

  // Spherical projection for seamless hex honeycomb
  vec3 dir = normalize(vLocalPos);
  vec2 sphUv = vec2(atan(dir.z, dir.x) * 4.5, asin(clamp(dir.y, -1.0, 1.0)) * 5.2);
  float hex = hexGrid(sphUv);

  // Subtle vertical policy scanwave
  float scan = exp(-abs(fract(vWorldPos.y * 0.22 - uTime * 0.25) - 0.5) * 14.0);

  // Ground intersection energy ring where dome meets floor
  float groundRing = exp(-abs(vWorldPos.y - 0.28) * 5.5);

  vec3 col = uShieldColor;
  float alpha = (fresnel * 0.42 + hex * (0.09 + fresnel * 0.34) + scan * 0.14 + groundRing * 0.48) * uOpacity;

  // Dynamic Crimson Policy-Refusal Impact Shockwave Ripple!
  if (uImpactAge >= 0.0 && uImpactAge < 1.2) {
    float dist = distance(vWorldPos, uImpactPoint);
    float waveRadius = uImpactAge * 6.8;
    float wave = exp(-abs(dist - waveRadius) * 4.5) * (1.0 - clamp(uImpactAge / 1.2, 0.0, 1.0));
    vec3 crimson = vec3(1.8, 0.16, 0.34);
    col = mix(col, crimson, clamp(wave * 1.4, 0.0, 1.0));
    alpha += wave * (0.75 + hex * 0.85);
  }

  vec3 hdrColor = col * (0.74 + fresnel * 0.82 + scan * 0.36);
  fragColor = vec4(hdrColor, clamp(alpha, 0.0, 0.72));
}
`;

export const CONDUIT_VERT = `#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNorm;
layout(location = 2) in vec2 aUv;

uniform mat4 uViewProj;

out vec3 vWorldPos;
out vec3 vNormal;
out vec2 vUv;

void main() {
  vWorldPos = aPos;
  vNormal = normalize(aNorm);
  vUv = aUv;
  gl_Position = uViewProj * vec4(aPos, 1.0);
}
`;

export const CONDUIT_FRAG = `#version 300 es
precision highp float;

in vec3 vWorldPos;
in vec3 vNormal;
in vec2 vUv;

uniform vec3 uCamPos;
uniform float uTime;
uniform vec3 uColor;
uniform float uBoost; // 0 = idle fiber, 1 = active scenario conduit

out vec4 fragColor;

void main() {
  vec3 N = normalize(vNormal);
  vec3 V = normalize(uCamPos - vWorldPos);
  float fresnel = pow(1.0 - abs(dot(N, V)), 1.7);

  // Dual travelling carrier waves inside the glass optical conduit
  float wave1 = pow(0.5 + 0.5 * sin(vUv.x * 18.0 - uTime * (2.6 + uBoost * 3.5)), 4.0);
  float wave2 = pow(0.5 + 0.5 * sin(vUv.x * 10.0 + uTime * 1.6), 5.0);

  float energy = 0.24 + wave1 * (0.55 + uBoost * 1.1) + wave2 * 0.22 + fresnel * 0.65;
  vec3 col = uColor * energy * (0.95 + uBoost * 1.25);
  float alpha = clamp(0.18 + fresnel * 0.38 + wave1 * 0.28 + uBoost * 0.35, 0.0, 0.95);

  fragColor = vec4(col, alpha);
}
`;

export const PARTICLE_VERT = `#version 300 es
precision highp float;

layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aColor;
layout(location = 2) in float aSize;

uniform mat4 uViewProj;
uniform float uPixelRatio;

out vec3 vColor;

void main() {
  vec4 clip = uViewProj * vec4(aPos, 1.0);
  gl_Position = clip;
  float dist = max(clip.w, 1.0);
  gl_PointSize = clamp((aSize * 290.0 * uPixelRatio) / dist, 1.5, 96.0);
  vColor = aColor;
}
`;

export const PARTICLE_FRAG = `#version 300 es
precision highp float;

in vec3 vColor;
out vec4 fragColor;

void main() {
  vec2 c = gl_PointCoord - 0.5;
  float r = length(c) * 2.0;
  if (r > 1.0) discard;

  // Hot luminous core + smooth soft optical halo
  float core = exp(-r * r * 9.0);
  float halo = pow(1.0 - r, 2.4) * 0.55;
  float intensity = core * 1.9 + halo;
  vec3 col = mix(vColor, vec3(1.0), core * 0.55) * intensity;
  fragColor = vec4(col, clamp(halo + core, 0.0, 1.0));
}
`;

// --- Multi-Pass HDR Post-Processing Shaders ---
export const QUAD_VERT = `#version 300 es
precision highp float;
layout(location = 0) in vec2 aPos;
out vec2 vUv;
void main() {
  vUv = aPos * 0.5 + 0.5;
  gl_Position = vec4(aPos, 0.0, 1.0);
}
`;

export const BRIGHT_FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uScene;
uniform float uThreshold;
out vec4 fragColor;

void main() {
  vec3 c = texture(uScene, vUv).rgb;
  float luma = dot(c, vec3(0.2126, 0.7152, 0.0722));
  float knee = 0.35;
  float soft = clamp((luma - uThreshold + knee) / (2.0 * knee), 0.0, 1.0);
  soft = soft * soft;
  float contrib = max(soft, step(uThreshold, luma));
  vec3 bright = c * max(0.0, luma - uThreshold * 0.85) / max(luma, 1e-4) * contrib;
  fragColor = vec4(min(bright, vec3(6.0)), 1.0);
}
`;

export const BLUR_FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uTex;
uniform vec2 uDir; // (1/w, 0) or (0, 1/h)
out vec4 fragColor;

void main() {
  vec3 sum = texture(uTex, vUv).rgb * 0.227027;
  const float w[4] = float[4](0.1945946, 0.1216216, 0.054054, 0.016216);
  for (int i = 1; i <= 4; i++) {
    vec2 off = uDir * float(i) * 1.65;
    sum += texture(uTex, vUv + off).rgb * w[i - 1];
    sum += texture(uTex, vUv - off).rgb * w[i - 1];
  }
  fragColor = vec4(sum, 1.0);
}
`;

export const COMPOSITE_FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uScene;
uniform sampler2D uBloom;
uniform float uExposure;
uniform float uBloomStrength;
uniform vec3 uBgTop;
uniform vec3 uBgBottom;
out vec4 fragColor;

// ACES Filmic Tone Mapping (Narkowicz fit)
vec3 acesToneMap(vec3 x) {
  const float a = 2.51;
  const float b = 0.03;
  const float c = 2.43;
  const float d = 0.59;
  const float e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), 0.0, 1.0);
}

void main() {
  // Subtle optical lens chromatic aberration at far corners only
  vec2 centered = vUv - 0.5;
  float r2 = dot(centered, centered);
  vec2 caOffset = centered * r2 * 0.0042;

  vec3 scene;
  scene.r = texture(uScene, vUv + caOffset).r;
  scene.g = texture(uScene, vUv).g;
  scene.b = texture(uScene, vUv - caOffset).b;

  vec3 bloom = texture(uBloom, vUv).rgb;
  vec3 hdr = scene + bloom * uBloomStrength;

  // Exposure + ACES Filmic Tone Map
  vec3 mapped = acesToneMap(hdr * uExposure);

  // Subtle architectural studio vignette
  float vig = 1.0 - smoothstep(0.28, 1.15, r2 * 1.9);
  mapped *= mix(0.76, 1.0, vig);

  // Gamma encode to sRGB + micro-dither to eliminate dark banding
  vec3 srgb = pow(max(mapped, vec3(0.0)), vec3(1.0 / 2.2));
  float dither = (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
  fragColor = vec4(srgb + dither, 1.0);
}
`;
