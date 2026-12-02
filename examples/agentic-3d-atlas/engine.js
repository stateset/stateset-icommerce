// StateSet iCommerce — Cinema-Grade WebGL2 PBR 3D Engine & Architectural Scene
// Zero external dependencies. Full HDR Bloom FBO pipeline, Cook-Torrance GGX PBR,
// procedural architectural monuments, live photon packets, hash-chain audit ring,
// smooth damped camera director, and 3D picking/projection.

import {
  AGENT_ROSTER,
  ATMOSPHERE_THEMES,
  CONDUITS,
  LANGUAGE_BINDINGS,
  NODES,
} from './data.js';
import {
  createBezierTube,
  createChamferedBox,
  createChamferedPrism,
  createFacetedCrystal,
  createFloorPlane,
  createLathe,
  createMachinedRing,
  createSphere,
} from './geometry.js';
import {
  clamp,
  easeInOutCubic,
  evalCubicBezier,
  intersectRaySphere,
  lerp,
  m4,
  projectToScreen,
  screenToRay,
  v3,
} from './math.js';
import {
  BLUR_FRAG,
  BRIGHT_FRAG,
  COMPOSITE_FRAG,
  CONDUIT_FRAG,
  CONDUIT_VERT,
  FLOOR_FRAG,
  FLOOR_VERT,
  PARTICLE_FRAG,
  PARTICLE_VERT,
  PBR_FRAG,
  PBR_VERT,
  QUAD_VERT,
  SHIELD_FRAG,
  SHIELD_VERT,
} from './shaders.js';

function compileShader(gl, type, src) {
  const s = gl.createShader(type);
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(s);
    gl.deleteShader(s);
    throw new Error(`Shader compile error: ${log}`);
  }
  return s;
}

function createProgram(gl, vsSrc, fsSrc) {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vsSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fsSrc);
  const prog = gl.createProgram();
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(prog);
    throw new Error(`Program link error: ${log}`);
  }
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  const uniforms = {};
  const count = gl.getProgramParameter(prog, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < count; i++) {
    const info = gl.getActiveUniform(prog, i);
    const name = info.name.replace(/\[0\]$/, '');
    uniforms[name] = gl.getUniformLocation(prog, info.name);
  }
  return { prog, uniforms };
}

function uploadMesh(gl, geom) {
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);

  const posBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, posBuf);
  gl.bufferData(gl.ARRAY_BUFFER, geom.positions, gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

  const normBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, normBuf);
  gl.bufferData(gl.ARRAY_BUFFER, geom.normals, gl.STATIC_DRAW);
  gl.enableVertexAttribArray(1);
  gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

  const uvBuf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, uvBuf);
  gl.bufferData(gl.ARRAY_BUFFER, geom.uvs, gl.STATIC_DRAW);
  gl.enableVertexAttribArray(2);
  gl.vertexAttribPointer(2, 2, gl.FLOAT, false, 0, 0);

  const idxBuf = gl.createBuffer();
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, idxBuf);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, geom.indices, gl.STATIC_DRAW);

  gl.bindVertexArray(null);
  return {
    vao,
    count: geom.count,
    indexType: geom.indexType === 'uint32' ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT,
  };
}

