// Procedural High-Craft Architectural & Hardware 3D Geometry Builders
// Every solid uses crisp bevels, recessed chamfers, and accurate smooth/faceted normals
// so GGX PBR metallic and clearcoat reflections read with hardware realism.

import { evalCubicBezier, evalCubicBezierTangent, v3 } from './math.js';

function finalizeMesh(positions, normals, uvs, indices) {
  return {
    positions: new Float32Array(positions),
    normals: new Float32Array(normals),
    uvs: new Float32Array(uvs),
    indices: indices.length > 65535 ? new Uint32Array(indices) : new Uint16Array(indices),
    indexType: indices.length > 65535 ? 'uint32' : 'uint16',
    count: indices.length,
  };
}

// Compute flat-shaded faceted normals for sharp crystal / precision-machined chamfers
function makeFaceted(positions, uvs, indices) {
  const outPos = [];
  const outNorm = [];
  const outUv = [];
  const outIdx = [];
  for (let i = 0; i < indices.length; i += 3) {
    const i0 = indices[i] * 3;
    const i1 = indices[i + 1] * 3;
    const i2 = indices[i + 2] * 3;
    const p0 = [positions[i0], positions[i0 + 1], positions[i0 + 2]];
    const p1 = [positions[i1], positions[i1 + 1], positions[i1 + 2]];
    const p2 = [positions[i2], positions[i2 + 1], positions[i2 + 2]];
    const n = v3.norm(v3.cross(v3.sub(p1, p0), v3.sub(p2, p0)));
    const base = outPos.length / 3;
    outPos.push(...p0, ...p1, ...p2);
    outNorm.push(...n, ...n, ...n);
    const u0 = indices[i] * 2;
    const u1 = indices[i + 1] * 2;
    const u2 = indices[i + 2] * 2;
    outUv.push(uvs[u0] || 0, uvs[u0 + 1] || 0, uvs[u1] || 0, uvs[u1 + 1] || 0, uvs[u2] || 0, uvs[u2 + 1] || 0);
    outIdx.push(base, base + 1, base + 2);
  }
  return finalizeMesh(outPos, outNorm, outUv, outIdx);
}

/**
 * Lathe-revolved solid from a 2D profile `[[radius, y], ...]` with crisp edge normals.
 * Great for chamfered octagonal pedestals, precision-machined vaults, stepped spires, and rings.
 */
export function createLathe(profile, segments = 8, faceted = false, angleOffset = 0) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const indices = [];

  // Duplicate vertices at sharp corners in profile for crisp bevel lighting
  const rings = [];
  for (let i = 0; i < profile.length - 1; i++) {
    const [r0, y0] = profile[i];
    const [r1, y1] = profile[i + 1];
    const dr = r1 - r0;
    const dy = y1 - y0;
    const len = Math.hypot(dr, dy);
    if (len < 1e-6) continue;
    // Outward normal in (r, y) plane: (dy, -dr) normalized
    const nr = dy / len;
    const ny = -dr / len;
    rings.push({ r: r0, y: y0, nr, ny, v: i / (profile.length - 1) });
    rings.push({ r: r1, y: y1, nr, ny, v: (i + 1) / (profile.length - 1) });
  }

  for (let rIdx = 0; rIdx < rings.length; rIdx += 2) {
    const a = rings[rIdx];
    const b = rings[rIdx + 1];
    const startVert = positions.length / 3;
    for (let s = 0; s <= segments; s++) {
      const u = s / segments;
      const theta = u * Math.PI * 2 + angleOffset;
      const c = Math.cos(theta);
      const sn = Math.sin(theta);

      // Ring A vertex
      positions.push(a.r * c, a.y, a.r * sn);
      normals.push(a.nr * c, a.ny, a.nr * sn);
      uvs.push(u, a.v);

      // Ring B vertex
      positions.push(b.r * c, b.y, b.r * sn);
      normals.push(b.nr * c, b.ny, b.nr * sn);
      uvs.push(u, b.v);
    }

    for (let s = 0; s < segments; s++) {
      const p00 = startVert + s * 2;
      const p01 = p00 + 1;
      const p10 = p00 + 2;
      const p11 = p00 + 3;
      indices.push(p00, p10, p01);
      indices.push(p10, p11, p01);
    }
  }

  if (faceted) {
    return makeFaceted(positions, uvs, indices);
  }
  return finalizeMesh(positions, normals, uvs, indices);
}

