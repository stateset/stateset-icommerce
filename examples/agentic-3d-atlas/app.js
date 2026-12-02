// StateSet iCommerce 3D Atlas — Interactive HUD & Live Agentic Commerce Controller
import {
  AGENT_ROSTER,
  ENGINE_METRICS,
  INITIAL_RECEIPTS,
  LANGUAGE_BINDINGS,
  NODES,
  SCENARIOS,
} from './data.js';
import { Commerce3DEngine } from './engine.js';

const $ = (id) => document.getElementById(id);

function shortHash(seed) {
  let h = 2166136261;
  for (let i = 0; i < seed.length; i++) {
    h ^= seed.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  const a = (h >>> 0).toString(16).padStart(8, '0');
  const b = (Math.imul(h ^ 0x9e3779b9, 2246822519) >>> 0).toString(16).padStart(8, '0');
  return `${a}${b}`;
}

function nowTimeStr() {
  const d = new Date();
  return d.toISOString().slice(11, 23);
}

const state = {
  selectedNodeId: 'kernel-core',
  activeTab: 'arch',
  mode: 'strict', // 'preview' | 'strict' | 'crash'
  scenarioId: SCENARIOS[0].id,
  stepIndex: 0,
  playing: true,
  stepTimer: null,
  hudHidden: false,
  receipts: INITIAL_RECEIPTS.map((r) => ({ ...r })),
  auditVerified: true,
  tamperIndex: -1,
  budget: {
    cap: 1000.0,
    captured: 215.48,
    reserved: 80.0,
    activeHolds: [
      { id: 'res_store_04', principal: 'agent:checkout-prod', amount: '80.000000', ageSec: 18, aging: false },
    ],
    alerts: [],
  },
  lastPayload: SCENARIOS[0].steps[0].payload,
  lastOutbox: SCENARIOS[0].steps[0].outbox,
  lastCommand: SCENARIOS[0].steps[0].command,
};

let engine;
const labelEls = new Map();

function init() {
  const canvas = $('viewport');
  try {
    engine = new Commerce3DEngine(canvas, {
      onFps: (fps) => {
        $('stat-fps').textContent = `${fps} FPS`;
      },
      onSelect: (nodeId) => {
        selectNode(nodeId, false);
      },
      onAutoOrbitChange: (val) => {
        $('btn-orbit').classList.toggle('active', val);
      },
      onLabels: renderProjectedLabels,
    });
  } catch (err) {
    document.body.innerHTML = `<div style="padding:40px;color:#fda4af;font-family:monospace">${err.message}</div>`;
    return;
  }

  window.addEventListener('resize', () => engine.resize());

  // Optionally hydrate live telemetry from local serve.mjs (port 4173 or ?telemetry=1)
  if (location.port === '4173' || location.search.includes('telemetry=1')) {
    fetch('./api/telemetry')
      .then((r) => (r.ok ? r.json() : null))
      .then((t) => {
        if (!t) return;
        if (t.version) $('engine-version').textContent = `v${t.version}`;
        if (t.mcpTotal) $('stat-mcp').textContent = `${t.mcpTotal.toLocaleString()} Tools`;
        if (t.governedCommands) $('stat-governed').textContent = `${t.governedCommands} Governed`;
      })
      .catch(() => {});
  }

  buildLabelElements();
  renderScenariosList();
  renderQuickStations();
  bindControls();
  bindKeyboard();

  // Sync initial budget visual state
  syncBudgetToEngine();
  selectNode('kernel-core', false);
  executeCurrentStep(false);
  updatePlayButton();
  startScenarioLoop();

  engine.start();
  window.__statesetAtlas = { engine, state, launchScenario, selectNode, setMode };
}

function buildLabelElements() {
  const container = $('labels-layer');
  container.innerHTML = '';
  for (const n of NODES) {
    const el = document.createElement('div');
    el.className = 'node-label';
    el.style.setProperty('--node-color', n.accentHex);
    el.innerHTML = `<span class="node-label-dot"></span><span class="node-label-key">${n.hotkey}</span><span class="node-label-text">${n.shortName}</span>`;
    el.addEventListener('click', (e) => {
      e.stopPropagation();
      selectNode(n.id, true);
    });
    container.appendChild(el);
    labelEls.set(n.id, el);
  }
}

function renderProjectedLabels(labels) {
  if (state.hudHidden || !engine.layers.labels) {
    for (const el of labelEls.values()) el.style.display = 'none';
    return;
  }
  const seen = new Set();
  for (const l of labels) {
    seen.add(l.id);
    const el = labelEls.get(l.id);
    if (!el) continue;
    if (!l.visible) {
      el.style.display = 'none';
      continue;
    }
    // Keep 3D projected labels cleanly inside the central viewport between HUD rails
    const inCenterSafe =
      l.x > 395 && l.x < window.innerWidth - 435 && l.y > 190 && l.y < window.innerHeight - 125;
    if (!inCenterSafe && !l.selected) {
      el.style.display = 'none';
      continue;
    }
    el.style.display = 'flex';
    el.style.left = `${l.x.toFixed(1)}px`;
    el.style.top = `${l.y.toFixed(1)}px`;
    const opacity = Math.max(0.38, Math.min(1, 34 / Math.max(12, l.dist)));
    el.style.opacity = l.selected || l.hovered ? '1' : opacity.toFixed(2);
    el.classList.toggle('selected', l.selected || l.hovered);
  }
  for (const [id, el] of labelEls.entries()) {
    if (!seen.has(id)) el.style.display = 'none';
  }
}

function renderScenariosList() {
  const list = $('scenarios-list');
  list.innerHTML = '';
  for (const sc of SCENARIOS) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `scenario-card${sc.id === state.scenarioId ? ' active' : ''}`;
    btn.style.setProperty('--sc-accent', sc.accent);
    btn.innerHTML = `
      <div class="scenario-top">
        <span class="scenario-name">${sc.title}</span>
        <span class="scenario-badge">${sc.badge}</span>
      </div>
      <div class="scenario-desc">${sc.summary}</div>
    `;
    btn.addEventListener('click', () => {
      launchScenario(sc.id);
    });
    list.appendChild(btn);
  }
}

