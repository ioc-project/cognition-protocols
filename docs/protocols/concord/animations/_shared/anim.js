// CONCORD Animation Engine — shared by all 5 protocol animations
// viewBox: 1200×720, scale 0.6 from Revideo coordinates

const C = {
  bg: '#000000',
  agentFill: '#05080B',
  agentStroke: '#A3C3ED',
  agentStrokeHL: '#FFA91F',
  agentStrokeRelay: '#657585',
  arrowCyan: '#17BFFF',
  arrowOrange: '#FFA91F',
  arrowBlue: '#A3C3ED',
  arrowGrey: '#657585',
  successStroke: '#3DB853',
  phaseName: '#FFA91F',
  textTitle: '#A3C3ED',
  textHL: '#FFA91F',
  textSub: '#7F8FA4',
  textNote: '#657585',
};

const BOX_W = 160, BOX_H = 64;
const SVG_NS = 'http://www.w3.org/2000/svg';

function ns(tag, attrs) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) el.setAttribute(k, String(v));
  return el;
}

function wait(ms) {
  return new Promise(r => setTimeout(r, ms));
}

function tick() {
  return new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
}

// Find the point on the edge of the box centered at [cx,cy] along the ray toward [tx,ty].
// pad = gap between box edge and arrow tip.
function edgePoint([cx, cy], [tx, ty], pad) {
  pad = pad || 16;
  const dx = tx - cx, dy = ty - cy;
  if (Math.abs(dx) < 0.1 && Math.abs(dy) < 0.1) return [cx, cy];
  const hw = BOX_W / 2 + pad;
  const hh = BOX_H / 2 + pad;
  const sx = Math.abs(dx) > 0.001 ? hw / Math.abs(dx) : Infinity;
  const sy = Math.abs(dy) > 0.001 ? hh / Math.abs(dy) : Infinity;
  const s = Math.min(sx, sy);
  return [cx + dx * s, cy + dy * s];
}

// Animate an arrow from `from` center to `to` center, with label and color.
// dur: total draw duration in ms (default 700). Returns promise resolving after draw+hold+retract.
async function sendArrow(layer, from, to, label, color, dur) {
  dur = dur || 700;
  const [sx, sy] = edgePoint(from, to);
  const [ex, ey] = edgePoint(to, from);
  const dx = ex - sx, dy = ey - sy;
  const len = Math.hypot(dx, dy);
  const angle = Math.atan2(dy, dx);
  const mx = (sx + ex) / 2;
  const my = (sy + ey) / 2 - 20;

  const line = ns('line', {
    x1: sx.toFixed(1), y1: sy.toFixed(1), x2: ex.toFixed(1), y2: ey.toFixed(1),
    stroke: color, 'stroke-width': '2.5', 'stroke-linecap': 'round',
    'stroke-dasharray': len.toFixed(1),
  });
  line.style.strokeDashoffset = len.toFixed(1);

  const hs = 11;
  const pts = [
    [ex, ey],
    [ex - hs * Math.cos(angle - 0.45), ey - hs * Math.sin(angle - 0.45)],
    [ex - hs * Math.cos(angle + 0.45), ey - hs * Math.sin(angle + 0.45)],
  ].map(p => p.map(n => n.toFixed(2)).join(',')).join(' ');
  const head = ns('polygon', { points: pts, fill: color });
  head.style.opacity = '0';

  const lbl = ns('text', {
    x: mx.toFixed(1), y: my.toFixed(1), fill: color,
    'font-size': '13', 'text-anchor': 'middle',
    'font-family': "'Inter','Helvetica Neue',Arial,sans-serif",
    'font-weight': '500',
  });
  lbl.style.opacity = '0';
  lbl.textContent = label;

  layer.appendChild(line);
  layer.appendChild(head);
  layer.appendChild(lbl);

  await tick();

  // Draw forward
  line.style.transition = `stroke-dashoffset ${dur}ms linear`;
  line.style.strokeDashoffset = '0';

  await wait(dur * 0.45);
  lbl.style.transition = 'opacity 0.15s';
  lbl.style.opacity = '1';

  await wait(dur * 0.45);
  head.style.transition = 'opacity 0.1s';
  head.style.opacity = '1';

  await wait(dur * 0.1 + 300);

  // Retract from tail
  lbl.style.transition = 'opacity 0.15s';
  lbl.style.opacity = '0';
  const retDur = Math.round(dur * 0.6);
  line.style.transition = `stroke-dashoffset ${retDur}ms linear`;
  line.style.strokeDashoffset = String(-len.toFixed(1));

  await wait(retDur * 0.7);
  head.style.transition = `opacity ${retDur * 0.3}ms linear`;
  head.style.opacity = '0';
  await wait(retDur * 0.3);

  line.remove(); head.remove(); lbl.remove();
}