/**
 * Chamfered architectural prism (octagonal, hexagonal, cylindrical) centered at y in [0, height]
 */
export function createChamferedPrism(radiusBottom, radiusTop, height, sides = 8, bevel = 0.08, faceted = true) {
  const b = Math.min(bevel, height * 0.25, radiusBottom * 0.25, radiusTop * 0.25);
  const profile = [
    [0, 0],
    [Math.max(0.001, radiusBottom - b), 0],
    [radiusBottom, b],
    [radiusTop, height - b],
    [Math.max(0.001, radiusTop - b), height],
    [0, height],
  ];
  return createLathe(profile, sides, faceted, Math.PI / sides);
}

/**
 * Precision-machined bevelled architectural box centered at origin with crisp chamfered edges
 */
export function createChamferedBox(w, h, d, bevel = 0.04) {
  const hw = w * 0.5;
  const hh = h * 0.5;
  const hd = d * 0.5;
  const b = Math.min(bevel, hw * 0.35, hh * 0.35, hd * 0.35);

  const positions = [];
  const normals = [];
  const uvs = [];
  const indices = [];

  function pushQuad(p0, p1, p2, p3, n) {
    const base = positions.length / 3;
    positions.push(...p0, ...p1, ...p2, ...p3);
    normals.push(...n, ...n, ...n, ...n);
    uvs.push(0, 0, 1, 0, 1, 1, 0, 1);
    indices.push(base, base + 1, base + 2, base, base + 2, base + 3);
  }

  // 6 main faces inset by bevel
  const iw = hw - b, ih = hh - b, id = hd - b;
  // +Y
  pushQuad([-iw, hh, id], [iw, hh, id], [iw, hh, -id], [-iw, hh, -id], [0, 1, 0]);
  // -Y
  pushQuad([-iw, -hh, -id], [iw, -hh, -id], [iw, -hh, id], [-iw, -hh, id], [0, -1, 0]);
  // +Z
  pushQuad([-iw, -ih, hd], [iw, -ih, hd], [iw, ih, hd], [-iw, ih, hd], [0, 0, 1]);
  // -Z
  pushQuad([iw, -ih, -hd], [-iw, -ih, -hd], [-iw, ih, -hd], [iw, ih, -hd], [0, 0, -1]);
  // +X
  pushQuad([hw, -ih, id], [hw, -ih, -id], [hw, ih, -id], [hw, ih, id], [1, 0, 0]);
  // -X
  pushQuad([-hw, -ih, -id], [-hw, -ih, id], [-hw, ih, id], [-hw, ih, -id], [-1, 0, 0]);

  const s2 = Math.SQRT1_2;
  // 12 bevel strips
  // Top 4 edges
  pushQuad([-iw, ih, hd], [iw, ih, hd], [iw, hh, id], [-iw, hh, id], [0, s2, s2]);
  pushQuad([iw, ih, -hd], [-iw, ih, -hd], [-iw, hh, -id], [iw, hh, -id], [0, s2, -s2]);
  pushQuad([hw, ih, id], [hw, ih, -id], [iw, hh, -id], [iw, hh, id], [s2, s2, 0]);
  pushQuad([-hw, ih, -id], [-hw, ih, id], [-iw, hh, id], [-iw, hh, -id], [-s2, s2, 0]);
  // Bottom 4 edges
  pushQuad([-iw, -hh, id], [iw, -hh, id], [iw, -ih, hd], [-iw, -ih, hd], [0, -s2, s2]);
  pushQuad([iw, -hh, -id], [-iw, -hh, -id], [-iw, -ih, -hd], [iw, -ih, -hd], [0, -s2, -s2]);
  pushQuad([iw, -hh, id], [iw, -hh, -id], [hw, -ih, -id], [hw, -ih, id], [s2, -s2, 0]);
  pushQuad([-iw, -hh, -id], [-iw, -hh, id], [-hw, -ih, id], [-hw, -ih, -id], [-s2, -s2, 0]);
  // Vertical 4 edges
  pushQuad([iw, -ih, hd], [hw, -ih, id], [hw, ih, id], [iw, ih, hd], [s2, 0, s2]);
  pushQuad([hw, -ih, -id], [iw, -ih, -hd], [iw, ih, -hd], [hw, ih, -id], [s2, 0, -s2]);
  pushQuad([-iw, -ih, -hd], [-hw, -ih, -id], [-hw, ih, -id], [-iw, ih, -hd], [-s2, 0, -s2]);
  pushQuad([-hw, -ih, id], [-iw, -ih, hd], [-iw, ih, hd], [-hw, ih, id], [-s2, 0, s2]);

  // 8 corner triangles
  function pushTri(p0, p1, p2, n) {
    const base = positions.length / 3;
    positions.push(...p0, ...p1, ...p2);
    normals.push(...n, ...n, ...n);
    uvs.push(0, 0, 1, 0, 0.5, 1);
    indices.push(base, base + 1, base + 2);
  }
  const s3 = 1 / Math.sqrt(3);
  pushTri([iw, ih, hd], [hw, ih, id], [iw, hh, id], [s3, s3, s3]);
  pushTri([hw, ih, -id], [iw, ih, -hd], [iw, hh, -id], [s3, s3, -s3]);
  pushTri([-iw, ih, -hd], [-hw, ih, -id], [-iw, hh, -id], [-s3, s3, -s3]);
  pushTri([-hw, ih, id], [-iw, ih, hd], [-iw, hh, id], [-s3, s3, s3]);
  pushTri([hw, -ih, id], [iw, -ih, hd], [iw, -hh, id], [s3, -s3, s3]);
  pushTri([iw, -ih, -hd], [hw, -ih, -id], [iw, -hh, -id], [s3, -s3, -s3]);
  pushTri([-hw, -ih, -id], [-iw, -ih, -hd], [-iw, -hh, -id], [-s3, -s3, -s3]);
  pushTri([-iw, -ih, hd], [-hw, -ih, id], [-iw, -hh, id], [-s3, -s3, s3]);

  return finalizeMesh(positions, normals, uvs, indices);
}