function renderQuickStations() {
  const wrap = $('quick-stations');
  wrap.innerHTML = '';
  for (const n of NODES) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `station-pill${n.id === state.selectedNodeId ? ' active' : ''}`;
    btn.style.setProperty('--st-color', n.accentHex);
    btn.innerHTML = `<span class="sdot"></span><span>${n.hotkey} · ${n.shortName}</span>`;
    btn.addEventListener('click', () => selectNode(n.id, true));
    wrap.appendChild(btn);
  }
}

function renderStepTrack() {
  const sc = SCENARIOS.find((s) => s.id === state.scenarioId);
  const track = $('step-track');
  track.innerHTML = '';
  sc.steps.forEach((st, idx) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `step-pip${idx < state.stepIndex ? ' done' : ''}${idx === state.stepIndex ? ' active' : ''}`;
    btn.textContent = `${idx + 1}. ${st.command.split(' ')[0]}`;
    btn.title = st.title;
    btn.addEventListener('click', () => {
      state.stepIndex = idx;
      executeCurrentStep(true);
    });
    track.appendChild(btn);
  });
}

function selectNode(nodeId, flyCamera = true) {
  const node = NODES.find((n) => n.id === nodeId);
  if (!node) return;
  state.selectedNodeId = nodeId;
  engine.selectedNodeId = nodeId;
  if (flyCamera) engine.focusNode(nodeId);

  $('insp-cat').textContent = node.category;
  $('insp-cat').style.color = node.accentHex;
  $('insp-name').textContent = node.name;
  $('insp-sub').textContent = node.subtitle;
  renderQuickStations();
  renderInspectorTab();
}

function setMode(mode) {
  state.mode = mode;
  engine.setMode(mode);
  document.querySelectorAll('.mode-btn').forEach((b) => {
    b.classList.toggle('active', b.dataset.mode === mode);
  });

  if (mode === 'crash') {
    launchScenario('crash-recovery');
  } else {
    executeCurrentStep(false);
  }
}

function launchScenario(scenarioId) {
  state.scenarioId = scenarioId;
  state.stepIndex = 0;
  state.playing = true;
  if (scenarioId === 'crash-recovery' && state.mode !== 'crash') {
    state.mode = 'crash';
    engine.setMode('crash');
    document.querySelectorAll('.mode-btn').forEach((b) => {
      b.classList.toggle('active', b.dataset.mode === 'crash');
    });
  } else if (scenarioId !== 'crash-recovery' && state.mode === 'crash') {
    state.mode = 'strict';
    engine.setMode('strict');
    document.querySelectorAll('.mode-btn').forEach((b) => {
      b.classList.toggle('active', b.dataset.mode === 'strict');
    });
  }
  renderScenariosList();
  executeCurrentStep(true);
  updatePlayButton();
  startScenarioLoop();
}

