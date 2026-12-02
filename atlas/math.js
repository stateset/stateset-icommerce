// 3D Math, Vector/Matrix algebra, Bezier curves, and Raycasting utilities
// Zero external dependencies — optimized for real-time 60fps WebGL2 rendering.

export const DEG2RAD = Math.PI / 180;

export function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

export function lerp(a, b, t) {
  return a + (b - a) * t;
}

export function smoothstep(edge0, edge1, x) {
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1);
  return t * t * (3 - 2 * t);
}

export function easeOutCubic(t) {
  return 1 - Math.pow(1 - clamp(t, 0, 1), 3);
}

export function easeInOutCubic(t) {
  const c = clamp(t, 0, 1);
  return c < 0.5 ? 4 * c * c * c : 1 - Math.pow(-2 * c + 2, 3) / 2;
}

// --- Vec3 ---
export const v3 = {
  create(x = 0, y = 0, z = 0) {
    return [x, y, z];
  },
  add(a, b) {
    return [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
  },
  sub(a, b) {
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  },
  scale(a, s) {
    return [a[0] * s, a[1] * s, a[2] * s];
  },
  dot(a, b) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  },
  cross(a, b) {
    return [
      a[1] * b[2] - a[2] * b[1],
      a[2] * b[0] - a[0] * b[2],
      a[0] * b[1] - a[1] * b[0],
    ];
  },
  len(a) {
    return Math.hypot(a[0], a[1], a[2]);
  },
  dist(a, b) {
    return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
  },
  norm(a) {
    const l = Math.hypot(a[0], a[1], a[2]);
    return l > 1e-8 ? [a[0] / l, a[1] / l, a[2] / l] : [0, 1, 0];
  },
  lerp(a, b, t) {
    return [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
  },
};

// --- Mat4 (column-major Float32Array for WebGL) ---
export const m4 = {
  identity() {
    const o = new Float32Array(16);
    o[0] = o[5] = o[10] = o[15] = 1;
    return o;
  },
  multiply(a, b) {
    const o = new Float32Array(16);
    for (let col = 0; col < 4; col++) {
      const b0 = b[col * 4];
      const b1 = b[col * 4 + 1];
      const b2 = b[col * 4 + 2];
      const b3 = b[col * 4 + 3];
      o[col * 4] = a[0] * b0 + a[4] * b1 + a[8] * b2 + a[12] * b3;
      o[col * 4 + 1] = a[1] * b0 + a[5] * b1 + a[9] * b2 + a[13] * b3;
      o[col * 4 + 2] = a[2] * b0 + a[6] * b1 + a[10] * b2 + a[14] * b3;
      o[col * 4 + 3] = a[3] * b0 + a[7] * b1 + a[11] * b2 + a[15] * b3;
    }
    return o;
  },
  perspective(fovyRad, aspect, near, far) {
    const f = 1.0 / Math.tan(fovyRad * 0.5);
    const nf = 1 / (near - far);
    const o = new Float32Array(16);
    o[0] = f / aspect;
    o[5] = f;
    o[10] = (far + near) * nf;
    o[11] = -1;
    o[14] = 2 * far * near * nf;
    return o;
  },
  lookAt(eye, target, up = [0, 1, 0]) {
    const z = v3.norm(v3.sub(eye, target));
    const x = v3.norm(v3.cross(up, z));
    const y = v3.cross(z, x);
    const o = new Float32Array(16);
    o[0] = x[0];
    o[1] = y[0];
    o[2] = z[0];
    o[3] = 0;
    o[4] = x[1];
    o[5] = y[1];
    o[6] = z[1];
    o[7] = 0;
    o[8] = x[2];
    o[9] = y[2];
    o[10] = z[2];
    o[11] = 0;
    o[12] = -v3.dot(x, eye);
    o[13] = -v3.dot(y, eye);
    o[14] = -v3.dot(z, eye);
    o[15] = 1;
    return o;
  },
  translation(x, y, z) {
    const o = m4.identity();
    o[12] = x;
    o[13] = y;
    o[14] = z;
    return o;
  },
  scaling(x, y, z) {
    const o = new Float32Array(16);
    o[0] = x;
    o[5] = y;
    o[10] = z;
    o[15] = 1;
    return o;
  },
  rotationX(rad) {
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    const o = m4.identity();
    o[5] = c;
    o[6] = s;
    o[9] = -s;
    o[10] = c;
    return o;
  },
  rotationY(rad) {
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    const o = m4.identity();
    o[0] = c;
    o[2] = -s;
    o[8] = s;
    o[10] = c;
    return o;
  },
  rotationZ(rad) {
    const c = Math.cos(rad);
    const s = Math.sin(rad);
    const o = m4.identity();
    o[0] = c;
    o[1] = s;
    o[4] = -s;
    o[5] = c;
    return o;
  },
  compose(pos, rot, scale) {
    let m = m4.translation(pos[0], pos[1], pos[2]);
    if (rot[1]) m = m4.multiply(m, m4.rotationY(rot[1]));
    if (rot[0]) m = m4.multiply(m, m4.rotationX(rot[0]));
    if (rot[2]) m = m4.multiply(m, m4.rotationZ(rot[2]));
    if (scale[0] !== 1 || scale[1] !== 1 || scale[2] !== 1) {
      m = m4.multiply(m, m4.scaling(scale[0], scale[1], scale[2]));
    }
    return m;
  },
  invert(a) {
    const out = new Float32Array(16);
    const a00 = a[0], a01 = a[1], a02 = a[2], a03 = a[3];
    const a10 = a[4], a11 = a[5], a12 = a[6], a13 = a[7];
    const a20 = a[8], a21 = a[9], a22 = a[10], a23 = a[11];
    const a30 = a[12], a31 = a[13], a32 = a[14], a33 = a[15];
    const b00 = a00 * a11 - a01 * a10;
    const b01 = a00 * a12 - a02 * a10;
    const b02 = a00 * a13 - a03 * a10;
    const b03 = a01 * a12 - a02 * a11;
    const b04 = a01 * a13 - a03 * a11;
    const b05 = a02 * a13 - a03 * a12;
    const b06 = a20 * a31 - a21 * a30;
    const b07 = a20 * a32 - a22 * a30;
    const b08 = a20 * a33 - a23 * a30;
    const b09 = a21 * a32 - a22 * a31;
    const b10 = a21 * a33 - a23 * a31;
    const b11 = a22 * a33 - a23 * a32;
    let det = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06;
    if (Math.abs(det) < 1e-10) return m4.identity();
    det = 1.0 / det;
    out[0] = (a11 * b11 - a12 * b10 + a13 * b09) * det;
    out[1] = (a02 * b10 - a01 * b11 - a03 * b09) * det;
    out[2] = (a31 * b05 - a32 * b04 + a33 * b03) * det;
    out[3] = (a22 * b04 - a21 * b05 - a23 * b03) * det;
    out[4] = (a12 * b08 - a10 * b11 - a13 * b07) * det;
    out[5] = (a00 * b11 - a02 * b08 + a03 * b07) * det;
    out[6] = (a32 * b02 - a30 * b05 - a33 * b01) * det;
    out[7] = (a20 * b05 - a22 * b02 + a23 * b01) * det;
    out[8] = (a10 * b10 - a11 * b08 + a13 * b06) * det;
    out[9] = (a01 * b08 - a00 * b10 - a03 * b06) * det;
    out[10] = (a30 * b04 - a31 * b02 + a33 * b00) * det;
    out[11] = (a21 * b02 - a20 * b04 - a23 * b00) * det;
    out[12] = (a11 * b07 - a10 * b09 - a12 * b06) * det;
    out[13] = (a00 * b09 - a01 * b07 + a02 * b06) * det;
    out[14] = (a31 * b01 - a30 * b03 - a32 * b00) * det;
    out[15] = (a20 * b03 - a21 * b01 + a22 * b00) * det;
    return out;
  },
  normalMatrix(model) {
    // Inverse transpose of upper-left 3x3
    const a00 = model[0], a01 = model[1], a02 = model[2];
    const a10 = model[4], a11 = model[5], a12 = model[6];
    const a20 = model[8], a21 = model[9], a22 = model[10];
    const b01 = a22 * a11 - a12 * a21;
    const b11 = -a22 * a10 + a12 * a20;
    const b21 = a21 * a10 - a11 * a20;
    let det = a00 * b01 + a01 * b11 + a02 * b21;
    const o = new Float32Array(9);
    if (Math.abs(det) < 1e-10) {
      o[0] = o[4] = o[8] = 1;
      return o;
    }
    det = 1.0 / det;
    o[0] = b01 * det;
    o[1] = (-a22 * a01 + a02 * a21) * det;
    o[2] = (a12 * a01 - a02 * a11) * det;
    o[3] = b11 * det;
    o[4] = (a22 * a00 - a02 * a20) * det;
    o[5] = (-a12 * a00 + a02 * a10) * det;
    o[6] = b21 * det;
    o[7] = (-a21 * a00 + a01 * a20) * det;
    o[8] = (a11 * a00 - a01 * a10) * det;
    return o;
  },
  transformVec4(m, v) {
    return [
      m[0] * v[0] + m[4] * v[1] + m[8] * v[2] + m[12] * v[3],
      m[1] * v[0] + m[5] * v[1] + m[9] * v[2] + m[13] * v[3],
      m[2] * v[0] + m[6] * v[1] + m[10] * v[2] + m[14] * v[3],
      m[3] * v[0] + m[7] * v[1] + m[11] * v[2] + m[15] * v[3],
    ];
  },
};

// --- Cubic Bezier 3D ---
export function evalCubicBezier(p0, p1, p2, p3, t) {
  const u = 1 - t;
  const uu = u * u;
  const uuu = uu * u;
  const tt = t * t;
  const ttt = tt * t;
  return [
    uuu * p0[0] + 3 * uu * t * p1[0] + 3 * u * tt * p2[0] + ttt * p3[0],
    uuu * p0[1] + 3 * uu * t * p1[1] + 3 * u * tt * p2[1] + ttt * p3[1],
    uuu * p0[2] + 3 * uu * t * p1[2] + 3 * u * tt * p2[2] + ttt * p3[2],
  ];
}

export function evalCubicBezierTangent(p0, p1, p2, p3, t) {
  const u = 1 - t;
  return v3.norm([
    3 * u * u * (p1[0] - p0[0]) + 6 * u * t * (p2[0] - p1[0]) + 3 * t * t * (p3[0] - p2[0]),
    3 * u * u * (p1[1] - p0[1]) + 6 * u * t * (p2[1] - p1[1]) + 3 * t * t * (p3[1] - p2[1]),
    3 * u * u * (p1[2] - p0[2]) + 6 * u * t * (p2[2] - p1[2]) + 3 * t * t * (p3[2] - p2[2]),
  ]);
}

// --- Raycasting & Screen Projection ---
export function screenToRay(ndcX, ndcY, invViewProj, eye) {
  const near = m4.transformVec4(invViewProj, [ndcX, ndcY, -1, 1]);
  const far = m4.transformVec4(invViewProj, [ndcX, ndcY, 1, 1]);
  const n3 = [near[0] / near[3], near[1] / near[3], near[2] / near[3]];
  const f3 = [far[0] / far[3], far[1] / far[3], far[2] / far[3]];
  return {
    origin: eye,
    dir: v3.norm(v3.sub(f3, n3)),
  };
}

export function intersectRaySphere(ray, center, radius) {
  const oc = v3.sub(ray.origin, center);
  const b = v3.dot(oc, ray.dir);
  const c = v3.dot(oc, oc) - radius * radius;
  const h = b * b - c;
  if (h < 0) return null;
  const t = -b - Math.sqrt(h);
  return t > 0 ? t : null;
}

export function projectToScreen(worldPos, viewProj, width, height) {
  const clip = m4.transformVec4(viewProj, [worldPos[0], worldPos[1], worldPos[2], 1]);
  if (clip[3] <= 0.05) return { visible: false, x: 0, y: 0, depth: 1 };
  const ndcX = clip[0] / clip[3];
  const ndcY = clip[1] / clip[3];
  const ndcZ = clip[2] / clip[3];
  const visible = ndcZ >= -1 && ndcZ <= 1 && Math.abs(ndcX) <= 1.15 && Math.abs(ndcY) <= 1.15;
  return {
    visible,
    x: (ndcX * 0.5 + 0.5) * width,
    y: (1 - (ndcY * 0.5 + 0.5)) * height,
    depth: ndcZ,
    w: clip[3],
  };
}