function hexToRgb(hex) {
  const n = parseInt(hex.replace('#', ''), 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

export class Commerce3DEngine {
  constructor(canvas, callbacks = {}) {
    this.canvas = canvas;
    this.callbacks = callbacks;
    this.gl = canvas.getContext('webgl2', {
      antialias: true,
      alpha: false,
      powerPreference: 'high-performance',
      preserveDrawingBuffer: true,
    });
    if (!this.gl) {
      throw new Error('WebGL2 is required for the StateSet iCommerce 3D Atlas.');
    }
    const gl = this.gl;
    // Enable floating-point HDR render targets if available
    this.extFloat = gl.getExtension('EXT_color_buffer_float');
    this.extHalfFloat = gl.getExtension('EXT_color_buffer_half_float');
    this.extLinear = gl.getExtension('OES_texture_float_linear');

    // Render state
    this.width = 1280;
    this.height = 720;
    this.pixelRatio = Math.min(window.devicePixelRatio || 1, 2);
    this.time = 0;
    this.lastFrame = performance.now();
    this.fps = 60;
    this.fpsAccum = 0;
    this.fpsFrames = 0;
    this.paused = false;

    // Visual & Mode configuration
    this.themeKey = 'obsidian';
    this.mode = 'strict'; // 'preview' | 'strict' | 'crash'
    this.bloomScale = 1.0;
    this.autoOrbit = true;
    this.layers = {
      shield: true,
      conduits: true,
      auditRing: true,
      agentFleet: true,
      labels: true,
      particles: true,
    };

    // Interactive state
    this.selectedNodeId = 'kernel-core';
    this.hoveredNodeId = null;
    this.activeConduitId = null;
    this.shieldImpact = { point: [0, 3.2, 4.1], age: 99 };
    this.auditBlocksCount = 24;
    this.sealedBlocks = 4;
    this.tamperedBlockIndex = -1;
    this.budgetRatio = { reserved: 0.08, captured: 0.24, alert: false };

    // Camera spherical orbit + smooth damped cinematic rail
    this.cam = {
      yaw: 0.52,
      pitch: 0.49,
      dist: 30.8,
      target: [0, 2.0, 0],
      targetYaw: 0.52,
      targetPitch: 0.49,
      targetDist: 30.8,
      targetLook: [0, 2.0, 0],
      transition: null, // { t, dur, fromPos, toPos, fromLook, toLook }
    };
    this.eye = [18.5, 14.5, 22.0];
    this.viewProj = m4.identity();
    this.invViewProj = m4.identity();

    // Pointer interaction state
    this.pointer = { down: false, button: 0, x: 0, y: 0, moved: false };

    // Compile shaders & build scene
    this._initPrograms();
    this._initMeshes();
    this._initScene();
    this._initParticles();
    this._initPostFX();
    this._bindInput();
    this.resize();
  }

  _initPrograms() {
    const gl = this.gl;
    this.progPbr = createProgram(gl, PBR_VERT, PBR_FRAG);
    this.progFloor = createProgram(gl, FLOOR_VERT, FLOOR_FRAG);
    this.progShield = createProgram(gl, SHIELD_VERT, SHIELD_FRAG);
    this.progConduit = createProgram(gl, CONDUIT_VERT, CONDUIT_FRAG);
    this.progParticle = createProgram(gl, PARTICLE_VERT, PARTICLE_FRAG);
    this.progBright = createProgram(gl, QUAD_VERT, BRIGHT_FRAG);
    this.progBlur = createProgram(gl, QUAD_VERT, BLUR_FRAG);
    this.progComposite = createProgram(gl, QUAD_VERT, COMPOSITE_FRAG);

    // Fullscreen quad VAO
    const quadVao = gl.createVertexArray();
    gl.bindVertexArray(quadVao);
    const qb = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, qb);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
    this.quadVao = quadVao;
  }

  _initMeshes() {
    const gl = this.gl;
    this.meshes = {
      floor: uploadMesh(gl, createFloorPlane(96)),
      // Central Kernel reactor components
      coreBase: uploadMesh(
        gl,
        createLathe(
          [
            [0, 0],
            [3.2, 0],
            [3.35, 0.18],
            [3.15, 0.42],
            [2.65, 0.55],
            [2.52, 0.92],
            [2.12, 1.15],
            [1.62, 1.25],
            [0, 1.25],
          ],
          8,
          true,
          Math.PI / 8
        )
      ),
      coreDeckRing: uploadMesh(gl, createMachinedRing(3.15, 0.14, 48, 8)),
      coreCrystal: uploadMesh(gl, createFacetedCrystal(1.05, 2.55, 8)),
      coreInnerCrystal: uploadMesh(gl, createFacetedCrystal(0.56, 1.45, 6)),
      gyroOuter: uploadMesh(gl, createMachinedRing(2.35, 0.085, 64, 8)),
      gyroInner: uploadMesh(gl, createMachinedRing(1.78, 0.072, 56, 8)),
      gyroOptic: uploadMesh(gl, createMachinedRing(2.06, 0.032, 64, 6)),
      coreCrown: uploadMesh(gl, createChamferedPrism(1.15, 0.65, 0.42, 8, 0.08, true)),
      shieldDome: uploadMesh(gl, createSphere(4.15, 32, 52)),

      // Audit Hash-Chain blocks & ring track
      auditTrack: uploadMesh(gl, createMachinedRing(4.55, 0.06, 72, 6)),
      auditBlock: uploadMesh(gl, createChamferedBox(0.46, 0.34, 0.28, 0.045)),
      auditLink: uploadMesh(gl, createChamferedBox(0.56, 0.045, 0.045, 0.01)),

      // Shared Tower architectural primitives
      towerPedestal: uploadMesh(
        gl,
        createLathe(
          [
            [0, 0],
            [2.15, 0],
            [2.25, 0.16],
            [2.05, 0.38],
            [1.72, 0.52],
            [1.56, 0.72],
            [0, 0.72],
          ],
          8,
          true,
          Math.PI / 8
        )
      ),
      towerCollar: uploadMesh(gl, createMachinedRing(1.76, 0.075, 40, 8)),
      towerOrbRing: uploadMesh(gl, createMachinedRing(1.92, 0.04, 48, 6)),
      hexPrism: uploadMesh(gl, createChamferedPrism(1.0, 1.0, 1.0, 6, 0.08, true)),
      octPrism: uploadMesh(gl, createChamferedPrism(1.0, 1.0, 1.0, 8, 0.08, true)),
      cylVault: uploadMesh(gl, createChamferedPrism(1.0, 1.0, 1.0, 24, 0.09, false)),
      slab: uploadMesh(gl, createChamferedBox(1.0, 1.0, 1.0, 0.06)),
      fin: uploadMesh(gl, createChamferedBox(0.12, 1.0, 0.46, 0.02)),
      agentPod: uploadMesh(gl, createFacetedCrystal(0.24, 0.46, 6)),
      sdkTransceiver: uploadMesh(gl, createChamferedBox(0.42, 0.16, 0.72, 0.03)),
      beaconOrb: uploadMesh(gl, createSphere(0.32, 16, 24)),
      smallRing: uploadMesh(gl, createMachinedRing(1.18, 0.065, 36, 8)),
    };
  }

  _initScene() {
    const gl = this.gl;
    this.nodeMap = new Map(NODES.map((n) => [n.id, n]));

    // Build volumetric Bezier optical conduits between architectural monuments
    this.conduits = CONDUITS.map((c) => {
      const a = this.nodeMap.get(c.from);
      const b = this.nodeMap.get(c.to);
      const p0 = [a.pos[0], 1.15, a.pos[2]];
      const p3 = [b.pos[0], 1.15, b.pos[2]];
      const mid = v3.lerp(p0, p3, 0.5);
      // Slight graceful arch over the obsidian optical floor
      const p1 = [lerp(p0[0], mid[0], 0.65), c.arch, lerp(p0[2], mid[2], 0.65)];
      const p2 = [lerp(p3[0], mid[0], 0.65), c.arch, lerp(p3[2], mid[2], 0.65)];
      return {
        ...c,
        p0,
        p1,
        p2,
        p3,
        mesh: uploadMesh(gl, createBezierTube(p0, p1, p2, p3, 0.052, 42, 10)),
        boost: 0,
      };
    });
    this.conduitMap = new Map(this.conduits.map((c) => [c.id, c]));

    // Live photon packets travelling along conduits
    this.packets = [];
    // Seed gentle ambient baseline packets so the scene immediately feels alive
    for (let i = 0; i < 14; i++) {
      const c = this.conduits[i % this.conduits.length];
      this.packets.push({
        conduitId: c.id,
        t: Math.random(),
        speed: 0.22 + Math.random() * 0.18,
        reverse: Math.random() > 0.5,
        color: [...c.color],
        size: 0.42,
        ambient: true,
      });
    }
  }

  _initParticles() {
    const gl = this.gl;
    // Ambient architectural dust bokeh particles + dynamic photon buffer
    this.ambientCount = 420;
    this.ambientSeeds = [];
    for (let i = 0; i < this.ambientCount; i++) {
      const angle = Math.random() * Math.PI * 2;
      const rad = 2.5 + Math.random() * 24.0;
      this.ambientSeeds.push({
        angle,
        rad,
        y: 0.4 + Math.random() * 11.5,
        speed: (Math.random() - 0.5) * 0.08,
        bobPhase: Math.random() * Math.PI * 2,
        size: 0.10 + Math.random() * 0.18,
        tint: Math.random(),
      });
    }

    this.maxDynamicParticles = 900;
    this.particlePos = new Float32Array(this.maxDynamicParticles * 3);
    this.particleCol = new Float32Array(this.maxDynamicParticles * 3);
    this.particleSize = new Float32Array(this.maxDynamicParticles);

    this.particleVao = gl.createVertexArray();
    gl.bindVertexArray(this.particleVao);

    this.pPosBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pPosBuf);
    gl.bufferData(gl.ARRAY_BUFFER, this.particlePos.byteLength, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);

    this.pColBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pColBuf);
    gl.bufferData(gl.ARRAY_BUFFER, this.particleCol.byteLength, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);

    this.pSizeBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pSizeBuf);
    gl.bufferData(gl.ARRAY_BUFFER, this.particleSize.byteLength, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribPointer(2, 1, gl.FLOAT, false, 0, 0);

    gl.bindVertexArray(null);
  }

  _initPostFX() {
    this.fboScene = null;
    this.fboBloomA = null;
    this.fboBloomB = null;
  }

  _createFbo(w, h, withDepth) {
    const gl = this.gl;
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);

    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    const useHdr = Boolean(this.extFloat || this.extHalfFloat);
    const internalFmt = useHdr ? gl.RGBA16F : gl.RGBA8;
    const type = useHdr ? gl.HALF_FLOAT : gl.UNSIGNED_BYTE;
    gl.texImage2D(gl.TEXTURE_2D, 0, internalFmt, w, h, 0, gl.RGBA, type, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);

    let depth = null;
    if (withDepth) {
      depth = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, depth);
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depth);
    }

    const status = gl.checkFramebufferStatus(gl.FRAMEBUFFER);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (status !== gl.FRAMEBUFFER_COMPLETE) {
      // Fallback safely to RGBA8 if half-float attachment isn't renderable on a given driver
      gl.deleteFramebuffer(fbo);
      gl.deleteTexture(tex);
      if (depth) gl.deleteRenderbuffer(depth);
      const fb2 = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, fb2);
      const t2 = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, t2);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t2, 0);
      let d2 = null;
      if (withDepth) {
        d2 = gl.createRenderbuffer();
        gl.bindRenderbuffer(gl.RENDERBUFFER, d2);
        gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, w, h);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, d2);
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      return { fbo: fb2, tex: t2, depth: d2, w, h };
    }
    return { fbo, tex, depth, w, h };
  }

  _disposeFbo(target) {
    if (!target) return;
    const gl = this.gl;
    gl.deleteFramebuffer(target.fbo);
    gl.deleteTexture(target.tex);
    if (target.depth) gl.deleteRenderbuffer(target.depth);
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect();
    const cssW = Math.max(320, Math.floor(rect.width || window.innerWidth));
    const cssH = Math.max(240, Math.floor(rect.height || window.innerHeight));
    this.pixelRatio = Math.min(window.devicePixelRatio || 1, 2);
    this.cssWidth = cssW;
    this.cssHeight = cssH;
    this.width = Math.floor(cssW * this.pixelRatio);
    this.height = Math.floor(cssH * this.pixelRatio);
    this.canvas.width = this.width;
    this.canvas.height = this.height;

    this._disposeFbo(this.fboScene);
    this._disposeFbo(this.fboBloomA);
    this._disposeFbo(this.fboBloomB);

    this.fboScene = this._createFbo(this.width, this.height, true);
    const bw = Math.max(128, Math.floor(this.width * 0.45));
    const bh = Math.max(128, Math.floor(this.height * 0.45));
    this.fboBloomA = this._createFbo(bw, bh, false);
    this.fboBloomB = this._createFbo(bw, bh, false);
  }

  _bindInput() {
    const c = this.canvas;
    c.addEventListener('contextmenu', (e) => e.preventDefault());

    c.addEventListener('pointerdown', (e) => {
      this.pointer.down = true;
      this.pointer.button = e.button;
      this.pointer.x = e.clientX;
      this.pointer.y = e.clientY;
      this.pointer.moved = false;
      this.cam.transition = null;
      c.setPointerCapture(e.pointerId);
    });

    c.addEventListener('pointermove', (e) => {
      const rect = c.getBoundingClientRect();
      const nx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
      const ny = -(((e.clientY - rect.top) / rect.height) * 2 - 1);

      if (this.pointer.down) {
        const dx = e.clientX - this.pointer.x;
        const dy = e.clientY - this.pointer.y;
        if (Math.hypot(dx, dy) > 2) this.pointer.moved = true;
        this.pointer.x = e.clientX;
        this.pointer.y = e.clientY;

        if (this.pointer.button === 2 || e.shiftKey) {
          // Pan along camera basis
          const fwd = v3.norm(v3.sub(this.cam.targetLook, this.eye));
          const right = v3.norm(v3.cross(fwd, [0, 1, 0]));
          const up = v3.norm(v3.cross(right, fwd));
          const panSpeed = this.cam.targetDist * 0.0014;
          this.cam.targetLook = v3.add(
            this.cam.targetLook,
            v3.add(v3.scale(right, -dx * panSpeed), v3.scale(up, dy * panSpeed))
          );
          this.cam.targetLook[1] = clamp(this.cam.targetLook[1], 0.3, 8.0);
        } else {
          // Orbit
          this.autoOrbit = false;
          this.cam.targetYaw -= dx * 0.0055;
          this.cam.targetPitch = clamp(this.cam.targetPitch + dy * 0.0045, 0.09, 1.38);
          if (this.callbacks.onAutoOrbitChange) this.callbacks.onAutoOrbitChange(false);
        }
      } else {
        // Hover raycast picking
        const hit = this._pickNode(nx, ny);
        if (hit !== this.hoveredNodeId) {
          this.hoveredNodeId = hit;
          c.style.cursor = hit ? 'pointer' : 'grab';
          if (this.callbacks.onHover) this.callbacks.onHover(hit);
        }
      }
    });

    c.addEventListener('pointerup', (e) => {
      if (!this.pointer.moved && this.pointer.button === 0) {
        const rect = c.getBoundingClientRect();
        const nx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
        const ny = -(((e.clientY - rect.top) / rect.height) * 2 - 1);
        const hit = this._pickNode(nx, ny);
        if (hit) {
          this.focusNode(hit);
          if (this.callbacks.onSelect) this.callbacks.onSelect(hit);
        }
      }
      this.pointer.down = false;
    });

    c.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        this.cam.transition = null;
        this.cam.targetDist = clamp(this.cam.targetDist * (1 + e.deltaY * 0.00085), 7.2, 42.0);
      },
      { passive: false }
    );
  }

  _pickNode(ndcX, ndcY) {
    const ray = screenToRay(ndcX, ndcY, this.invViewProj, this.eye);
    let bestId = null;
    let bestT = Infinity;
    for (const node of NODES) {
      const t = intersectRaySphere(ray, node.pickCenter, node.pickRadius);
      if (t !== null && t < bestT) {
        bestT = t;
        bestId = node.id;
      }
    }
    return bestId;
  }

  focusNode(nodeId) {
    const node = this.nodeMap.get(nodeId);
    if (!node) return;
    this.selectedNodeId = nodeId;
    this.autoOrbit = false;
    if (this.callbacks.onAutoOrbitChange) this.callbacks.onAutoOrbitChange(false);
    this._flyTo(node.camera.pos, node.camera.target, 1.15);
  }

  resetView() {
    this.selectedNodeId = 'kernel-core';
    this._flyTo([19.2, 14.2, 22.4], [0, 2.0, 0], 1.25);
  }

  _flyTo(toPos, toLook, dur = 1.1) {
    this.cam.transition = {
      t: 0,
      dur,
      fromPos: [...this.eye],
      toPos: [...toPos],
      fromLook: [...this.cam.target],
      toLook: [...toLook],
    };
  }

  setMode(mode) {
    this.mode = mode;
    if (mode === 'crash') {
      this.budgetRatio.alert = true;
    } else if (mode === 'strict') {
      this.budgetRatio.alert = false;
    }
  }

  setTheme(themeKey) {
    if (ATMOSPHERE_THEMES[themeKey]) this.themeKey = themeKey;
  }

  triggerPacketBurst(conduitId, colorRGB, reverse = false, count = 6) {
    this.activeConduitId = conduitId;
    const c = this.conduitMap.get(conduitId);
    if (!c) return;
    c.boost = 1.0;
    for (let i = 0; i < count; i++) {
      this.packets.push({
        conduitId,
        t: reverse ? 1.0 + i * 0.045 : -i * 0.045,
        speed: 0.62,
        reverse,
        color: [...colorRGB],
        size: 0.72 - i * 0.06,
        ambient: false,
      });
    }
  }

  triggerShieldImpact(fromNodeId = 'mcp-spire') {
    const n = this.nodeMap.get(fromNodeId);
    const dir = n ? v3.norm([n.pos[0], 0.55, n.pos[2]]) : [0, 0.4, 1];
    this.shieldImpact = {
      point: [dir[0] * 4.15, 2.5 + dir[1] * 1.4, dir[2] * 4.15],
      age: 0.0,
    };
  }

  sealAuditBlock() {
    this.sealedBlocks = Math.min(this.auditBlocksCount, this.sealedBlocks + 1);
  }

  setTamperedBlock(idx) {
    this.tamperedBlockIndex = idx;
  }

  setBudgetState(reservedRatio, capturedRatio, alert) {
    this.budgetRatio = {
      reserved: clamp(reservedRatio, 0, 1),
      captured: clamp(capturedRatio, 0, 1),
      alert: Boolean(alert),
    };
  }

  _getModeCoreColor() {
    if (this.tamperedBlockIndex >= 0) return [1.0, 0.16, 0.32];
    if (this.mode === 'preview') return [0.96, 0.72, 0.14];
    if (this.mode === 'crash') return [0.98, 0.36, 0.18];
    return [0.06, 0.94, 0.68];
  }

  start() {
    const tick = (now) => {
      const dt = Math.min(0.05, (now - this.lastFrame) * 0.001);
      this.lastFrame = now;
      this.fpsAccum += dt;
      this.fpsFrames++;
      if (this.fpsAccum >= 0.5) {
        this.fps = Math.round(this.fpsFrames / this.fpsAccum);
        this.fpsAccum = 0;
        this.fpsFrames = 0;
        if (this.callbacks.onFps) this.callbacks.onFps(this.fps);
      }

      if (!this.paused) {
        this.time += dt;
        this._updateSimulation(dt);
      }
      this._updateCamera(dt);
      this._render();
      if (this.callbacks.onLabels) {
        this.callbacks.onLabels(this._projectLabels());
      }
      this._raf = requestAnimationFrame(tick);
    };
    this._raf = requestAnimationFrame(tick);
  }

  stop() {
    if (this._raf) cancelAnimationFrame(this._raf);
  }

  _updateSimulation(dt) {
    if (this.shieldImpact.age < 2.0) {
      this.shieldImpact.age += dt * 1.15;
    }
    for (const c of this.conduits) {
      const target = c.id === this.activeConduitId ? 0.85 : 0.0;
      c.boost = lerp(c.boost, target, Math.min(1, dt * 2.5));
    }

    // Advance luminous photon packets along optical conduits
    for (let i = this.packets.length - 1; i >= 0; i--) {
      const p = this.packets[i];
      p.t += (p.reverse ? -1 : 1) * p.speed * dt;
      if (p.ambient) {
        if (p.t > 1) p.t -= 1;
        if (p.t < 0) p.t += 1;
      } else {
        if ((p.reverse && p.t < -0.05) || (!p.reverse && p.t > 1.05)) {
          this.packets.splice(i, 1);
        }
      }
    }
  }

  _updateCamera(dt) {
    const cam = this.cam;
    if (cam.transition) {
      const tr = cam.transition;
      tr.t += dt;
      const u = easeInOutCubic(tr.t / tr.dur);
      this.eye = v3.lerp(tr.fromPos, tr.toPos, u);
      cam.target = v3.lerp(tr.fromLook, tr.toLook, u);
      // Sync spherical coordinates continuously so dragging after flyTo is seamless
      const off = v3.sub(this.eye, cam.target);
      const dist = Math.max(1, v3.len(off));
      cam.dist = cam.targetDist = dist;
      cam.pitch = cam.targetPitch = clamp(Math.asin(clamp(off[1] / dist, -0.99, 0.99)), 0.08, 1.4);
      cam.yaw = cam.targetYaw = Math.atan2(off[0], off[2]);
      cam.targetLook = [...cam.target];
      if (tr.t >= tr.dur) cam.transition = null;
    } else {
      if (this.autoOrbit && !this.paused) {
        cam.targetYaw += dt * 0.105;
      }
      const damp = 1 - Math.exp(-dt * 7.5);
      cam.yaw = lerp(cam.yaw, cam.targetYaw, damp);
      cam.pitch = lerp(cam.pitch, cam.targetPitch, damp);
      cam.dist = lerp(cam.dist, cam.targetDist, damp);
      cam.target = v3.lerp(cam.target, cam.targetLook, damp);

      const cp = Math.cos(cam.pitch);
      this.eye = [
        cam.target[0] + Math.sin(cam.yaw) * cp * cam.dist,
        cam.target[1] + Math.sin(cam.pitch) * cam.dist,
        cam.target[2] + Math.cos(cam.yaw) * cp * cam.dist,
      ];
    }

    const aspect = this.width / Math.max(1, this.height);
    const proj = m4.perspective((40 * Math.PI) / 180, aspect, 0.2, 160.0);
    const view = m4.lookAt(this.eye, cam.target, [0, 1, 0]);
    this.viewProj = m4.multiply(proj, view);
    this.invViewProj = m4.invert(this.viewProj);
  }

  _projectLabels() {
    if (!this.layers.labels) return [];
    return NODES.map((n) => {
      const world = [
        n.pos[0] + n.labelOffset[0],
        n.pos[1] + n.labelOffset[1],
        n.pos[2] + n.labelOffset[2],
      ];
      const p = projectToScreen(world, this.viewProj, this.cssWidth, this.cssHeight);
      return {
        id: n.id,
        shortName: n.shortName,
        hotkey: n.hotkey,
        accentHex: n.accentHex,
        selected: n.id === this.selectedNodeId,
        hovered: n.id === this.hoveredNodeId,
        visible: p.visible,
        x: p.x,
        y: p.y,
        dist: p.w || 20,
      };
    });
  }

  _drawPbrMesh(mesh, modelMat, opts) {
    const gl = this.gl;
    const u = this.progPbr.uniforms;
    gl.uniformMatrix4fv(u.uModel, false, modelMat);
    gl.uniformMatrix3fv(u.uNormalMat, false, m4.normalMatrix(modelMat));
    gl.uniform3fv(u.uAlbedo, opts.albedo || [0.16, 0.19, 0.24]);
    gl.uniform1f(u.uMetalness, opts.metalness ?? 0.85);
    gl.uniform1f(u.uRoughness, opts.roughness ?? 0.28);
    gl.uniform1f(u.uClearcoat, opts.clearcoat ?? 0.2);
    gl.uniform3fv(u.uEmissive, opts.emissive || [0, 0, 0]);
    gl.uniform1f(u.uEmissiveStrength, opts.emissiveStrength ?? 0.0);
    gl.uniform1i(u.uMatMode, opts.matMode ?? 0);
    gl.uniform1f(u.uHighlight, opts.highlight ?? 0.0);

    gl.bindVertexArray(mesh.vao);
    gl.drawElements(gl.TRIANGLES, mesh.count, mesh.indexType, 0);
  }

  _render() {
    const gl = this.gl;
    const theme = ATMOSPHERE_THEMES[this.themeKey];
    const coreColor = this._getModeCoreColor();
    const corePulse = 0.88 + 0.16 * Math.sin(this.time * 2.4);

    // =====================================================
    // PASS 1: Render 3D Scene into HDR Framebuffer
    // =====================================================
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboScene.fbo);
    gl.viewport(0, 0, this.fboScene.w, this.fboScene.h);
    gl.clearColor(theme.fogColor[0], theme.fogColor[1], theme.fogColor[2], 1.0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.enable(gl.CULL_FACE);
    gl.cullFace(gl.BACK);

    // 1A. Reflective Obsidian Optical Lab Floor
    gl.useProgram(this.progFloor.prog);
    const fu = this.progFloor.uniforms;
    gl.uniformMatrix4fv(fu.uViewProj, false, this.viewProj);
    gl.uniformMatrix4fv(fu.uModel, false, m4.identity());
    gl.uniform3fv(fu.uCamPos, this.eye);
    gl.uniform1f(fu.uTime, this.time);
    gl.uniform3fv(fu.uFogColor, theme.fogColor);
    gl.uniform3fv(fu.uGridColor, theme.gridColor);
    gl.uniform3fv(fu.uCoreColor, coreColor);
    gl.uniform1f(fu.uCorePulse, corePulse);
    const towerPositions = new Float32Array(21);
    const towerColors = new Float32Array(21);
    NODES.forEach((n, idx) => {
      towerPositions.set(n.pos, idx * 3);
      towerColors.set(idx === 0 ? coreColor : n.accentRGB, idx * 3);
    });
    gl.uniform3fv(fu.uTowerPos, towerPositions);
    gl.uniform3fv(fu.uTowerColor, towerColors);
    gl.bindVertexArray(this.meshes.floor.vao);
    gl.drawElements(gl.TRIANGLES, this.meshes.floor.count, this.meshes.floor.indexType, 0);

    // 1B. Opaque PBR Architectural Hardware & Monuments
    gl.useProgram(this.progPbr.prog);
    const pu = this.progPbr.uniforms;
    gl.uniformMatrix4fv(pu.uViewProj, false, this.viewProj);
    gl.uniform3fv(pu.uCamPos, this.eye);
    gl.uniform1f(pu.uTime, this.time);
    gl.uniform3fv(pu.uFogColor, theme.fogColor);
    gl.uniform3fv(pu.uKeyColor, theme.keyLight);
    gl.uniform3fv(pu.uRimColor, theme.rimLight);
    gl.uniform3fv(pu.uWarmColor, theme.warmLight);
    gl.uniform3fv(pu.uCoreColor, coreColor);
    gl.uniform1f(pu.uCorePulse, corePulse);

    this._renderKernelCore(coreColor, corePulse);
    this._renderMcpSpire();
    this._renderAgentHive();
    this._renderA2ACitadel();
    this._renderBudgetVault();
    this._renderStorefrontFoundry();
    this._renderErpSdkNexus();

    // 1C. Transparent Volumetric Conduits (additive optical glow)
    if (this.layers.conduits) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      gl.depthMask(false);
      gl.disable(gl.CULL_FACE);
      gl.useProgram(this.progConduit.prog);
      const cu = this.progConduit.uniforms;
      gl.uniformMatrix4fv(cu.uViewProj, false, this.viewProj);
      gl.uniform3fv(cu.uCamPos, this.eye);
      gl.uniform1f(cu.uTime, this.time);
      for (const c of this.conduits) {
        gl.uniform3fv(cu.uColor, c.color);
        gl.uniform1f(cu.uBoost, c.boost);
        gl.bindVertexArray(c.mesh.vao);
        gl.drawElements(gl.TRIANGLES, c.mesh.count, c.mesh.indexType, 0);
      }
    }

    // 1D. Holographic Hex-Lattice Kernel Policy Containment Dome
    if (this.layers.shield) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      gl.depthMask(false);
      gl.disable(gl.CULL_FACE);
      gl.useProgram(this.progShield.prog);
      const su = this.progShield.uniforms;
      const shieldModel = m4.compose([0, 2.15, 0], [0, this.time * 0.08, 0], [1, 0.92, 1]);
      gl.uniformMatrix4fv(su.uViewProj, false, this.viewProj);
      gl.uniformMatrix4fv(su.uModel, false, shieldModel);
      gl.uniformMatrix3fv(su.uNormalMat, false, m4.normalMatrix(shieldModel));
      gl.uniform3fv(su.uCamPos, this.eye);
      gl.uniform1f(su.uTime, this.time);
      gl.uniform3fv(su.uShieldColor, coreColor);
      gl.uniform1f(su.uOpacity, this.mode === 'preview' ? 0.68 : 0.85);
      gl.uniform3fv(su.uImpactPoint, this.shieldImpact.point);
      gl.uniform1f(su.uImpactAge, this.shieldImpact.age);
      gl.bindVertexArray(this.meshes.shieldDome.vao);
      gl.drawElements(gl.TRIANGLES, this.meshes.shieldDome.count, this.meshes.shieldDome.indexType, 0);
    }

    // 1E. Luminous Photon Packets + Ambient Optical Bokeh Particles
    if (this.layers.particles) {
      this._renderParticles(coreColor, theme);
    }

    gl.depthMask(true);
    gl.disable(gl.BLEND);

    // =====================================================
    // PASS 2: HDR Bright-Pass Extraction -> fboBloomA
    // =====================================================
    gl.disable(gl.DEPTH_TEST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboBloomA.fbo);
    gl.viewport(0, 0, this.fboBloomA.w, this.fboBloomA.h);
    gl.useProgram(this.progBright.prog);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.fboScene.tex);
    gl.uniform1i(this.progBright.uniforms.uScene, 0);
    gl.uniform1f(this.progBright.uniforms.uThreshold, 0.82);
    gl.bindVertexArray(this.quadVao);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    // =====================================================
    // PASS 3: Dual-Iteration Separable 9-Tap Gaussian Bloom
    // =====================================================
    gl.useProgram(this.progBlur.prog);
    gl.uniform1i(this.progBlur.uniforms.uTex, 0);
    for (let pass = 0; pass < 2; pass++) {
      // Horizontal -> fboBloomB
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboBloomB.fbo);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBloomA.tex);
      gl.uniform2f(this.progBlur.uniforms.uDir, (1.0 + pass * 0.9) / this.fboBloomA.w, 0);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

      // Vertical -> fboBloomA
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fboBloomA.fbo);
      gl.bindTexture(gl.TEXTURE_2D, this.fboBloomB.tex);
      gl.uniform2f(this.progBlur.uniforms.uDir, 0, (1.0 + pass * 0.9) / this.fboBloomA.h);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }

    // =====================================================
    // PASS 4: Cinematic Composite (ACES Tone Map + Bloom + Vignette)
    // =====================================================
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, this.width, this.height);
    gl.useProgram(this.progComposite.prog);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.fboScene.tex);
    gl.uniform1i(this.progComposite.uniforms.uScene, 0);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.fboBloomA.tex);
    gl.uniform1i(this.progComposite.uniforms.uBloom, 1);
    gl.uniform1f(this.progComposite.uniforms.uExposure, theme.exposure);
    gl.uniform1f(this.progComposite.uniforms.uBloomStrength, theme.bloomStrength * this.bloomScale);
    gl.uniform3fv(this.progComposite.uniforms.uBgTop, theme.bgTop);
    gl.uniform3fv(this.progComposite.uniforms.uBgBottom, theme.bgBottom);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.bindVertexArray(null);
  }

  _highlightFor(nodeId) {
    if (this.selectedNodeId === nodeId) return 0.72;
    if (this.hoveredNodeId === nodeId) return 0.45;
    return 0.0;
  }

  // =========================================================================
  // MONUMENT 1: Central Embedded Rust Kernel Core + Gyro + Hash-Chain Audit Ring
  // =========================================================================
  _renderKernelCore(coreColor, corePulse) {
    const hl = this._highlightFor('kernel-core');
    const t = this.time;

    // Octagonal machined anodized obsidian reactor pedestal
    this._drawPbrMesh(this.meshes.coreBase, m4.identity(), {
      albedo: [0.11, 0.13, 0.17],
      metalness: 0.88,
      roughness: 0.24,
      clearcoat: 0.65,
      emissive: coreColor,
      emissiveStrength: 0.14,
      matMode: 4,
      highlight: hl,
    });

    // Precision copper/gold busbar ring around reactor pedestal
    this._drawPbrMesh(this.meshes.coreDeckRing, m4.compose([0, 0.44, 0], [0, t * 0.08, 0], [1, 1, 1]), {
      albedo: [0.85, 0.64, 0.30],
      metalness: 0.94,
      roughness: 0.20,
      clearcoat: 0.35,
      emissive: coreColor,
      emissiveStrength: 0.18,
      matMode: 3,
      highlight: hl,
    });

    // 8 Radial titanium containment pylons around the core
    for (let i = 0; i < 8; i++) {
      const a = (i / 8) * Math.PI * 2 + Math.PI / 8;
      const r = 2.65;
      const m = m4.compose([Math.cos(a) * r, 1.35, Math.sin(a) * r], [0, -a + Math.PI / 2, 0], [1.0, 1.45, 1.0]);
      this._drawPbrMesh(this.meshes.fin, m, {
        albedo: [0.18, 0.21, 0.27],
        metalness: 0.90,
        roughness: 0.22,
        clearcoat: 0.4,
        emissive: coreColor,
        emissiveStrength: 0.22,
        matMode: 0,
        highlight: hl,
      });
    }

    // Levitating Crystalline Embedded Engine Core (SQLite WAL + Rust Core)
    const floatY = 3.1 + Math.sin(t * 1.6) * 0.16;
    this._drawPbrMesh(this.meshes.coreCrystal, m4.compose([0, floatY, 0], [0, t * 0.42, 0], [1, 1, 1]), {
      albedo: [0.12, 0.26, 0.30],
      metalness: 0.35,
      roughness: 0.08,
      clearcoat: 1.0,
      emissive: coreColor,
      emissiveStrength: 1.15 * corePulse,
      matMode: 5,
      highlight: hl,
    });

    // Inner counter-rotating dense core jewel
    this._drawPbrMesh(
      this.meshes.coreInnerCrystal,
      m4.compose([0, floatY, 0], [t * 0.3, -t * 0.85, 0], [1, 1, 1]),
      {
        albedo: [0.95, 0.98, 1.0],
        metalness: 0.2,
        roughness: 0.06,
        emissive: coreColor,
        emissiveStrength: 2.3 * corePulse,
        matMode: 2,
        highlight: hl,
      }
    );

    // 3 Gimballed Machined Titanium & Luminous Optical Gyroscope Rings
    this._drawPbrMesh(
      this.meshes.gyroOuter,
      m4.compose([0, floatY, 0], [0.42 + Math.sin(t * 0.5) * 0.14, t * 0.28, 0.22], [1, 1, 1]),
      {
        albedo: [0.42, 0.48, 0.56],
        metalness: 0.94,
        roughness: 0.18,
        clearcoat: 0.4,
        matMode: 0,
        highlight: hl,
      }
    );
    this._drawPbrMesh(
      this.meshes.gyroInner,
      m4.compose([0, floatY, 0], [-0.55, -t * 0.46, 0.48 + Math.cos(t * 0.6) * 0.15], [1, 1, 1]),
      {
        albedo: [0.84, 0.66, 0.34],
        metalness: 0.95,
        roughness: 0.16,
        matMode: 3,
        highlight: hl,
      }
    );
    this._drawPbrMesh(
      this.meshes.gyroOptic,
      m4.compose([0, floatY, 0], [Math.PI * 0.5 + Math.sin(t * 0.7) * 0.22, t * 0.35, 0], [1, 1, 1]),
      {
        albedo: [0.1, 0.1, 0.1],
        metalness: 0.2,
        roughness: 0.1,
        emissive: coreColor,
        emissiveStrength: 1.9 * corePulse,
        matMode: 2,
        highlight: hl,
      }
    );

    // Floating Crown Aperture above Core
    this._drawPbrMesh(this.meshes.coreCrown, m4.compose([0, 5.15 + Math.sin(t * 1.4) * 0.06, 0], [0, -t * 0.18, 0], [1, 1, 1]), {
      albedo: [0.16, 0.20, 0.26],
      metalness: 0.9,
      roughness: 0.2,
      clearcoat: 0.7,
      emissive: coreColor,
      emissiveStrength: 0.28,
      matMode: 1,
      highlight: hl,
    });

    // Cryptographic Hash-Chained Audit Ring (24 blocks orbiting at r = 4.55)
    if (this.layers.auditRing) {
      this._drawPbrMesh(this.meshes.auditTrack, m4.compose([0, 0.42, 0], [0, 0, 0], [1, 1, 1]), {
        albedo: [0.22, 0.25, 0.30],
        metalness: 0.88,
        roughness: 0.26,
        emissive: [0.95, 0.72, 0.26],
        emissiveStrength: 0.16,
        matMode: 0,
      });

      const nBlocks = this.auditBlocksCount;
      for (let i = 0; i < nBlocks; i++) {
        const angle = (i / nBlocks) * Math.PI * 2 + t * 0.06;
        const r = 4.55;
        const x = Math.cos(angle) * r;
        const z = Math.sin(angle) * r;
        const isSealed = i < this.sealedBlocks;
        const isTampered = i === this.tamperedBlockIndex;

        const y = 0.56 + (isSealed ? 0.12 + Math.sin(t * 2.2 + i * 0.5) * 0.04 : 0.0);
        const blockEmissive = isTampered
          ? [1.0, 0.14, 0.28]
          : isSealed
            ? [0.98, 0.72, 0.22]
            : [0.16, 0.42, 0.56];
        const blockStrength = isTampered ? 2.6 : isSealed ? 1.05 : 0.18;

        this._drawPbrMesh(this.meshes.auditBlock, m4.compose([x, y, z], [0, -angle, 0], [1, isSealed ? 1.15 : 0.85, 1]), {
          albedo: isTampered ? [0.42, 0.08, 0.12] : isSealed ? [0.82, 0.64, 0.30] : [0.14, 0.18, 0.24],
          metalness: isSealed ? 0.92 : 0.82,
          roughness: 0.22,
          clearcoat: 0.55,
          emissive: blockEmissive,
          emissiveStrength: blockStrength,
          matMode: isSealed ? 3 : 0,
        });

        // Glowing SHA-256 hash-link bar connecting consecutive sealed blocks
        if (isSealed && i > 0) {
          const midA = angle - Math.PI / nBlocks;
          const broken = isTampered || i - 1 === this.tamperedBlockIndex;
          this._drawPbrMesh(
            this.meshes.auditLink,
            m4.compose([Math.cos(midA) * r, y, Math.sin(midA) * r], [0, -midA + Math.PI / 2, 0], [1, 1, 1]),
            {
              albedo: [0.1, 0.1, 0.1],
              metalness: 0.2,
              roughness: 0.1,
              emissive: broken ? [1.0, 0.15, 0.28] : [0.98, 0.76, 0.28],
              emissiveStrength: broken ? 2.4 : 1.55,
              matMode: 2,
            }
          );
        }
      }
    }
  }

  _drawTowerBase(node, hl) {
    const [x, , z] = node.pos;
    this._drawPbrMesh(this.meshes.towerPedestal, m4.translation(x, 0, z), {
      albedo: [0.11, 0.13, 0.17],
      metalness: 0.88,
      roughness: 0.25,
      clearcoat: 0.5,
      emissive: node.accentRGB,
      emissiveStrength: 0.10 + hl * 0.18,
      matMode: 4,
      highlight: hl,
    });
    this._drawPbrMesh(this.meshes.towerCollar, m4.compose([x, 0.48, z], [0, this.time * 0.12, 0], [1, 1, 1]), {
      albedo: [0.22, 0.25, 0.30],
      metalness: 0.92,
      roughness: 0.20,
      emissive: node.accentRGB,
      emissiveStrength: 0.55 + hl * 0.6,
      matMode: 0,
      highlight: hl,
    });
  }

  // =========================================================================
  // MONUMENT 2: MCP Protocol & Tool Surface Spire (3 Stability Tiers: 210 / 533 / 264)
  // =========================================================================
  _renderMcpSpire() {
    const node = this.nodeMap.get('mcp-spire');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // Tier 1 (Base): 210 CORE Tools (Emerald-Cyan illuminated glass monolith)
    this._drawPbrMesh(this.meshes.hexPrism, m4.compose([x, 0.76, z], [0, 0, 0], [1.32, 1.25, 1.32]), {
      albedo: [0.08, 0.16, 0.22],
      metalness: 0.45,
      roughness: 0.12,
      clearcoat: 0.95,
      emissive: [0.08, 0.92, 0.74],
      emissiveStrength: 0.65 + hl * 0.5,
      matMode: 1,
      highlight: hl,
    });
    // Tier 2 (Mid): 533 EXTENDED Tools (Sapphire-Cyan precision tier)
    this._drawPbrMesh(this.meshes.hexPrism, m4.compose([x, 2.15, z], [0, Math.PI / 6, 0], [1.06, 1.55, 1.06]), {
      albedo: [0.08, 0.14, 0.24],
      metalness: 0.50,
      roughness: 0.14,
      clearcoat: 0.95,
      emissive: [0.22, 0.74, 0.97],
      emissiveStrength: 0.72 + hl * 0.5,
      matMode: 1,
      highlight: hl,
    });
    // Tier 3 (Crown): 264 EXPERIMENTAL Tools (Indigo-Violet tier)
    this._drawPbrMesh(this.meshes.hexPrism, m4.compose([x, 3.84, z], [0, 0, 0], [0.76, 1.02, 0.76]), {
      albedo: [0.13, 0.11, 0.24],
      metalness: 0.55,
      roughness: 0.15,
      clearcoat: 0.95,
      emissive: [0.62, 0.42, 0.98],
      emissiveStrength: 0.78 + hl * 0.5,
      matMode: 1,
      highlight: hl,
    });

    // Precision titanium separator rings + rotating Streamable HTTP antenna beacon
    for (const [ry, sc] of [[2.08, 1.12], [3.77, 0.88]]) {
      this._drawPbrMesh(this.meshes.smallRing, m4.compose([x, ry, z], [0, t * 0.3, 0], [sc, 1, sc]), {
        albedo: [0.55, 0.60, 0.68],
        metalness: 0.94,
        roughness: 0.16,
        emissive: node.accentRGB,
        emissiveStrength: 0.5,
        matMode: 0,
        highlight: hl,
      });
    }
    this._drawPbrMesh(this.meshes.beaconOrb, m4.compose([x, 5.22 + Math.sin(t * 2.1) * 0.08, z], [0, 0, 0], [0.85, 0.85, 0.85]), {
      albedo: [0.9, 0.96, 1.0],
      metalness: 0.2,
      roughness: 0.08,
      emissive: [0.24, 0.82, 1.0],
      emissiveStrength: 2.0,
      matMode: 2,
      highlight: hl,
    });
  }

  // =========================================================================
  // MONUMENT 3: Autonomous Agent Fleet Hive (20 Orbiting Specialist Agent Pods)
  // =========================================================================
  _renderAgentHive() {
    const node = this.nodeMap.get('agent-hive');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // Central Orchestrator Prism
    this._drawPbrMesh(this.meshes.coreCrystal, m4.compose([x, 2.55, z], [0, t * 0.35, 0], [0.75, 0.98, 0.75]), {
      albedo: [0.16, 0.14, 0.26],
      metalness: 0.65,
      roughness: 0.14,
      clearcoat: 0.95,
      emissive: node.accentRGB,
      emissiveStrength: 0.95 + hl * 0.5,
      matMode: 5,
      highlight: hl,
    });

    // Two tilted orbital tracks
    this._drawPbrMesh(this.meshes.towerOrbRing, m4.compose([x, 2.6, z], [0.34, t * 0.22, 0.18], [1.12, 1, 1.12]), {
      albedo: [0.46, 0.50, 0.60],
      metalness: 0.92,
      roughness: 0.18,
      emissive: node.accentRGB,
      emissiveStrength: 0.35,
      matMode: 0,
      highlight: hl,
    });

    // 20 Specialist Agent Pods orbiting in 2 helical tiers!
    if (this.layers.agentFleet) {
      AGENT_ROSTER.forEach((ag, idx) => {
        const tier = idx < 10 ? 0 : 1;
        const slot = idx % 10;
        const speed = tier === 0 ? 0.32 : -0.26;
        const a = (slot / 10) * Math.PI * 2 + t * speed + tier * 0.31;
        const rad = tier === 0 ? 1.88 : 1.38;
        const py = (tier === 0 ? 1.95 : 3.45) + Math.sin(t * 2.0 + idx * 0.7) * 0.16;
        const rgb = hexToRgb(ag.color);
        this._drawPbrMesh(
          this.meshes.agentPod,
          m4.compose([x + Math.cos(a) * rad, py, z + Math.sin(a) * rad], [0, -a, 0.18], [0.85, 0.85, 0.85]),
          {
            albedo: [0.18, 0.20, 0.28],
            metalness: 0.75,
            roughness: 0.18,
            clearcoat: 0.8,
            emissive: rgb,
            emissiveStrength: 1.25 + hl * 0.4,
            matMode: 1,
            highlight: hl,
          }
        );
      });
    }
  }

  // =========================================================================
  // MONUMENT 4: A2A & x402 Exact-Money Settlement Citadel (Twin Vaults + Gold Bridge)
  // =========================================================================
  _renderA2ACitadel() {
    const node = this.nodeMap.get('a2a-citadel');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // Twin precision-machined gold/obsidian settlement towers (Buyer & Seller Escrow)
    for (const side of [-0.78, 0.78]) {
      this._drawPbrMesh(this.meshes.octPrism, m4.compose([x + side, 0.74, z], [0, Math.PI / 8, 0], [0.64, 3.15, 0.64]), {
        albedo: [0.14, 0.13, 0.16],
        metalness: 0.88,
        roughness: 0.20,
        clearcoat: 0.7,
        emissive: node.accentRGB,
        emissiveStrength: 0.24 + hl * 0.4,
        matMode: 0,
        highlight: hl,
      });
      // Brushed gold cap rings
      this._drawPbrMesh(this.meshes.smallRing, m4.compose([x + side, 3.92, z], [0, t * 0.4 * Math.sign(side), 0], [0.58, 1.2, 0.58]), {
        albedo: [0.92, 0.68, 0.26],
        metalness: 0.96,
        roughness: 0.16,
        emissive: [1.0, 0.72, 0.18],
        emissiveStrength: 0.95,
        matMode: 3,
        highlight: hl,
      });
    }

    // 3 High-Energy x402 Exact-Split Optical Bridges spanning the twin vaults
    for (let i = 0; i < 3; i++) {
      const by = 1.65 + i * 0.92;
      const pulse = 0.85 + 0.35 * Math.sin(t * 3.0 - i * 1.1);
      this._drawPbrMesh(this.meshes.slab, m4.compose([x, by, z], [0, 0, 0], [1.56, 0.12, 0.22]), {
        albedo: [0.95, 0.75, 0.30],
        metalness: 0.5,
        roughness: 0.12,
        emissive: [1.0, 0.68, 0.12],
        emissiveStrength: 1.55 * pulse + hl * 0.4,
        matMode: 2,
        highlight: hl,
      });
    }

    // Floating x402 Escrow Diamond above the bridge
    this._drawPbrMesh(this.meshes.coreInnerCrystal, m4.compose([x, 4.55 + Math.sin(t * 1.9) * 0.1, z], [0, t * 0.7, 0], [0.8, 0.8, 0.8]), {
      albedo: [0.96, 0.78, 0.36],
      metalness: 0.75,
      roughness: 0.12,
      emissive: [1.0, 0.68, 0.14],
      emissiveStrength: 1.7,
      matMode: 5,
      highlight: hl,
    });
  }

  // =========================================================================
  // MONUMENT 5: Shared Economic Budget & Recovery Vault (Hydraulic Gauge Rings + Alerts)
  // =========================================================================
  _renderBudgetVault() {
    const node = this.nodeMap.get('budget-vault');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // Armored titanium cylindrical vault core
    this._drawPbrMesh(this.meshes.cylVault, m4.compose([x, 0.74, z], [0, 0, 0], [1.18, 2.95, 1.18]), {
      albedo: [0.14, 0.15, 0.19],
      metalness: 0.92,
      roughness: 0.22,
      clearcoat: 0.55,
      emissive: this.budgetRatio.alert ? [1.0, 0.24, 0.22] : node.accentRGB,
      emissiveStrength: this.budgetRatio.alert ? 0.42 : 0.14,
      matMode: 0,
      highlight: hl,
    });

    // 6 External armored vertical lock ribs
    for (let i = 0; i < 6; i++) {
      const a = (i / 6) * Math.PI * 2;
      this._drawPbrMesh(
        this.meshes.fin,
        m4.compose([x + Math.cos(a) * 1.24, 2.22, z + Math.sin(a) * 1.24], [0, -a + Math.PI / 2, 0], [1.1, 2.75, 0.65]),
        {
          albedo: [0.24, 0.27, 0.33],
          metalness: 0.94,
          roughness: 0.18,
          matMode: 0,
          highlight: hl,
        }
      );
    }

    // Live Budget Telemetry Gauge Rings (Captured Emerald, Reserved Hold Amber, Alert Crimson)
    const capY = 1.25 + this.budgetRatio.captured * 1.1;
    this._drawPbrMesh(this.meshes.smallRing, m4.compose([x, capY, z], [0, t * 0.2, 0], [1.28, 1.35, 1.28]), {
      albedo: [0.1, 0.1, 0.1],
      metalness: 0.2,
      roughness: 0.1,
      emissive: [0.06, 0.92, 0.66],
      emissiveStrength: 1.5,
      matMode: 2,
      highlight: hl,
    });

    const holdY = capY + 0.55 + this.budgetRatio.reserved * 1.0;
    const holdColor = this.budgetRatio.alert ? [1.0, 0.22, 0.28] : [0.98, 0.66, 0.16];
    const alertPulse = this.budgetRatio.alert ? 1.4 + 1.2 * Math.abs(Math.sin(t * 5.2)) : 1.35;
    this._drawPbrMesh(this.meshes.smallRing, m4.compose([x, holdY, z], [0, -t * 0.35, 0], [1.32, 1.45, 1.32]), {
      albedo: [0.1, 0.1, 0.1],
      metalness: 0.2,
      roughness: 0.1,
      emissive: holdColor,
      emissiveStrength: alertPulse,
      matMode: 2,
      highlight: hl,
    });

    // Top Operator Alert Beacon Orb
    this._drawPbrMesh(this.meshes.beaconOrb, m4.compose([x, 4.35, z], [0, 0, 0], [1.15, 1.15, 1.15]), {
      albedo: [0.9, 0.9, 0.95],
      metalness: 0.2,
      roughness: 0.08,
      emissive: this.budgetRatio.alert ? [1.0, 0.18, 0.26] : [0.96, 0.28, 0.44],
      emissiveStrength: this.budgetRatio.alert ? 2.4 + Math.sin(t * 7.0) * 0.9 : 1.1,
      matMode: 2,
      highlight: hl,
    });
  }

  // =========================================================================
  // MONUMENT 6: Storefront & Fulfillment Foundry (Layered Lifecycle Server Racks)
  // =========================================================================
  _renderStorefrontFoundry() {
    const node = this.nodeMap.get('storefront-foundry');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // 5 Precision-chamfered horizontal commerce stage plates:
    // Carts -> Coupons/Tax -> Orders -> Shipments -> Returns/Refunds
    const stages = [
      { y: 1.05, w: 2.25, d: 1.65, c: [0.14, 0.86, 0.78] },
      { y: 1.72, w: 2.05, d: 1.52, c: [0.16, 0.82, 0.84] },
      { y: 2.39, w: 1.88, d: 1.40, c: [0.10, 0.92, 0.68] },
      { y: 3.06, w: 1.68, d: 1.28, c: [0.22, 0.74, 0.96] },
      { y: 3.73, w: 1.48, d: 1.16, c: [0.96, 0.42, 0.52] },
    ];
    stages.forEach((st, idx) => {
      const wave = 0.65 + 0.45 * Math.sin(t * 2.2 - idx * 0.85);
      // Dark anodized blade chassis
      this._drawPbrMesh(this.meshes.slab, m4.compose([x, st.y, z], [0, 0.35, 0], [st.w, 0.36, st.d]), {
        albedo: [0.12, 0.15, 0.20],
        metalness: 0.88,
        roughness: 0.22,
        clearcoat: 0.65,
        emissive: st.c,
        emissiveStrength: 0.22 * wave + hl * 0.35,
        matMode: 1,
        highlight: hl,
      });
      // Illuminated optical strip between stages
      this._drawPbrMesh(this.meshes.slab, m4.compose([x, st.y + 0.22, z], [0, 0.35, 0], [st.w * 0.88, 0.06, st.d * 0.88]), {
        albedo: [0.1, 0.1, 0.1],
        metalness: 0.2,
        roughness: 0.1,
        emissive: st.c,
        emissiveStrength: 1.35 * wave,
        matMode: 2,
        highlight: hl,
      });
    });
  }

  // =========================================================================
  // MONUMENT 7: Enterprise Finance ERP, WMS & 10-Language SDK Nexus
  // =========================================================================
  _renderErpSdkNexus() {
    const node = this.nodeMap.get('erp-sdk-nexus');
    const hl = this._highlightFor(node.id);
    const [x, , z] = node.pos;
    const t = this.time;
    this._drawTowerBase(node, hl);

    // Central Finance Ledger Obelisk (GL / AP / AR / RevRec / WMS)
    this._drawPbrMesh(this.meshes.octPrism, m4.compose([x, 0.74, z], [0, t * 0.05, 0], [0.96, 3.65, 0.96]), {
      albedo: [0.10, 0.14, 0.22],
      metalness: 0.82,
      roughness: 0.18,
      clearcoat: 0.9,
      emissive: node.accentRGB,
      emissiveStrength: 0.38 + hl * 0.45,
      matMode: 1,
      highlight: hl,
    });

    // 10 Radiating Native Language Binding Optical Transceivers (Rust, Node, Python, Go, Java, Kotlin, Swift, .NET, Ruby/PHP, WASM)
    const count = LANGUAGE_BINDINGS.length;
    for (let i = 0; i < count; i++) {
      const a = (i / count) * Math.PI * 2 + t * 0.12;
      const tierY = i % 2 === 0 ? 1.85 : 3.05;
      const r = 1.48;
      const isPrimary = i < 3; // Rust, Node, Python highlighted brighter
      this._drawPbrMesh(
        this.meshes.sdkTransceiver,
        m4.compose([x + Math.cos(a) * r, tierY, z + Math.sin(a) * r], [0, -a + Math.PI / 2, 0], [1, 1, 1]),
        {
          albedo: isPrimary ? [0.22, 0.30, 0.44] : [0.16, 0.20, 0.28],
          metalness: 0.90,
          roughness: 0.20,
          clearcoat: 0.65,
          emissive: isPrimary ? [0.22, 0.84, 1.0] : [0.38, 0.62, 0.98],
          emissiveStrength: isPrimary ? 1.15 : 0.55,
          matMode: 0,
          highlight: hl,
        }
      );
    }

    // Orbital telemetry crown ring
    this._drawPbrMesh(this.meshes.towerOrbRing, m4.compose([x, 4.55, z], [0.18, -t * 0.28, 0], [0.75, 1, 0.75]), {
      albedo: [0.55, 0.65, 0.80],
      metalness: 0.94,
      roughness: 0.16,
      emissive: [0.38, 0.72, 1.0],
      emissiveStrength: 0.95,
      matMode: 2,
      highlight: hl,
    });
  }

  _renderParticles(coreColor, theme) {
    const gl = this.gl;
    let idx = 0;
    const pushParticle = (x, y, z, r, g, b, size) => {
      if (idx >= this.maxDynamicParticles) return;
      const p3 = idx * 3;
      this.particlePos[p3] = x;
      this.particlePos[p3 + 1] = y;
      this.particlePos[p3 + 2] = z;
      this.particleCol[p3] = r;
      this.particleCol[p3 + 1] = g;
      this.particleCol[p3 + 2] = b;
      this.particleSize[idx] = size;
      idx++;
    };

    // 1. Ambient atmospheric micro-bokeh dust floating in studio light
    for (let i = 0; i < this.ambientCount; i++) {
      const s = this.ambientSeeds[i];
      const a = s.angle + this.time * s.speed;
      const x = Math.cos(a) * s.rad;
      const z = Math.sin(a) * s.rad;
      const y = s.y + Math.sin(this.time * 0.7 + s.bobPhase) * 0.35;
      const c = s.tint > 0.65 ? coreColor : theme.rimLight;
      pushParticle(x, y, z, c[0] * 0.42, c[1] * 0.42, c[2] * 0.42, s.size);
    }

    // 2. Active luminous photon packets & glowing trailing comets along optical conduits
    for (const p of this.packets) {
      const c = this.conduitMap.get(p.conduitId);
      if (!c) continue;
      const trailSteps = p.ambient ? 3 : 6;
      for (let s = 0; s < trailSteps; s++) {
        const tt = p.t - (p.reverse ? -1 : 1) * s * 0.018;
        if (tt < 0 || tt > 1) continue;
        const pos = evalCubicBezier(c.p0, c.p1, c.p2, c.p3, tt);
        const fade = Math.pow(1 - s / trailSteps, 1.5);
        const boost = p.ambient ? 1.1 : 2.1;
        pushParticle(
          pos[0],
          pos[1],
          pos[2],
          p.color[0] * boost * fade,
          p.color[1] * boost * fade,
          p.color[2] * boost * fade,
          p.size * (0.45 + 0.55 * fade)
        );
      }
    }

    if (idx === 0) return;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
    gl.depthMask(false);
    gl.useProgram(this.progParticle.prog);
    gl.uniformMatrix4fv(this.progParticle.uniforms.uViewProj, false, this.viewProj);
    gl.uniform1f(this.progParticle.uniforms.uPixelRatio, this.pixelRatio);

    gl.bindVertexArray(this.particleVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pPosBuf);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.particlePos.subarray(0, idx * 3));
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pColBuf);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.particleCol.subarray(0, idx * 3));
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pSizeBuf);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.particleSize.subarray(0, idx));

    gl.drawArrays(gl.POINTS, 0, idx);
    gl.bindVertexArray(null);
  }
}