function executeCurrentStep(fly = true) {
  const sc = SCENARIOS.find((s) => s.id === state.scenarioId);
  const step = sc.steps[state.stepIndex];
  if (!step) return;

  // In Preview Mode, non-denied write commands become PREVIEW (dry-run, no mutation)
  const effectiveDecision =
    state.mode === 'preview' && step.decision === 'ALLOW' ? 'PREVIEW' : step.decision;

  $('nar-step').textContent = `${sc.title.toUpperCase()} · STEP ${state.stepIndex + 1} / ${sc.steps.length}`;
  const pill = $('nar-decision');
  pill.className = `decision-pill ${effectiveDecision}`;
  pill.textContent =
    effectiveDecision === 'PREVIEW'
      ? 'PREVIEW · DRY-RUN'
      : `${effectiveDecision} · ${step.amount}`;
  $('nar-title').textContent = step.title;
  $('nar-text').textContent =
    effectiveDecision === 'PREVIEW'
      ? `[PREVIEW ONLY — add --apply to mutate] ${step.narrative}`
      : step.narrative;

  state.lastPayload = step.payload;
  state.lastOutbox = step.outbox;
  state.lastCommand = step.command;

  // Drive 3D visuals: optical packet burst, shield deflection, audit block sealing, budget updates
  const pColor = effectiveDecision === 'PREVIEW' ? [0.96, 0.72, 0.14] : step.packetColor;
  engine.triggerPacketBurst(step.conduit, pColor, step.reverse, 7);

  if (step.shieldImpact) {
    engine.triggerShieldImpact(step.focus);
  }

  if (step.sealAudit && effectiveDecision !== 'PREVIEW') {
    appendReceipt(step.command, step.agent, effectiveDecision, step.amount);
  }

  if (step.budgetDelta && effectiveDecision !== 'PREVIEW') {
    applyBudgetDelta(step.budgetDelta);
  }

  if (fly && step.focus) {
    selectNode(step.focus, true);
  } else {
    renderInspectorTab();
  }
  renderStepTrack();
}

function appendReceipt(command, agent, decision, amount) {
  const prev = state.receipts[state.receipts.length - 1];
  const seq = prev ? prev.seq + 1 : 1;
  const prevHash = prev ? prev.hash : '0000000000000000';
  const hash = shortHash(`${seq}:${command}:${agent}:${decision}:${amount}:${prevHash}:${Date.now()}`);
  state.receipts.push({
    seq,
    command,
    agent,
    decision,
    amount,
    prevHash,
    hash,
    ts: nowTimeStr(),
    tampered: false,
  });
  if (state.receipts.length > 18) state.receipts.shift();
  engine.sealAuditBlock();
  $('stat-chain').textContent = `${engine.sealedBlocks} Sealed`;
}

function applyBudgetDelta(delta) {
  const b = state.budget;
  if (delta.reserve) {
    b.reserved = Math.min(b.cap - b.captured, b.reserved + delta.reserve);
    if (delta.triggerAlert) {
      if (!b.activeHolds.some((h) => h.id === 'hold_crash_91')) {
        b.activeHolds.unshift({
          id: 'hold_crash_91',
          principal: 'agent:buyer-alpha',
          amount: '180.000000',
          ageSec: 425,
          aging: true,
        });
      }
      b.alerts = [
        {
          code: 'aging_budget_hold',
          detail: 'Reservation hold_crash_91 (180.000000 USDC) exceeded 300s threshold after simulated SIGKILL.',
        },
        {
          code: 'unresolved_payment',
          detail: 'Payment a2a_pay_91 has dispatch evidence without final capture receipt. Reconcile idempotently.',
        },
      ];
    }
  }
  if (delta.capture) {
    const amt = Math.min(b.reserved, delta.capture);
    b.reserved = Math.max(0, b.reserved - amt);
    b.captured = Math.min(b.cap, b.captured + amt);
    if (delta.clearAlert) {
      b.activeHolds = b.activeHolds.filter((h) => h.id !== 'hold_crash_91');
      b.alerts = [];
    }
  }
  syncBudgetToEngine();
}

function syncBudgetToEngine() {
  const b = state.budget;
  engine.setBudgetState(b.reserved / b.cap, b.captured / b.cap, b.alerts.length > 0);
}