/**
 * Precision-machined gyroscope / orbital ring with octagonal chamfered cross-section
 */
export function createMachinedRing(majorRadius, minorRadius, radialSegs = 64, tubularSegs = 8) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const indices = [];

  for (let i = 0; i <= radialSegs; i++) {
    const u = i / radialSegs;
    const phi = u * Math.PI * 2;
    const cp = Math.cos(phi);
    const sp = Math.sin(phi);

    for (let j = 0; j <= tubularSegs; j++) {
      const v = j / tubularSegs;
      const theta = v * Math.PI * 2 + Math.PI / tubularSegs;
      const ct = Math.cos(theta);
      const st = Math.sin(theta);

      // Slight rectangular-chamfered cross-section for precision machined metal look
      const rx = ct * minorRadius;
      const ry = st * minorRadius * 0.65;
      const r = majorRadius + rx;

      positions.push(r * cp, ry, r * sp);
      const n = v3.norm([ct * cp, st * 1.4, ct * sp]);
      normals.push(n[0], n[1], n[2]);
      uvs.push(u * 4, v);
    }
  }

  const stride = tubularSegs + 1;
  for (let i = 0; i < radialSegs; i++) {
    for (let j = 0; j < tubularSegs; j++) {
      const a = i * stride + j;
      const b = (i + 1) * stride + j;
      const c = (i + 1) * stride + (j + 1);
      const d = i * stride + (j + 1);
      indices.push(a, b, d);
      indices.push(b, c, d);
    }
  }

  return finalizeMesh(positions, normals, uvs, indices);
}

/**
 * Faceted Crystalline Octo-Prism Core (central SQLite/Rust crystalline engine jewel)
 */