// Ensure style.stroke is set so CSS transitions fire (SVG attrs don't trigger them).
function _initStroke(rectEl) {
  if (!rectEl.style.stroke) {
    rectEl.style.stroke = window.getComputedStyle(rectEl).stroke;
  }
}

// Brief white pulse on agent box rect (indicates decision / receipt).
async function pulseBox(rectEl, resetColor) {
  resetColor = resetColor || C.agentStroke;
  _initStroke(rectEl);
  rectEl.style.transition = 'stroke 0.15s';
  rectEl.style.stroke = '#FFFFFF';
  await wait(150);
  rectEl.style.transition = 'stroke 0.45s';
  rectEl.style.stroke = resetColor;
  await wait(450);
}

// Dim grey flash — box received a message but is ignoring it.
async function ghostPulseBox(rectEl) {
  _initStroke(rectEl);
  rectEl.style.transition = 'stroke 0.12s';
  rectEl.style.stroke = '#9AAABB';
  await wait(120);
  rectEl.style.transition = 'stroke 0.3s';
  rectEl.style.stroke = C.agentStrokeRelay;
  await wait(300);
}

// Flash box to color then reset — for success/failure indicators.
async function flashBox(rectEl, color, resetColor, dur) {
  dur = dur || 200;
  _initStroke(rectEl);
  rectEl.style.transition = `stroke ${dur}ms`;
  rectEl.style.stroke = color;
  await wait(dur);
  rectEl.style.transition = `stroke ${dur * 2.5}ms`;
  rectEl.style.stroke = resetColor || C.agentStroke;
  await wait(dur * 2.5);
}

// Fade phase label to new text.
async function setPhaseText(el, text) {
  el.style.transition = 'opacity 0.2s';
  el.style.opacity = '0';
  await wait(200);
  el.textContent = text;
  el.style.opacity = '1';
  await wait(200);
}

// Draw all 6 static mesh lines for a full mesh of positions.
function addMeshLines(layer, positions) {
  for (let i = 0; i < positions.length; i++) {
    for (let j = i + 1; j < positions.length; j++) {
      const [x1, y1] = positions[i];
      const [x2, y2] = positions[j];
      layer.appendChild(ns('line', {
        x1: x1.toFixed(1), y1: y1.toFixed(1),
        x2: x2.toFixed(1), y2: y2.toFixed(1),
        stroke: C.arrowGrey, 'stroke-width': '1.5', opacity: '0.2',
      }));
    }
  }
}

// Player: drives an array of async step functions with play/pause/step controls.
class Player {
  constructor(steps, btnPlay, btnStep, cntEl) {
    this.steps = steps;
    this.btnPlay = btnPlay;
    this.btnStep = btnStep;
    this.cntEl = cntEl;
    this.idx = 0;
    this.paused = true;
  }

  async play() {
    if (!this.paused) return;
    this.paused = false;
    this._ui();
    while (!this.paused) {
      if (this.idx >= this.steps.length) {
        this.idx = 0;
        await wait(2000);
        if (this.paused) break;
      }
      await this.steps[this.idx]();
      this.idx++;
      this._ui();
      if (!this.paused) await wait(350);
    }
  }

  pause() {
    this.paused = true;
    this._ui();
  }

  toggle() {
    if (this.paused) this.play();
    else this.pause();
  }

  async stepFwd() {
    if (!this.paused) return;
    if (this.idx >= this.steps.length) this.idx = 0;
    await this.steps[this.idx]();
    this.idx++;
    this._ui();
  }

  _ui() {
    if (this.btnPlay) this.btnPlay.textContent = this.paused ? '▶' : '⏸';
    if (this.cntEl) this.cntEl.textContent = `${this.idx} / ${this.steps.length}`;
  }
}