function startScenarioLoop() {
  if (state.stepTimer) clearInterval(state.stepTimer);
  if (!state.playing) return;
  state.stepTimer = setInterval(() => {
    const sc = SCENARIOS.find((s) => s.id === state.scenarioId);
    state.stepIndex = (state.stepIndex + 1) % sc.steps.length;
    executeCurrentStep(false);
  }, 4600);
}

function updatePlayButton() {
  $('btn-play').textContent = state.playing ? '❚❚ Pause Flow' : '▶ Play Flow';
}

function renderInspectorTab() {
  const body = $('inspector-body');
  const node = NODES.find((n) => n.id === state.selectedNodeId) || NODES[0];

  if (state.activeTab === 'arch') {
    let extra = '';
    if (node.id === 'mcp-spire') {
      const { core, extended, experimental } = ENGINE_METRICS.tiers;
      const tot = core + extended + experimental;
      extra = `
        <div>
          <div class="section-label">MCP Stability Tier Distribution (${tot} Commerce Tools)</div>
          <div class="tier-bar">
            <div style="width:${(core / tot) * 100}%;background:#10e8a8"></div>
            <div style="width:${(extended / tot) * 100}%;background:#38bdf8"></div>
            <div style="width:${(experimental / tot) * 100}%;background:#a78bfa"></div>
          </div>
          <div class="tier-legend">
            <span style="color:#10e8a8">Core ${core}</span>
            <span style="color:#38bdf8">Extended ${extended}</span>
            <span style="color:#a78bfa">Experimental ${experimental}</span>
          </div>
        </div>
      `;
    } else if (node.id === 'agent-hive') {
      extra = `
        <div>
          <div class="section-label">20 Configured Specialist Agents</div>
          <div class="roster-grid">
            ${AGENT_ROSTER.slice(0, 12)
              .map(
                (a) => `
              <div class="roster-chip">
                <span class="rn"><span style="width:6px;height:6px;border-radius:50%;background:${a.color}"></span>${a.name}</span>
                <span class="rt">${a.tools}</span>
              </div>
            `
              )
              .join('')}
          </div>
        </div>
      `;
    } else if (node.id === 'erp-sdk-nexus') {
      extra = `
        <div>
          <div class="section-label">Native Multi-Language Binding Topology (10 Targets)</div>
          <div class="roster-grid">
            ${LANGUAGE_BINDINGS.map(
              (b) => `
              <div class="roster-chip">
                <span class="rn">${b.name}</span>
                <span class="rt">${b.status}</span>
              </div>
            `
            ).join('')}
          </div>
        </div>
      `;
    }

    body.innerHTML = `
      <div class="metrics-grid">
        ${node.metrics
          .map(
            (m) => `
          <div class="metric-box">
            <div class="mk">${m.label}</div>
            <div class="mv">${m.value}</div>
          </div>
        `
          )
          .join('')}
      </div>
      <div class="summary-copy">${node.summary}</div>
      ${extra}
      <div>
        <div class="section-label">Verified Safety &amp; Exactness Invariants</div>
        <ul class="bullet-list">
          ${node.invariants.map((inv) => `<li>${inv}</li>`).join('')}
        </ul>
      </div>
      <div>
        <div class="section-label">Authoritative Source Modules</div>
        <div class="crate-tags">
          ${node.crates.map((c) => `<span class="crate-tag">${c}</span>`).join('')}
        </div>
      </div>
    `;
  } else if (state.activeTab === 'audit') {
    const intact = state.tamperIndex < 0;
    body.innerHTML = `
      <div class="action-row">
        <button class="action-btn" id="btn-verify-audit" type="button">✓ Verify Offline Bundle</button>
        <button class="action-btn danger" id="btn-tamper-audit" type="button">${intact ? '⚡ Simulate Tamper' : '↺ Restore Chain'}</button>
      </div>
      <div class="verify-banner ${intact ? 'ok' : 'bad'}">
        ${
          intact
            ? `CHAIN INTACT · ${state.receipts.length} hash-chained receipts verified via SHA-256 + Ed25519 checkpoint (zero DB required).`
            : `TAMPER DETECTED AT BLOCK #${state.receipts[state.tamperIndex]?.seq}! Receipt hash mismatch breaks chain continuity — 3D Audit Ring alerted.`
        }
      </div>
      <div class="section-label">Recent Kernel Audit Receipts (Newest First)</div>
      ${[...state.receipts]
        .reverse()
        .map(
          (r, revIdx) => {
            const origIdx = state.receipts.length - 1 - revIdx;
            const isBad = origIdx === state.tamperIndex;
            return `
          <div class="receipt-item${isBad ? ' tampered' : ''}">
            <div class="receipt-top">
              <span class="receipt-cmd">#${String(r.seq).padStart(3, '0')} · ${r.command}</span>
              <span class="decision-pill ${isBad ? 'DENY' : r.decision}">${isBad ? 'TAMPERED' : r.decision}</span>
            </div>
            <div class="receipt-hash">agent:${r.agent} · ${r.amount} · ${r.ts}</div>
            <div class="receipt-hash">${r.prevHash.slice(0, 8)} → ${isBad ? 'deadbeef0000bad1' : r.hash.slice(0, 12)}</div>
          </div>
        `;
          }
        )
        .join('')}
    `;

    $('btn-verify-audit').addEventListener('click', () => {
      state.tamperIndex = -1;
      engine.setTamperedBlock(-1);
      engine.focusNode('kernel-core');
      renderInspectorTab();
    });
    $('btn-tamper-audit').addEventListener('click', () => {
      if (state.tamperIndex < 0) {
        state.tamperIndex = Math.max(0, state.receipts.length - 2);
        engine.setTamperedBlock(Math.max(1, engine.sealedBlocks - 2));
        engine.focusNode('kernel-core');
      } else {
        state.tamperIndex = -1;
        engine.setTamperedBlock(-1);
      }
      renderInspectorTab();
    });
  } else if (state.activeTab === 'budget') {
    const b = state.budget;
    const avail = Math.max(0, b.cap - b.captured - b.reserved);
    const capPct = (b.captured / b.cap) * 100;
    const resPct = (b.reserved / b.cap) * 100;

    body.innerHTML = `
      <div class="metrics-grid">
        <div class="metric-box"><div class="mk">Asset Cap</div><div class="mv">${b.cap.toFixed(2)} USDC</div></div>
        <div class="metric-box"><div class="mk">Available Exact</div><div class="mv" style="color:#10e8a8">${avail.toFixed(6)}</div></div>
        <div class="metric-box"><div class="mk">Captured Spend</div><div class="mv">${b.captured.toFixed(6)}</div></div>
        <div class="metric-box"><div class="mk">Active Holds</div><div class="mv" style="color:#f59e0b">${b.reserved.toFixed(6)}</div></div>
      </div>
      <div>
        <div class="section-label">Shared SqliteBudgetStore Utilization</div>
        <div class="budget-bar">
          <div class="budget-seg-cap" style="width:${capPct.toFixed(1)}%"></div>
          <div class="budget-seg-hold" style="width:${resPct.toFixed(1)}%"></div>
        </div>
      </div>
      <div class="action-row">
        <button class="action-btn danger" id="btn-sim-crash" type="button">⚡ Inject Aging Hold</button>
        <button class="action-btn" id="btn-reconcile" type="button">✓ Reconcile Holds</button>
      </div>
      <div>
        <div class="section-label">Operator Alerts — paymentAuthority.alerts() (${b.alerts.length})</div>
        ${
          b.alerts.length === 0
            ? `<div class="verify-banner ok">0 active alerts · All shared budget reservations within SLA threshold.</div>`
            : b.alerts
                .map(
                  (a) => `
              <div class="alert-card">
                <div class="alert-title">⚠ ${a.code}</div>
                <div class="alert-meta">${a.detail}</div>
              </div>
            `
                )
                .join('')
        }
      </div>
      <div>
        <div class="section-label">Unified Operation Inspection — inspectOperations()</div>
        ${
          b.activeHolds.length === 0
            ? `<div class="summary-copy">No pending holds. Every settled operation is captured with immutable receipts.</div>`
            : b.activeHolds
                .map(
                  (h) => `
              <div class="receipt-item${h.aging ? ' tampered' : ''}">
                <div class="receipt-top">
                  <span class="receipt-cmd">${h.id}</span>
                  <span class="decision-pill ${h.aging ? 'ALERT' : 'HOLD'}">${h.aging ? `AGING ${h.ageSec}s` : 'ACTIVE HOLD'}</span>
                </div>
                <div class="receipt-hash">${h.principal} · ${h.amount} USDC</div>
              </div>
            `
                )
                .join('')
        }
      </div>
    `;

    $('btn-sim-crash').addEventListener('click', () => {
      applyBudgetDelta({ reserve: 180.0, triggerAlert: true });
      engine.focusNode('budget-vault');
      renderInspectorTab();
    });
    $('btn-reconcile').addEventListener('click', () => {
      applyBudgetDelta({ capture: 180.0, clearAlert: true });
      appendReceipt('paymentAuthority.reconcile', 'sync', 'ALLOW', '180.000000 USDC');
      engine.triggerPacketBurst('budget-to-kernel', [0.06, 0.91, 0.66], false, 8);
      renderInspectorTab();
    });
  } else if (state.activeTab === 'payload') {
    body.innerHTML = `
      <div>
        <div class="section-label">Active Command Invocation (${state.lastCommand})</div>
        <pre class="code-block">${JSON.stringify(state.lastPayload, null, 2)}</pre>
      </div>
      <div>
        <div class="section-label">Transactional SQLite Outbox Event</div>
        <pre class="code-block">${JSON.stringify(state.lastOutbox, null, 2)}</pre>
      </div>
      <div>
        <div class="section-label">Operator Policy Boundary Posture</div>
        <div class="verify-banner ok">
          Mode: ${state.mode.toUpperCase()} · Policy File: kernel/examples/strict-policy.json · Credentials &amp; Principal injected out-of-band by operator.
        </div>
      </div>
    `;
  }
}

function bindControls() {
  // Mode buttons
  document.querySelectorAll('.mode-btn').forEach((btn) => {
    btn.addEventListener('click', () => setMode(btn.dataset.mode));
  });

  // Inspector tabs
  document.querySelectorAll('.tab-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.activeTab = btn.dataset.tab;
      document.querySelectorAll('.tab-btn').forEach((b) => b.classList.toggle('active', b === btn));
      renderInspectorTab();
    });
  });

  // Atmosphere themes
  document.querySelectorAll('#theme-buttons .chip-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      engine.setTheme(btn.dataset.theme);
      document
        .querySelectorAll('#theme-buttons .chip-btn')
        .forEach((b) => b.classList.toggle('active', b === btn));
    });
  });

  // 3D Layer toggles
  document.querySelectorAll('#layer-toggles [data-layer]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const k = btn.dataset.layer;
      engine.layers[k] = !engine.layers[k];
      btn.classList.toggle('active', engine.layers[k]);
    });
  });

  $('btn-orbit').addEventListener('click', () => {
    engine.autoOrbit = !engine.autoOrbit;
    $('btn-orbit').classList.toggle('active', engine.autoOrbit);
  });

  $('bloom-slider').addEventListener('input', (e) => {
    engine.bloomScale = Number(e.target.value) / 100;
  });

  // Playback buttons
  $('btn-play').addEventListener('click', () => {
    state.playing = !state.playing;
    updatePlayButton();
    startScenarioLoop();
  });

  $('btn-step').addEventListener('click', () => {
    const sc = SCENARIOS.find((s) => s.id === state.scenarioId);
    state.stepIndex = (state.stepIndex + 1) % sc.steps.length;
    executeCurrentStep(true);
  });

  $('btn-reset').addEventListener('click', () => {
    engine.resetView();
    engine.autoOrbit = true;
    $('btn-orbit').classList.add('active');
  });

  const toggleHud = () => {
    state.hudHidden = !state.hudHidden;
    $('hud').classList.toggle('hud-hidden', state.hudHidden);
    $('hud-restore-btn').classList.toggle('visible', state.hudHidden);
  };
  $('btn-hud').addEventListener('click', toggleHud);
  $('hud-restore-btn').addEventListener('click', toggleHud);
}

function bindKeyboard() {
  window.addEventListener('keydown', (e) => {
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return;
    if (e.key >= '1' && e.key <= '7') {
      const node = NODES[Number(e.key) - 1];
      if (node) selectNode(node.id, true);
    } else if (e.key === ' ') {
      e.preventDefault();
      state.playing = !state.playing;
      updatePlayButton();
      startScenarioLoop();
    } else if (e.key.toLowerCase() === 'r') {
      engine.resetView();
    } else if (e.key.toLowerCase() === 'h') {
      state.hudHidden = !state.hudHidden;
      $('hud').classList.toggle('hud-hidden', state.hudHidden);
      $('hud-restore-btn').classList.toggle('visible', state.hudHidden);
    }
  });
}

window.addEventListener('DOMContentLoaded', init);