export function createFacetedCrystal(radius = 1.0, height = 2.4, sides = 8) {
  const profile = [
    [0, -height * 0.5],
    [radius * 0.62, -height * 0.28],
    [radius, -height * 0.08],
    [radius, height * 0.08],
    [radius * 0.62, height * 0.28],
    [0, height * 0.5],
  ];
  return createLathe(profile, sides, true, 0);
}

/**
 * Smooth UV Sphere (for Hex-Shield containment dome, glowing orbs, photon cores)
 */
export function createSphere(radius = 1, latSegs = 28, lonSegs = 44) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const indices = [];

  for (let y = 0; y <= latSegs; y++) {
    const v = y / latSegs;
    const phi = v * Math.PI;
    const sp = Math.sin(phi);
    const cp = Math.cos(phi);

    for (let x = 0; x <= lonSegs; x++) {
      const u = x / lonSegs;
      const theta = u * Math.PI * 2;
      const nx = sp * Math.cos(theta);
      const ny = cp;
      const nz = sp * Math.sin(theta);

      positions.push(nx * radius, ny * radius, nz * radius);
      normals.push(nx, ny, nz);
      uvs.push(u, v);
    }
  }

  const stride = lonSegs + 1;
  for (let y = 0; y < latSegs; y++) {
    for (let x = 0; x < lonSegs; x++) {
      const a = y * stride + x;
      const b = a + stride;
      indices.push(a, b, a + 1);
      indices.push(b, b + 1, a + 1);
    }
  }

  return finalizeMesh(positions, normals, uvs, indices);
}

/**
 * Swept Cubic-Bezier Optical Fiber Conduit Tube
 * UV.x = normalized distance along curve [0..1] for travelling energy wave shaders!
 */
export function createBezierTube(p0, p1, p2, p3, radius = 0.065, steps = 44, radialSegs = 10) {
  const positions = [];
  const normals = [];
  const uvs = [];
  const indices = [];

  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const pt = evalCubicBezier(p0, p1, p2, p3, t);
    const tan = evalCubicBezierTangent(p0, p1, p2, p3, t);
    const refUp = Math.abs(tan[1]) > 0.94 ? [1, 0, 0] : [0, 1, 0];
    const side = v3.norm(v3.cross(refUp, tan));
    const up = v3.norm(v3.cross(tan, side));

    // Slightly flare near sockets for precision fiber connector look
    const endFlare = 1 + 0.35 * Math.pow(Math.abs(t * 2 - 1), 6);
    const r = radius * endFlare;

    for (let j = 0; j <= radialSegs; j++) {
      const v = j / radialSegs;
      const angle = v * Math.PI * 2;
      const ca = Math.cos(angle);
      const sa = Math.sin(angle);
      const nx = side[0] * ca + up[0] * sa;
      const ny = side[1] * ca + up[1] * sa;
      const nz = side[2] * ca + up[2] * sa;

      positions.push(pt[0] + nx * r, pt[1] + ny * r, pt[2] + nz * r);
      normals.push(nx, ny, nz);
      uvs.push(t, v);
    }
  }

  const stride = radialSegs + 1;
  for (let i = 0; i < steps; i++) {
    for (let j = 0; j < radialSegs; j++) {
      const a = i * stride + j;
      const b = (i + 1) * stride + j;
      const c = (i + 1) * stride + (j + 1);
      const d = i * stride + (j + 1);
      indices.push(a, b, d);
      indices.push(b, c, d);
    }
  }

  return finalizeMesh(positions, normals, uvs, indices);
}

/**
 * Large architectural floor plane for the Reflective Obsidian Optical Table
 */
export function createFloorPlane(size = 90) {
  const h = size * 0.5;
  const positions = [-h, 0, -h, h, 0, -h, h, 0, h, -h, 0, h];
  const normals = [0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0];
  const uvs = [0, 0, 1, 0, 1, 1, 0, 1];
  const indices = [0, 2, 1, 0, 3, 2];
  return finalizeMesh(positions, normals, uvs, indices);
}
