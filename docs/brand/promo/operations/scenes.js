// MatchPay · "les opérations en 60 secondes". A deterministic motion piece: every frame is a pure
// function of t (seconds), so the renderer can capture exact frames at any rate.
// Identity v2: midnight #0F1026, violet #7C3AED / #8B5CF6, amber #F59E0B ONLY for the "matched" moment.
/* eslint-disable no-unused-vars */
const DURATION = 60;
const W = 1920, H = 1080;
const cv = document.getElementById('c');
const ctx = cv.getContext('2d');

const C = {
	mid: '#0F1026', s1: '#16173A', s2: '#1D1E47', s3: '#26285A', line: 'rgba(167,139,250,0.22)', lineStrong: 'rgba(167,139,250,0.5)',
	violet: '#7C3AED', v2: '#8B5CF6', v3: '#A78BFA', v4: '#C4B5FD', amber: '#F59E0B', mist: '#F4F4F6', t2: '#CFCFE0', t3: '#9494B0', t4: '#6B6B8A',
	red: '#F87171', white: '#FFFFFF'
};
const F = { d: 'SG', s: 'IN', m: 'MO', a: 'AR' };

// ---------------------------------------------------------------- math
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const seg = (t, a, b) => clamp((t - a) / (b - a));
const eo = (x) => 1 - Math.pow(1 - x, 3);
const eio = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
const eback = (x) => { const c1 = 1.70158, c3 = c1 + 1; return 1 + c3 * Math.pow(x - 1, 3) + c1 * Math.pow(x - 1, 2); };
const eexp = (x) => (x >= 1 ? 1 : 1 - Math.pow(2, -10 * x));
const win = (t, a, b, fi = 0.35, fo = 0.35) => Math.min(eo(seg(t, a, a + fi)), 1 - seg(t, b - fo, b));
function rng(seed) { return () => { seed |= 0; seed = (seed + 0x6d2b79f5) | 0; let x = Math.imul(seed ^ (seed >>> 15), 1 | seed); x = (x + Math.imul(x ^ (x >>> 7), 61 | x)) ^ x; return ((x ^ (x >>> 14)) >>> 0) / 4294967296; }; }
const bez = (p0, p1, p2, p3, u) => { const v = 1 - u; return v * v * v * p0 + 3 * v * v * u * p1 + 3 * v * u * u * p2 + u * u * u * p3; };
const fmtInt = (n) => Math.round(n).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ' ');

// ---------------------------------------------------------------- drawing
function font(size, f = 's', w = 400) { return `${w} ${size}px ${F[f]}`; }
function measure(s, size, f = 's', w = 400) { ctx.save(); ctx.font = font(size, f, w); const m = ctx.measureText(s).width; ctx.restore(); return m; }
function txt(s, x, y, o = {}) {
	const { size = 28, f = 's', w = 400, c = C.mist, a = 1, al = 'left', bl = 'alphabetic', glow = 0, gc } = o;
	if (a <= 0.003) return;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.font = font(size, f, w);
	ctx.fillStyle = c;
	ctx.textAlign = al;
	ctx.textBaseline = bl;
	ctx.direction = f === 'a' ? 'rtl' : 'ltr';
	if (glow) { ctx.shadowColor = gc || c; ctx.shadowBlur = glow; }
	ctx.fillText(s, x, y);
	ctx.restore();
}
// Text revealed left-to-right by a clip (kinetic titles).
function txtReveal(s, x, y, p, o = {}) {
	if (p <= 0) return;
	const wdt = measure(s, o.size || 28, o.f || 's', o.w || 400);
	ctx.save();
	ctx.beginPath();
	ctx.rect(x - 4, y - (o.size || 28) * 1.2, (wdt + 8) * eo(p), (o.size || 28) * 1.6);
	ctx.clip();
	txt(s, x + (1 - eo(p)) * -18, y, { ...o, a: (o.a ?? 1) * clamp(p * 2) });
	ctx.restore();
}
function typed(s, p) { return s.slice(0, Math.floor(s.length * clamp(p))); }
function rr(x, y, w, h, r) { ctx.beginPath(); ctx.roundRect(x, y, w, h, r); }
function card(x, y, w, h, o = {}) {
	const { r = 14, fill = C.s1, stroke = C.line, a = 1, glow = 0, gc = C.violet, lw = 1.5 } = o;
	if (a <= 0.003) return;
	ctx.save();
	ctx.globalAlpha *= a;
	if (glow) { ctx.shadowColor = gc; ctx.shadowBlur = glow; }
	rr(x, y, w, h, r);
	ctx.fillStyle = fill;
	ctx.fill();
	ctx.shadowBlur = 0;
	if (stroke) { ctx.strokeStyle = stroke; ctx.lineWidth = lw; ctx.stroke(); }
	ctx.restore();
}
function chip(s, x, y, o = {}) {
	const { size = 18, f = 's', w = 500, c = C.mist, bg = C.s3, bd = null, a = 1, al = 'left', glow = 0, gc } = o;
	const tw = measure(s, size, f, w), pw = tw + size * 1.2, ph = size * 1.75;
	const x0 = al === 'center' ? x - pw / 2 : al === 'right' ? x - pw : x;
	card(x0, y - ph / 2, pw, ph, { r: ph / 2, fill: bg, stroke: bd, a, glow, gc: gc || bg });
	txt(s, x0 + pw / 2, y + 1, { size, f, w, c, a, al: 'center', bl: 'middle' });
	return pw;
}
function seg2(x1, y1, x2, y2, o = {}) {
	const { c = C.line, lw = 2, a = 1, p = 1, dash = null, glow = 0, off = 0 } = o;
	if (a <= 0.003 || p <= 0) return;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.strokeStyle = c;
	ctx.lineWidth = lw;
	ctx.lineCap = 'round';
	if (dash) { ctx.setLineDash(dash); ctx.lineDashOffset = off; }
	if (glow) { ctx.shadowColor = c; ctx.shadowBlur = glow; }
	ctx.beginPath();
	ctx.moveTo(x1, y1);
	ctx.lineTo(lerp(x1, x2, p), lerp(y1, y2, p));
	ctx.stroke();
	ctx.restore();
}
function curve(pts, o = {}) { // cubic: [x0,y0,x1,y1,x2,y2,x3,y3], drawn up to p
	const { c = C.line, lw = 2, a = 1, p = 1, glow = 0, dash = null, off = 0 } = o;
	if (a <= 0.003 || p <= 0) return;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.strokeStyle = c;
	ctx.lineWidth = lw;
	ctx.lineCap = 'round';
	if (dash) { ctx.setLineDash(dash); ctx.lineDashOffset = off; }
	if (glow) { ctx.shadowColor = c; ctx.shadowBlur = glow; }
	ctx.beginPath();
	const n = 40;
	for (let i = 0; i <= n * p; i++) {
		const u = i / n;
		const x = bez(pts[0], pts[2], pts[4], pts[6], u), y = bez(pts[1], pts[3], pts[5], pts[7], u);
		if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
	}
	ctx.stroke();
	ctx.restore();
}
const onCurve = (pts, u) => [bez(pts[0], pts[2], pts[4], pts[6], u), bez(pts[1], pts[3], pts[5], pts[7], u)];
function dot(x, y, r, c, a = 1, glow = 0) {
	if (a <= 0.003) return;
	ctx.save();
	ctx.globalAlpha *= a;
	if (glow) { ctx.shadowColor = c; ctx.shadowBlur = glow; }
	ctx.fillStyle = c;
	ctx.beginPath();
	ctx.arc(x, y, r, 0, Math.PI * 2);
	ctx.fill();
	ctx.restore();
}
function ring(x, y, r, c, lw, p = 1, a = 1, glow = 0, start = -Math.PI / 2) {
	if (a <= 0.003 || p <= 0) return;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.strokeStyle = c;
	ctx.lineWidth = lw;
	ctx.lineCap = 'round';
	if (glow) { ctx.shadowColor = c; ctx.shadowBlur = glow; }
	ctx.beginPath();
	ctx.arc(x, y, r, start, start + Math.PI * 2 * p);
	ctx.stroke();
	ctx.restore();
}
function check(x, y, s, c, p, lw = 4, a = 1, glow = 0) { // check mark of size s centred at x,y
	if (p <= 0 || a <= 0.003) return;
	const pts = [[-0.42, 0.02], [-0.12, 0.32], [0.45, -0.32]];
	const l1 = Math.hypot(0.3, 0.3), l2 = Math.hypot(0.57, 0.64), L = l1 + l2;
	const d = p * L;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.strokeStyle = c;
	ctx.lineWidth = lw;
	ctx.lineCap = 'round';
	ctx.lineJoin = 'round';
	if (glow) { ctx.shadowColor = c; ctx.shadowBlur = glow; }
	ctx.beginPath();
	ctx.moveTo(x + pts[0][0] * s, y + pts[0][1] * s);
	if (d <= l1) { const u = d / l1; ctx.lineTo(x + lerp(pts[0][0], pts[1][0], u) * s, y + lerp(pts[0][1], pts[1][1], u) * s); }
	else { ctx.lineTo(x + pts[1][0] * s, y + pts[1][1] * s); const u = (d - l1) / l2; ctx.lineTo(x + lerp(pts[1][0], pts[2][0], u) * s, y + lerp(pts[1][1], pts[2][1], u) * s); }
	ctx.stroke();
	ctx.restore();
}
function key(k, x, y, o = {}) { // keyboard key cap
	const { a = 1, pressed = 0, hot = false } = o;
	const dy = pressed * 4;
	card(x - 26, y - 24 + 6, 52, 50, { r: 10, fill: '#0a0b1e', stroke: null, a });
	card(x - 26, y - 24 + dy, 52, 48, { r: 10, fill: hot ? C.violet : C.s3, stroke: hot ? C.v3 : C.lineStrong, a, glow: hot ? 24 : 0 });
	txt(k, x, y + dy + 1, { size: 24, f: 'm', w: 500, al: 'center', bl: 'middle', a });
}

// The MatchPay mark (from matchpay-mark-color-on-dark.svg, viewBox 86×48), drawn progressively.
function mark(cx, cy, s, p = 1, a = 1, flash = 0) {
	if (a <= 0.003) return;
	ctx.save();
	ctx.globalAlpha *= a;
	ctx.translate(cx, cy);
	ctx.scale(s, s);
	ctx.translate(-37.5, -24);
	const pb = eo(seg(p, 0, 0.32)), pb2 = eo(seg(p, 0.08, 0.38));
	ctx.save(); ctx.translate((1 - pb) * -30, 0); ctx.globalAlpha *= pb;
	ctx.fillStyle = C.violet; ctx.beginPath(); ctx.moveTo(6, 8); ctx.lineTo(28, 8); ctx.lineTo(21, 16); ctx.lineTo(6, 16); ctx.closePath(); ctx.fill(); ctx.restore();
	ctx.save(); ctx.translate((1 - pb2) * -30, 0); ctx.globalAlpha *= pb2;
	ctx.fillStyle = C.v2; ctx.beginPath(); ctx.moveTo(6, 31); ctx.lineTo(24, 31); ctx.lineTo(17, 39); ctx.lineTo(6, 39); ctx.closePath(); ctx.fill(); ctx.restore();
	const ps = eio(seg(p, 0.28, 0.52));
	ctx.strokeStyle = C.v2; ctx.lineWidth = 4;
	if (ps > 0) {
		ctx.beginPath(); ctx.moveTo(24, 10.5); ctx.lineTo(lerp(24, 37, ps), lerp(10.5, 22, ps)); ctx.stroke();
		ctx.beginPath(); ctx.moveTo(20, 36.5); ctx.lineTo(lerp(20, 37, ps), lerp(36.5, 26, ps)); ctx.stroke();
	}
	const pr = eio(seg(p, 0.48, 0.8));
	if (pr > 0) {
		ctx.save();
		ctx.strokeStyle = C.amber; ctx.lineWidth = 5;
		if (flash) { ctx.shadowColor = C.amber; ctx.shadowBlur = 30 * flash; }
		ctx.beginPath(); ctx.arc(52, 24, 13, Math.PI, Math.PI + Math.PI * 2 * pr); ctx.stroke(); ctx.restore();
	}
	const pc = seg(p, 0.78, 1);
	if (pc > 0) {
		ctx.strokeStyle = C.white; ctx.lineWidth = 3.5; ctx.lineCap = 'square';
		const a0 = [46, 24.5], a1 = [50.5, 29], a2 = [59, 19.5];
		const l1 = Math.hypot(4.5, 4.5), l2 = Math.hypot(8.5, 9.5), d = eo(pc) * (l1 + l2);
		ctx.beginPath(); ctx.moveTo(...a0);
		if (d <= l1) ctx.lineTo(lerp(a0[0], a1[0], d / l1), lerp(a0[1], a1[1], d / l1));
		else { ctx.lineTo(...a1); const u = (d - l1) / l2; ctx.lineTo(lerp(a1[0], a2[0], u), lerp(a1[1], a2[1], u)); }
		ctx.stroke();
	}
	ctx.restore();
}

// ---------------------------------------------------------------- persistent layers
const R0 = rng(7);
const DUST = Array.from({ length: 140 }, () => ({ x: R0() * W, y: R0() * H, r: 0.6 + R0() * 1.6, sp: 4 + R0() * 14, ph: R0() * 6.28 }));
function background(t) {
	ctx.fillStyle = C.mid;
	ctx.fillRect(0, 0, W, H);
	const blobs = [[0.25, 0.3, 0.15], [0.78, 0.62, 0.12], [0.5, 0.95, 0.08]];
	blobs.forEach(([bx, by, al], i) => {
		const x = (bx + 0.05 * Math.sin(t * 0.13 + i * 2)) * W, y = (by + 0.05 * Math.cos(t * 0.11 + i)) * H;
		const g = ctx.createRadialGradient(x, y, 0, x, y, 760);
		g.addColorStop(0, `rgba(124,58,237,${al})`);
		g.addColorStop(1, 'rgba(124,58,237,0)');
		ctx.fillStyle = g;
		ctx.fillRect(0, 0, W, H);
	});
	ctx.save();
	ctx.strokeStyle = 'rgba(167,139,250,0.045)';
	ctx.lineWidth = 1;
	const off = (t * 10) % 64;
	ctx.beginPath();
	for (let x = -64 + off; x < W; x += 64) { ctx.moveTo(x, 0); ctx.lineTo(x, H); }
	for (let y = -64 + off * 0.5; y < H; y += 64) { ctx.moveTo(0, y); ctx.lineTo(W, y); }
	ctx.stroke();
	ctx.restore();
	for (const d of DUST) {
		const y = (d.y - t * d.sp + H * 10) % H;
		dot(d.x + Math.sin(t * 0.5 + d.ph) * 8, y, d.r, C.v4, 0.12 + 0.1 * Math.sin(t + d.ph));
	}
}
function vignette() {
	const g = ctx.createRadialGradient(W / 2, H / 2, H * 0.35, W / 2, H / 2, H * 1.05);
	g.addColorStop(0, 'rgba(5,5,18,0)');
	g.addColorStop(1, 'rgba(5,5,18,0.6)');
	ctx.fillStyle = g;
	ctx.fillRect(0, 0, W, H);
}

const CHAPTERS = [
	{ n: '01', title: 'Moteur de collecte', a: 7.4, b: 27.2 },
	{ n: '02', title: 'Plateforme BI', a: 27.2, b: 35.2 },
	{ n: '03', title: 'Bank Match', a: 35.2, b: 45.2 },
	{ n: '04', title: 'Agent de processus', a: 45.2, b: 54.2 },
	{ n: '05', title: 'Garanties', a: 54.2, b: 57.4 }
];
function chrome(t) {
	const a = win(t, 7.2, 57.6, 0.6, 0.5);
	if (a <= 0) return;
	mark(92, 64, 0.72, 1, a);
	txt('MatchPay', 128, 74, { size: 26, f: 'd', w: 700, a });
	chip('Démo · données synthétiques', W - 64, 62, { size: 16, al: 'right', bg: 'rgba(124,58,237,0.18)', bd: C.line, c: C.v4, a });
	const x0 = 120, x1 = W - 120, y = 1032, gap = 14, wseg = (x1 - x0 - gap * 4) / 5;
	CHAPTERS.forEach((ch, i) => {
		const sx = x0 + i * (wseg + gap);
		const fill = seg(t, ch.a, ch.b);
		const active = t >= ch.a && t < ch.b;
		rr(sx, y, wseg, 4, 2); ctx.save(); ctx.globalAlpha = a; ctx.fillStyle = 'rgba(167,139,250,0.18)'; ctx.fill(); ctx.restore();
		if (fill > 0) { rr(sx, y, wseg * fill, 4, 2); ctx.save(); ctx.globalAlpha = a; ctx.fillStyle = C.v3; if (active) { ctx.shadowColor = C.v2; ctx.shadowBlur = 12; } ctx.fill(); ctx.restore(); }
		txt(`${ch.n}  ${ch.title}`, sx, y - 12, { size: 16, f: 's', w: active ? 600 : 400, c: active ? C.mist : C.t4, a });
	});
}
function chapterTitle(t, a, b, num, title, sub) {
	const al = win(t, a, b, 0.3, 0.4);
	if (al <= 0) return;
	const p = seg(t, a, a + 0.9);
	txtReveal(num, 120, 176, seg(t, a, a + 0.5), { size: 22, f: 'm', w: 500, c: C.v3, a: al });
	txtReveal(title, 172, 178, p, { size: 50, f: 'd', w: 700, a: al });
	if (sub) txt(sub, 172, 222, { size: 22, c: C.t3, a: al * eo(seg(t, a + 0.5, a + 1.1)) });
}
function caption(s, t, a, b, y = 968, x = W / 2, size = 24) {
	const al = win(t, a, b, 0.4, 0.4);
	if (al <= 0) return;
	txt(s, x, y + (1 - eo(seg(t, a, a + 0.5))) * 10, { size, c: C.t2, al: 'center', a: al });
}
function camera(t, a, b, fn) {
	const z = 1 + 0.03 * eio(seg(t, a, b));
	ctx.save();
	ctx.translate(W / 2, H / 2 + 20);
	ctx.scale(z, z);
	ctx.translate(-W / 2, -H / 2 - 20);
	fn();
	ctx.restore();
}

// ---------------------------------------------------------------- scene 0 · intro (0 – 7.4)
const R1 = rng(42);
const SCRAPS = ['VIR SARL BOUCHAMA BAT', 'FA-2026-0012', 'REJET CHQ 0045821', '1 147 000,00', 'export_factures.xlsx', 'odoo-server.log', 'releve_nov.csv', 'CHQ 4410982', 'VIR ETS BENALI MED', '573 500,00', 'بن علي محمد', 'clients.csv', 'FRAIS TENUE CPTE', 'FA 2026-0031', 'account.payment', 'budget_2026.xlsx', '210 000,00', 'VIR RECU DE SNC MEZIANE'];
const PARTS = Array.from({ length: 230 }, (_, i) => ({
	x: R1() * W, y: R1() * H, vx: (R1() - 0.5) * 60, vy: (R1() - 0.5) * 40, ph: R1() * 6.28, d: R1() * 0.6,
	kind: i % 3, s: SCRAPS[i % SCRAPS.length], rot: (R1() - 0.5) * 0.5, sc: 0.6 + R1() * 0.7
}));
function sceneIntro(t) {
	if (t > 7.6) return;
	const out = 1 - seg(t, 6.8, 7.5);
	for (const q of PARTS) {
		const pin = eo(seg(t, q.d * 0.8, q.d * 0.8 + 0.8));
		const pa = eio(seg(t, 3.0 + q.d, 4.2 + q.d * 0.5));
		let x = q.x + q.vx * t + Math.sin(t * 0.9 + q.ph) * 18, y = q.y + q.vy * t + Math.cos(t * 0.7 + q.ph) * 14;
		x = lerp(x, 960, pa); y = lerp(y, 480, pa);
		const a = pin * (1 - pa) * 0.85;
		if (a <= 0.01) continue;
		ctx.save();
		ctx.translate(x, y);
		ctx.rotate(q.rot * (1 - pa));
		ctx.scale(q.sc * (1 - 0.7 * pa), q.sc * (1 - 0.7 * pa));
		if (q.kind === 0) {
			card(-46, -30, 92, 60, { r: 6, fill: C.s2, stroke: C.line, a });
			for (let k = 0; k < 4; k++) seg2(-34, -16 + k * 11, k === 0 ? 10 : 30 - k * 6, -16 + k * 11, { c: k === 0 ? C.v3 : C.t4, lw: 3, a });
		} else if (q.kind === 1) {
			txt(q.s, 0, 0, { size: 20, f: /[؀-ۿ]/.test(q.s) ? 'a' : 'm', c: C.t3, a, al: 'center' });
		} else dot(0, 0, 3, C.v3, a, 10);
		ctx.restore();
	}
	const g = ctx.createRadialGradient(960, 480, 0, 960, 480, 700);
	g.addColorStop(0, `rgba(15,16,38,${0.85 * seg(t, 0.3, 1.2)})`);
	g.addColorStop(1, 'rgba(15,16,38,0)');
	ctx.fillStyle = g;
	ctx.fillRect(0, 0, W, H);
	txt('Des milliers de virements chaque mois.', 960, 500, { size: 54, f: 'd', w: 600, al: 'center', a: win(t, 0.4, 1.75) });
	txt('Des fichiers, un ERP, des journaux, des postes.', 960, 500, { size: 54, f: 'd', w: 600, al: 'center', a: win(t, 1.65, 2.95) });
	const q = win(t, 2.85, 3.95, 0.3, 0.45);
	txt('Qui a payé quoi ?', 960, 520, { size: 110, f: 'd', w: 700, al: 'center', a: q, glow: 30, gc: C.violet });
	// The mark assembles, the check lands (amber moment), the name appears.
	const mp = seg(t, 3.9, 5.25);
	const slide = eio(seg(t, 5.4, 6.1));
	const mx = lerp(960, 640, slide), my = lerp(470, 470, slide);
	const flash = Math.max(0, 1 - Math.abs(t - 5.3) / 0.5);
	if (t > 5.2 && t < 6.4) { const w = seg(t, 5.2, 6.4); ring(mx + 2.2 * 14.5 * 4.6 - 30, my, 60 + 600 * eo(w), C.amber, 3, 1, (1 - w) * 0.6 * out); }
	mark(mx, my, 4.6, mp, out, flash);
	const wp = seg(t, 5.7, 6.5);
	txtReveal('MatchPay', 830, 515, wp, { size: 140, f: 'd', w: 700, a: out });
	txt('Chaque virement, son client. Chaque facture, son paiement.', 960, 650, { size: 34, c: C.t2, al: 'center', a: out * eo(seg(t, 6.0, 6.5)) });
	txt('Plateforme de données financières · 100 % sur site · Kodikos 3.0', 960, 702, { size: 22, c: C.v3, al: 'center', a: out * eo(seg(t, 6.2, 6.7)) });
}

// ---------------------------------------------------------------- scene 1 · discovery gate (7.4 – 19.3)
const HUB = [700, 620];
const NODES = [
	{ label: 'Serveur ERP · Odoo', sub: '127.0.0.1:8069 · ouvert', ang: -150, cols: ['id', 'write_date', 'partner_id', 'amount'], open: true },
	{ label: 'PostgreSQL', sub: ':5432 · fermé', ang: -90, cols: [], open: false },
	{ label: 'Partage Compta/', sub: 'clients.csv', ang: -30, cols: ['CodeClient', 'RaisonSociale', 'NIF', 'Tel'], approve: true },
	{ label: 'Banque/', sub: 'releve_novembre_2026.csv', ang: 30, cols: ['date', 'label', 'amount', 'reference'], approve: true },
	{ label: 'Journaux', sub: 'odoo-server.log', ang: 90, cols: ['ts', 'level', 'logger', 'message'] },
	{ label: 'Poste comptable', sub: 'télémétrie consentie', ang: 150, cols: ['app', 'action', 'clics'] }
].map((n, i) => ({ ...n, i, x: HUB[0] + Math.cos((n.ang * Math.PI) / 180) * 440, y: HUB[1] + Math.sin((n.ang * Math.PI) / 180) * 290 }));
const LANES = [
	{ title: 'p ≥ 0,85 · Accepté', c: C.v3, items: [['releve_novembre_2026.csv', 'bank_statement', '0,97', 3], ['clients.csv', 'customer_master', '0,97', 2], ['export_factures_ouvertes.xlsx', 'ar_invoices', '0,97', 2], ['odoo-server.log', 'erp_event_log', '0,90', 4]] },
	{ title: '0,50 ≤ p < 0,85 · Système 2', c: C.v2, items: [['caisse.sqlite · journal', 'custom_app_log', '0,68', 5]] },
	{ title: 'p < 0,50 · Revue humaine', c: C.t3, items: [['releve_octobre_2026.pdf', 'OCR non disponible', '0,55', 3], ['Suivi encaissements.xlsx', 'à préciser', '0,45', 2]] }
];
function hexagon(x, y, r, o = {}) {
	ctx.save();
	ctx.globalAlpha *= o.a ?? 1;
	ctx.beginPath();
	for (let k = 0; k < 6; k++) { const an = (Math.PI / 3) * k + Math.PI / 6; ctx.lineTo(x + Math.cos(an) * r, y + Math.sin(an) * r); }
	ctx.closePath();
	ctx.fillStyle = o.fill || C.s2;
	if (o.glow) { ctx.shadowColor = C.violet; ctx.shadowBlur = o.glow; }
	ctx.fill();
	ctx.shadowBlur = 0;
	ctx.strokeStyle = o.stroke || C.v3;
	ctx.lineWidth = 2;
	ctx.stroke();
	ctx.restore();
}
function sceneGate(t) {
	if (t < 7.2 || t > 19.6) return;
	const A = win(t, 7.3, 19.4, 0.5, 0.5);
	camera(t, 7.4, 19.4, () => {
		ctx.save();
		ctx.globalAlpha = A;
		const sweepA = seg(t, 9.4, 12.2);
		const sweepAng = -Math.PI + sweepA * Math.PI * 2;
		// links
		NODES.forEach((n) => {
			const p = eo(seg(t, 7.9 + n.i * 0.16, 8.7 + n.i * 0.16));
			const live = n.approve && t > 16.7;
			seg2(HUB[0], HUB[1], n.x, n.y, { c: live ? C.v3 : 'rgba(167,139,250,0.28)', lw: live ? 3 : 1.6, p, dash: live ? null : [6, 8], off: -t * 30, glow: live ? 14 : 0 });
			if (live) for (let k = 0; k < 4; k++) { const u = ((t - 16.7) * 0.9 + k / 4) % 1; dot(lerp(n.x, HUB[0], u), lerp(n.y, HUB[1], u), 5, C.v4, 1, 16); }
		});
		// radar sweep
		if (sweepA > 0 && sweepA < 1) {
			ctx.save();
			const g = ctx.createConicGradient(sweepAng - 0.9, HUB[0], HUB[1]);
			g.addColorStop(0, 'rgba(139,92,246,0)');
			g.addColorStop(0.14, 'rgba(139,92,246,0.28)');
			g.addColorStop(0.145, 'rgba(139,92,246,0)');
			ctx.fillStyle = g;
			ctx.beginPath();
			ctx.ellipse(HUB[0], HUB[1], 560, 380, 0, 0, Math.PI * 2);
			ctx.fill();
			seg2(HUB[0], HUB[1], HUB[0] + Math.cos(sweepAng) * 560, HUB[1] + Math.sin(sweepAng) * 380, { c: C.v4, lw: 2, glow: 16 });
			ctx.restore();
		}
		for (let k = 0; k < 3; k++) { const u = ((t - 8.8) * 0.45 + k / 3) % 1; if (t > 8.8 && t < 12.6) ring(HUB[0], HUB[1], 70 + u * 240, C.v3, 1.5, 1, (1 - u) * 0.35); }
		// hub
		const hp = eback(seg(t, 8.6, 9.3));
		if (hp > 0) {
			hexagon(HUB[0], HUB[1], 84 * hp, { glow: 30, fill: C.s2 });
			txt('Passerelle', HUB[0], HUB[1] - 4, { size: 24, f: 'd', w: 700, al: 'center', a: hp });
			txt('en-têtes seulement', HUB[0], HUB[1] + 24, { size: 15, c: C.v4, al: 'center', a: hp });
		}
		// kill switch
		const ks = eo(seg(t, 17.0, 17.6));
		if (ks > 0) {
			card(HUB[0] - 120, HUB[1] + 118, 240, 44, { r: 22, fill: C.s1, a: ks });
			card(HUB[0] - 108, HUB[1] + 128, 48, 24, { r: 12, fill: C.violet, stroke: null, a: ks });
			dot(HUB[0] - 72, HUB[1] + 140, 9, C.white, ks);
			txt('Coupure générale', HUB[0] - 48, HUB[1] + 146, { size: 17, c: C.t2, a: ks });
		}
		// nodes
		NODES.forEach((n) => {
			const p = eback(seg(t, 7.9 + n.i * 0.16, 8.6 + n.i * 0.16));
			if (p <= 0) return;
			const swept = sweepA > 0 && ((((n.ang * Math.PI) / 180 + Math.PI) / (Math.PI * 2)) % 1) <= sweepA + 0.001;
			const hl = swept ? Math.max(0, 1 - (sweepA - (((n.ang * Math.PI) / 180 + Math.PI) / (Math.PI * 2))) * 4) : 0;
			const live = n.approve && t > 16.7;
			const w = 290, h = 74;
			ctx.save();
			ctx.translate(n.x, n.y);
			ctx.scale(p, p);
			card(-w / 2, -h / 2, w, h, { fill: C.s1, stroke: live ? C.v3 : hl > 0 ? C.v4 : C.line, glow: live ? 26 : hl * 30, lw: 2 });
			txt(n.label, -w / 2 + 18, -6, { size: 21, f: 'd', w: 600 });
			txt(n.sub, -w / 2 + 18, 20, { size: 15, f: 'm', c: n.open === false ? C.t4 : C.t3 });
			if (t > 16.9 && !n.approve && n.cols.length) txt('inactif · 0 octet', w / 2 - 6, -h / 2 - 10, { size: 14, c: C.t3, al: 'right', a: eo(seg(t, 16.9, 17.4)) });
			if (live) chip('approuvée', w / 2 - 12, -h / 2 - 2, { size: 13, al: 'right', bg: C.violet, a: eo(seg(t, 16.7, 17.1)) });
			ctx.restore();
			// header popover: only the first row, bytes capped at 2 KB
			const tpass = 9.4 + 2.8 * ((((n.ang * Math.PI) / 180 + Math.PI) / (Math.PI * 2)) % 1);
			const pa = win(t, tpass, 12.9, 0.3, 0.4);
			if (pa > 0 && n.cols.length) {
				const above = n.y < HUB[1];
				const py = n.y + (above ? -82 : 82);
				let cx = n.x - 150;
				card(n.x - 162, py - 26, 324, 52, { r: 10, fill: '#121335', stroke: C.lineStrong, a: pa });
				n.cols.forEach((c) => { cx += chip(c, cx, py - 4, { size: 12, f: 'm', bg: 'rgba(124,58,237,0.35)', a: pa }) + 6; });
				const bp = seg(t, tpass, tpass + 0.6);
				rr(n.x - 150, py + 13, 300, 4, 2); ctx.save(); ctx.globalAlpha = pa * 0.3; ctx.fillStyle = C.t4; ctx.fill(); ctx.restore();
				rr(n.x - 150, py + 13, 300 * 0.55 * eo(bp), 4, 2); ctx.save(); ctx.globalAlpha = pa; ctx.fillStyle = C.v3; ctx.fill(); ctx.restore();
			}
		});
		// counters under the title
		const ca = win(t, 9.6, 19.2);
		txt(`octets lus par fichier : ≤ 2 048`, 172, 270, { size: 18, f: 'm', c: C.v4, a: ca });
		txt('lignes ingérées : 0', 600, 270, { size: 18, f: 'm', c: C.mist, a: ca * (1 - seg(t, 16.6, 17.0)) });
		// routing board
		const bx = 1260, bw = 580;
		let y = 290;
		LANES.forEach((lane, li) => {
			const la = eo(seg(t, 12.3 + li * 0.25, 12.9 + li * 0.25));
			if (la <= 0) return;
			const lh = 56 + lane.items.length * 50;
			card(bx, y, bw, lh, { r: 16, fill: 'rgba(22,23,58,0.92)', stroke: C.line, a: la });
			dot(bx + 24, y + 28, 6, lane.c, la, 12);
			txt(lane.title, bx + 40, y + 35, { size: 20, f: 'd', w: 600, c: lane.c, a: la });
			lane.items.forEach((it, k) => {
				const tt = 12.6 + li * 0.35 + k * 0.22;
				const p = eio(seg(t, tt, tt + 0.7));
				if (p <= 0) return;
				const src = NODES[it[3]];
				const tx = bx + 18, ty = y + 56 + k * 50;
				const x = lerp(src.x, tx, p), yy = lerp(src.y, ty, p);
				const approved = li === 0 && k < 2 && t > (k === 0 ? 15.75 : 16.25);
				card(x, yy, bw - 36, 42, { r: 10, fill: approved ? 'rgba(124,58,237,0.35)' : C.s2, stroke: approved ? C.v3 : C.line, a: la });
				txt(it[0], x + 14, yy + 27, { size: 16, f: 'm', a: la });
				txt(it[1], x + bw - 150, yy + 27, { size: 14, f: 'm', c: C.t3, al: 'right', a: la * p });
				txt(it[2], x + bw - 54, yy + 27, { size: 17, f: 'm', w: 500, c: lane.c, al: 'right', a: la * p });
				if (approved) check(x + bw - 112, yy + 21, 20, C.white, seg(t, k === 0 ? 15.75 : 16.25, (k === 0 ? 15.75 : 16.25) + 0.3), 3);
			});
			y += lh + 14;
		});
		// signed manifest
		const ma = eo(seg(t, 14.4, 14.9));
		if (ma > 0) {
			const my = 852;
			card(bx, my, bw, 122, { r: 16, fill: '#121335', stroke: C.lineStrong, a: ma, glow: 10 });
			txt('Manifeste de découverte', bx + 22, my + 36, { size: 20, f: 'd', w: 600, a: ma });
			txt('8 sources · 0,1 s · rien d’ingéré', bx + 22, my + 64, { size: 15, c: C.t3, a: ma });
			txt('HMAC-SHA256  ' + typed('5bdcc146bf60754e6a042426089575c75a003f08', seg(t, 14.6, 15.4)), bx + 22, my + 100, { size: 15, f: 'm', c: C.v4, a: ma });
			const st = eback(seg(t, 15.3, 15.6));
			if (st > 0) {
				ctx.save(); ctx.translate(bx + bw - 90, my + 52); ctx.rotate(-0.18); ctx.scale(st, st);
				card(-62, -22, 124, 44, { r: 8, fill: 'rgba(124,58,237,0.25)', stroke: C.v3, lw: 2.5 });
				txt('SIGNÉ', 0, 2, { size: 22, f: 'd', w: 700, c: C.v4, al: 'center', bl: 'middle' });
				ctx.restore();
			}
		}
		// admin cursor approves two sources
		const cp = seg(t, 15.2, 16.6);
		if (cp > 0 && t < 17.3) {
			const p1 = eio(seg(t, 15.2, 15.7)), p2 = eio(seg(t, 15.85, 16.2));
			const cx = lerp(lerp(1180, bx + bw - 112, p1), bx + bw - 112, p2), cy = lerp(lerp(560, 290 + 56 + 21, p1), 290 + 56 + 50 + 21, p2);
			for (const [tc, yy] of [[15.75, 290 + 56 + 21], [16.25, 290 + 56 + 71]]) { const r = seg(t, tc, tc + 0.5); if (r > 0 && r < 1) ring(bx + bw - 112, yy, 10 + 40 * r, C.v4, 2, 1, 1 - r); }
			ctx.save(); ctx.globalAlpha = 1 - seg(t, 16.9, 17.3); ctx.translate(cx + 6, cy + 6); ctx.fillStyle = C.white; ctx.strokeStyle = C.mid; ctx.lineWidth = 2;
			ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, 30); ctx.lineTo(8, 23); ctx.lineTo(14, 36); ctx.lineTo(19, 34); ctx.lineTo(13, 21); ctx.lineTo(23, 21); ctx.closePath(); ctx.fill(); ctx.stroke(); ctx.restore();
			txt('Administrateur', cx + 34, cy + 40, { size: 14, c: C.t2, a: 1 - seg(t, 16.9, 17.3) });
		}
		ctx.restore();
	});
	caption('L’administrateur approuve, source par source. Avant cela, aucun connecteur ne tourne.', t, 16.6, 19.3, 990, 700, 22);
}

// ---------------------------------------------------------------- scene 2 · connector mesh, PII, Drain (19.3 – 27.3)
const CONNS = ['tabular_fs', 'odoo_jsonrpc', 'log_tailer', 'sqlite_journal', 'télémétrie (consentie)'];
const R2 = rng(11);
const ENVS = Array.from({ length: 70 }, (_, i) => ({ t0: 19.6 + i * 0.105, src: Math.floor(R2() * 5), h: Math.floor(R2() * 0xffff).toString(16).padStart(4, '0'), dup: i === 24 }));
const LOGS = [
	['<TS>', ' INFO ', '<NUM>', ' account.payment ', '<ENTITY>', ' posted'],
	['<TS>', ' WARNING export ', 'releve_<*>.csv', ' took ', '<NUM>', ' ms'],
	['<TS>', ' INFO user ', '<*>', ' saved account.move ', '<NUM>'],
	['<TS>', ' INFO ', '<NUM>', ' account.payment ', '<ENTITY>', ' posted'],
	['<TS>', ' INFO werkzeug ', '<IP>', ' "POST /web/dataset" 200'],
	['<TS>', ' INFO ', '<NUM>', ' account.payment ', '<ENTITY>', ' posted']
];
function sceneMesh(t) {
	if (t < 19.1 || t > 27.6) return;
	const A = win(t, 19.3, 27.4, 0.4, 0.5);
	camera(t, 19.3, 27.4, () => {
		ctx.save();
		ctx.globalAlpha = A;
		// connectors column
		CONNS.forEach((c, i) => {
			const p = eback(seg(t, 19.4 + i * 0.1, 19.9 + i * 0.1));
			card(100, 330 + i * 110 - 28, 290 * p, 56, { r: 28, fill: C.s1, stroke: C.lineStrong });
			if (p > 0.6) txt(c, 126, 330 + i * 110 + 6, { size: 18, f: 'm', a: seg(p, 0.6, 1) });
			dot(100 + 290 * p, 330 + i * 110, 5, C.v3, p, 10);
		});
		// PII gate
		const gx = 780, gp = eo(seg(t, 19.7, 20.3));
		const scan = 350 + ((t * 260) % 540);
		seg2(gx, 340, gx, 340 + 560 * gp, { c: C.v3, lw: 4, glow: 24 });
		dot(gx, scan, 7, C.white, gp, 20);
		txt('Filtre PII', gx, 360 - 30, { size: 20, f: 'd', w: 600, al: 'center', a: gp });
		txt('déterministe', gx, 930, { size: 15, c: C.t3, al: 'center', a: gp });
		// staging box
		const sb = eo(seg(t, 20.0, 20.6));
		card(960, 470, 300, 260, { r: 18, fill: 'rgba(22,23,58,0.95)', stroke: C.lineStrong, a: sb, glow: 16 });
		txt('Zone de transit', 1110, 512, { size: 22, f: 'd', w: 600, al: 'center', a: sb });
		txt('raw_record_envelopes', 1110, 540, { size: 14, f: 'm', c: C.t3, al: 'center', a: sb });
		const staged = ENVS.filter((e) => !e.dup && t > e.t0 + 1.25).length;
		txt(fmtInt(staged * 37), 1110, 620, { size: 58, f: 'd', w: 700, al: 'center', a: sb });
		txt('enveloppes · SHA-256 · idempotent', 1110, 660, { size: 15, c: C.v4, al: 'center', a: sb });
		txt('purge à 30 jours une fois vérifiées', 1110, 700, { size: 13, c: C.t4, al: 'center', a: sb });
		// envelopes
		for (const e of ENVS) {
			const u = seg(t, e.t0, e.t0 + 1.3);
			if (u <= 0 || (u >= 1 && !e.dup)) continue;
			const sy = 330 + e.src * 110;
			const path = [412, sy, 580, sy, 650, 600, gx, 600];
			let x, y, a = 1;
			if (u < 0.6) [x, y] = onCurve(path, eio(u / 0.6));
			else { const v = (u - 0.6) / 0.4; x = lerp(gx, e.dup ? 900 : 975, eio(v)); y = 600; a = e.dup ? 1 : 1 - seg(v, 0.4, 0.8); }
			if (e.dup && u >= 1) { const b = seg(t, e.t0 + 1.3, e.t0 + 2.2); x = 940 - 140 * eo(b); y = 600 - 120 * Math.sin(b * Math.PI) * 0.6 - 60 * b; a = 1 - seg(b, 0.6, 1); if (b < 1) chip('doublon · ignoré', x, y - 34, { size: 13, bg: 'rgba(248,113,113,0.2)', c: C.red, al: 'center', a }); }
			card(x - 54, y - 17, 108, 34, { r: 8, fill: e.dup ? '#3a1f3a' : C.s3, stroke: x > gx ? C.v3 : C.line, a });
			txt(`env ${e.h}`, x, y + 6, { size: 13, f: 'm', c: C.t2, al: 'center', a });
		}
		// big scrubbing example
		const ex = win(t, 20.2, 27.3);
		const morph = eio(seg(t, 21.2, 21.9));
		const parts = [['login compta  ', null], ['password=Hunter2!', 'password=<REDACTED>'], ['  tel ', null], ['0551 23 45 67', '<PHONE>'], ['  NIN ', null], ['109870123456789012', '<NATIONAL_ID>']];
		let px = 430;
		card(410, 300, 0, 0, {});
		parts.forEach(([raw, clean]) => {
			const s = clean && morph > 0.5 ? clean : raw;
			const wdt = measure(s, 20, 'm', 400);
			if (clean) {
				const hl = clean ? Math.max(seg(t, 20.8, 21.2) * (1 - morph), morph > 0.5 ? 1 : 0) : 0;
				card(px - 4, 284, wdt + 8, 30, { r: 6, fill: morph > 0.5 ? 'rgba(124,58,237,0.4)' : 'rgba(248,113,113,0.28)', stroke: null, a: ex * hl });
			}
			txt(s, px, 305, { size: 20, f: 'm', c: clean ? (morph > 0.5 ? C.v4 : C.red) : C.t2, a: ex * (clean ? Math.abs(morph - 0.5) * 2 : 1) });
			px += wdt;
		});
		// Drain panel
		const dp = eo(seg(t, 22.8, 23.4));
		if (dp > 0) {
			const x0 = 1330, y0 = 290;
			card(x0, y0, 500, 290, { r: 16, fill: '#0c0d24', stroke: C.line, a: dp });
			ctx.save();
			rr(x0, y0, 500, 290, 16); ctx.clip();
			const speed = 70 * (1 + 3 * seg(t, 23.4, 25));
			for (let k = 0; k < 14; k++) {
				const off = ((t - 22.8) * speed + k * 24) % (14 * 24);
				const yy = y0 + 290 - off;
				const L = LOGS[k % LOGS.length];
				let lx = x0 + 18;
				L.forEach((tok) => { const masked = tok.startsWith('<'); txt(tok, lx, yy, { size: 14, f: 'm', c: masked ? C.v3 : C.t4, a: dp }); lx += measure(tok, 14, 'm'); });
			}
			ctx.restore();
			txt('Drain · arbre de profondeur fixe', x0, y0 - 16, { size: 18, f: 'd', w: 600, a: dp });
			// tree
			const tp = seg(t, 23.8, 25.2);
			const root = [x0 + 250, 640], b1 = [x0 + 120, 720], b2 = [x0 + 380, 720];
			const leaves = [[x0 + 30, 810, 'payment <ENTITY> posted', 0], [x0 + 190, 810, 'export <*> took <NUM> ms', 1], [x0 + 350, 810, 'saved account.move <NUM>', 2]];
			[[root, b1], [root, b2], [b1, [leaves[0][0] + 70, 800]], [b1, [leaves[1][0] + 70, 800]], [b2, [leaves[2][0] + 70, 800]]].forEach(([a1, a2], k) => seg2(a1[0], a1[1], a2[0], a2[1], { c: C.lineStrong, lw: 2, p: eo(seg(tp, k * 0.12, k * 0.12 + 0.4)), a: dp }));
			chip('longueur', root[0], root[1], { size: 15, f: 'm', bg: C.s3, al: 'center', a: dp * eo(seg(tp, 0, 0.2)) });
			chip('<TS> INFO', b1[0], b1[1], { size: 14, f: 'm', bg: C.s3, al: 'center', a: dp * eo(seg(tp, 0.15, 0.4)) });
			chip('<TS> WARNING', b2[0], b2[1], { size: 14, f: 'm', bg: C.s3, al: 'center', a: dp * eo(seg(tp, 0.15, 0.4)) });
			leaves.forEach(([lx, ly, s, k]) => {
				const la = eback(seg(tp, 0.45 + k * 0.12, 0.8 + k * 0.12));
				card(lx, ly, 150, 76, { r: 10, fill: 'rgba(124,58,237,0.22)', stroke: C.v3, a: dp * clamp(la), glow: 12 });
				txt(`modèle ${k + 1}`, lx + 12, ly + 24, { size: 14, f: 'd', w: 600, c: C.v4, a: dp * clamp(la) });
				txt(s.slice(0, 18), lx + 12, ly + 46, { size: 11, f: 'm', c: C.t2, a: dp * clamp(la) });
				txt(s.slice(18), lx + 12, ly + 62, { size: 11, f: 'm', c: C.t2, a: dp * clamp(la) });
			});
			const lines = Math.floor(12480 * eexp(seg(t, 23.4, 26.6)));
			txt(`${fmtInt(lines)} lignes`, x0, 918, { size: 30, f: 'd', w: 700, a: dp });
			txt('→  3 modèles', x0 + 250, 918, { size: 30, f: 'd', w: 700, c: C.v3, a: dp * eo(seg(t, 25, 25.5)) });
		}
		ctx.restore();
	});
	caption('Mots de passe, téléphones et identifiants masqués avant tout stockage. Jamais de frappes clavier.', t, 20.6, 23.4, 990);
	caption('Le système 1 classe les quelques modèles, pas les millions de lignes.', t, 23.6, 27.3, 990);
}

// ---------------------------------------------------------------- scene 3 · semantic BI platform (27.3 – 35.3)
const STAR_C = [680, 600];
const TABLES = [
	{ n: 'dim_customer', scf: 'SCF 411', rea: 'Agent', dx: -400, dy: -230, rows: 80 },
	{ n: 'fact_invoice', scf: 'SCF 411 · 70', rea: 'Événement', dx: 400, dy: -230, rows: 412 },
	{ n: 'fact_bank_line', scf: 'SCF 512', rea: 'Événement', dx: -470, dy: 50, rows: 415 },
	{ n: 'process_events', scf: 'OCEL 2.0', rea: 'Événement', dx: 470, dy: 50, rows: 3120 },
	{ n: 'dim_supplier', scf: 'SCF 401', rea: 'Agent', dx: -240, dy: 270, rows: 36 },
	{ n: 'fact_stock_move', scf: 'SCF 30', rea: 'Ressource', dx: 240, dy: 270, rows: 1890 }
];
function scenePlatform(t) {
	if (t < 27.1 || t > 35.6) return;
	const A = win(t, 27.3, 35.4, 0.4, 0.5);
	chapterTitle(t, 27.3, 35.4, '02', 'Plateforme BI sémantique', 'Schéma en étoile · comptes SCF · traçabilité de bout en bout');
	camera(t, 27.3, 35.4, () => {
		ctx.save();
		ctx.globalAlpha = A;
		const [cx, cy] = STAR_C;
		TABLES.forEach((tb, i) => {
			const p = eo(seg(t, 27.9 + i * 0.12, 28.7 + i * 0.12));
			seg2(cx, cy, cx + tb.dx, cy + tb.dy, { c: C.lineStrong, lw: 2, p, glow: 6 });
			// records raining into tables
			for (let k = 0; k < 5; k++) {
				const u = ((t - 28.6) * 0.8 + k / 5 + i * 0.13) % 1;
				if (t > 28.6 && t < 34.8) dot(cx + tb.dx + (k - 2) * 26, lerp(cy + tb.dy - 160, cy + tb.dy - 40, eio(u)), 4, C.v4, (1 - u) * 0.9, 10);
			}
		});
		const fc = eback(seg(t, 27.6, 28.3));
		if (fc > 0) {
			ctx.save(); ctx.translate(cx, cy); ctx.scale(fc, fc);
			card(-170, -62, 340, 124, { r: 18, fill: C.s2, stroke: C.v3, lw: 2.5, glow: 36 });
			txt('fact_payment_match', 0, -12, { size: 24, f: 'm', w: 500, al: 'center' });
			txt('proposition · méthode · confiance', 0, 18, { size: 15, c: C.t3, al: 'center' });
			txt('config b7dea65f · source ligne 118', 0, 42, { size: 13, f: 'm', c: C.v4, al: 'center' });
			ctx.restore();
		}
		TABLES.forEach((tb, i) => {
			const p = eback(seg(t, 28.0 + i * 0.12, 28.8 + i * 0.12));
			if (p <= 0) return;
			const x = cx + tb.dx, y = cy + tb.dy;
			ctx.save(); ctx.translate(x, y); ctx.scale(p, p);
			card(-150, -44, 300, 88, { r: 14, fill: C.s1, stroke: C.line });
			txt(tb.n, -132, -10, { size: 19, f: 'm', w: 500 });
			chip(tb.scf, 136, -14, { size: 13, al: 'right', bg: 'rgba(124,58,237,0.35)' });
			txt(tb.rea, -132, 24, { size: 14, c: C.t3 });
			txt(fmtInt(tb.rows * eo(seg(t, 28.6, 33.5))) + ' lignes', 132, 24, { size: 15, f: 'm', c: C.v4, al: 'right' });
			ctx.restore();
		});
		// crosswalk: one identity across three systems
		const X = 1320;
		const names = [['SARL BEN ALI MOHAMMED', 'Odoo · res.partner 42', 's'], ['VIR RECU DE ETS BENALI MED', 'Banque · ligne 118', 'm'], ['بن علي محمد', 'Excel · clients.xlsx', 'a']];
		const xa = eo(seg(t, 30.4, 30.9));
		txt('Une identité, trois systèmes', X, 300, { size: 24, f: 'd', w: 700, a: xa });
		txt('Arabe ↔ latin par squelette consonantique', X, 330, { size: 16, c: C.t3, a: xa });
		const merge = eio(seg(t, 32.8, 33.6));
		names.forEach(([s, src, f], k) => {
			const p = eo(seg(t, 30.6 + k * 0.2, 31.2 + k * 0.2));
			if (p <= 0) return;
			const y = lerp(380 + k * 120, 560, merge);
			const sk = eo(seg(t, 31.6 + k * 0.25, 32.1 + k * 0.25));
			card(X + (1 - p) * 60, y, 500, 92, { r: 14, fill: C.s1, stroke: C.line, a: p * (1 - merge * 0.85) });
			txt(s, f === 'a' ? X + 290 : X + 20, y + 38, { size: f === 'a' ? 28 : 20, f, w: 500, a: p * (1 - merge) });
			txt(src, X + 20, y + 70, { size: 14, c: C.t3, a: p * (1 - merge) });
			txt('→ BNL MHMD', X + 480, y + 70, { size: 17, f: 'm', w: 500, c: C.v3, al: 'right', a: sk * (1 - merge) });
		});
		if (merge > 0) {
			const p = eback(seg(t, 33.3, 33.9));
			card(X, 540, 500, 130, { r: 18, fill: 'rgba(124,58,237,0.28)', stroke: C.v3, lw: 2.5, glow: 30, a: clamp(p) });
			txt('C014 · identité unifiée', X + 24, 586, { size: 24, f: 'd', w: 700, a: clamp(p) });
			txt('dim_entity_crosswalk · insert-only', X + 24, 616, { size: 15, f: 'm', c: C.v4, a: clamp(p) });
			txt('3 systèmes · clé BNL MHMD', X + 24, 646, { size: 15, c: C.t2, a: clamp(p) });
		}
		// PROV-O lineage chain
		const lp = seg(t, 33.4, 35);
		const chain = ['releve_nov.csv · ligne 118', 'import b5c1…', 'modèle b7dea65f', 'proposition', 'validé · Comptable'];
		let lx = 1320;
		const la = eo(seg(t, 33.4, 33.8));
		txt('Lignage W3C PROV-O', lx, 760, { size: 18, f: 'd', w: 600, a: la });
		chain.forEach((s, k) => {
			const a = eo(seg(lp, k * 0.15, k * 0.15 + 0.3));
			const yy = 800 + k * 34;
			dot(lx + 8, yy - 6, 5, k === 4 ? C.v3 : C.t3, a);
			if (k) seg2(lx + 8, yy - 40, lx + 8, yy - 12, { c: C.line, a });
			txt(s, lx + 26, yy, { size: 16, f: 'm', c: C.t2, a });
		});
		ctx.restore();
	});
	caption('Chaque chiffre remonte à son fichier, sa ligne, sa version de modèle et à la personne qui l’a validé.', t, 30.0, 35.3, 990);
}

// ---------------------------------------------------------------- scene 4 · bank match (35.3 – 45.3)
const MODS = [['classify_line', 'type de ligne'], ['match_rules', 'n° de facture ?'], ['score_model', 'quel client ?'], ['match_combo', 'quelles factures ?'], ['verify_ledger', 'invariants MPA-1']];
const MX = [250, 600, 960, 1320, 1670], MY = 470;
const ARRIVE = [36.2, 37.1, 38.0, 39.9, 41.6, 42.6];
function sceneBank(t) {
	if (t < 35.1 || t > 45.6) return;
	const A = win(t, 35.3, 45.4, 0.4, 0.5);
	chapterTitle(t, 35.3, 45.4, '03', 'Bank Match', 'Quel client ? Quelles factures ? Une proposition, jamais une écriture silencieuse.');
	camera(t, 35.3, 45.4, () => {
		ctx.save();
		ctx.globalAlpha = A;
		// statement line
		const lp = eo(seg(t, 35.5, 36.0));
		const matched = seg(t, 42.6, 43.0);
		card(470, 268, 980, 76, { r: 16, fill: C.s1, stroke: matched > 0 ? C.amber : C.lineStrong, lw: 2, glow: matched * 30, gc: C.amber, a: lp });
		txt('27/11/2026', 500, 314, { size: 20, f: 'm', c: C.t3, a: lp });
		txt('VERSEMENT MANSNURI MATERIAUX', 660, 314, { size: 24, f: 'm', w: 500, a: lp });
		txt('+ 2 435 000,00 DA', 1420, 314, { size: 26, f: 'd', w: 700, al: 'right', a: lp });
		if (matched > 0) {
			ring(1500, 306, 30, C.amber, 6, eio(matched), 1, 20, Math.PI);
			check(1500, 306, 34, C.white, seg(t, 42.85, 43.15), 5);
			txt('Rapproché', 1550, 316, { size: 24, f: 'd', w: 700, c: C.amber, a: seg(t, 42.9, 43.2) });
			const w = seg(t, 42.7, 43.6);
			if (w < 1) ring(1500, 306, 30 + 160 * eo(w), C.amber, 2, 1, 1 - w);
		}
		// pipeline
		MODS.forEach(([m, s], i) => {
			const p = eback(seg(t, 35.7 + i * 0.1, 36.2 + i * 0.1));
			if (i) seg2(MX[i - 1] + 130, MY, MX[i] - 130, MY, { c: t > ARRIVE[i] ? C.v3 : C.line, lw: 3, p: eo(seg(t, 35.9 + i * 0.1, 36.3 + i * 0.1)), glow: t > ARRIVE[i] ? 10 : 0 });
			const active = t >= ARRIVE[i] && t < ARRIVE[i + 1];
			const done = t >= ARRIVE[i + 1];
			ctx.save(); ctx.translate(MX[i], MY); ctx.scale(p, p);
			card(-125, -40, 250, 80, { r: 16, fill: active ? 'rgba(124,58,237,0.35)' : C.s1, stroke: active || done ? C.v3 : C.line, lw: 2, glow: active ? 30 : 0 });
			txt(m, 0, -4, { size: 19, f: 'm', w: 500, al: 'center' });
			txt(s, 0, 22, { size: 14, c: C.t3, al: 'center' });
			if (done) check(100, -22, 16, C.v4, seg(t, ARRIVE[i + 1], ARRIVE[i + 1] + 0.25), 3);
			ctx.restore();
		});
		// travelling token
		for (let i = 0; i < 5; i++) {
			const u = seg(t, ARRIVE[i] - 0.45, ARRIVE[i]);
			if (u > 0 && u < 1) { const x = i === 0 ? lerp(960, MX[0], eio(u)) : lerp(MX[i - 1] + 125, MX[i] - 125, eio(u)); const y = i === 0 ? lerp(344, MY - 40, eio(u)) : MY; dot(x, y, 9, C.white, 1, 24); }
		}
		// detail panel
		const PY = 560;
		const pa = (i) => win(t, ARRIVE[i], ARRIVE[i + 1] + (i === 4 ? 0.2 : 0), 0.25, 0.25);
		{ // classify
			const a = pa(0);
			const cats = [['paiement client', true], ['frais bancaires', false], ['rejet de chèque', false], ['autre débit', false]];
			let x = 600;
			cats.forEach(([c, on]) => { x += chip(c, x, PY + 120, { size: 22, bg: on ? C.violet : C.s2, bd: on ? C.v3 : C.line, c: on ? C.white : C.t4, a, glow: on ? 20 : 0 }) + 18; });
		}
		{ // rules
			const a = pa(1);
			const sp = seg(t, 37.15, 37.75);
			txt('VERSEMENT MANSNURI MATERIAUX', 960, PY + 110, { size: 34, f: 'm', al: 'center', a });
			const sw = measure('VERSEMENT MANSNURI MATERIAUX', 34, 'm');
			seg2(960 - sw / 2 + sw * sp, PY + 70, 960 - sw / 2 + sw * sp, PY + 125, { c: C.v4, lw: 3, a: a * (sp < 1 ? 1 : 0), glow: 14 });
			txt('nom mal orthographié, aucun numéro de facture → le modèle prend le relais', 960, PY + 175, { size: 22, c: C.t2, al: 'center', a: a * seg(t, 37.6, 37.9) });
		}
		{ // model
			const a = pa(2);
			const cands = [['SARL MANSOURI MATERIAUX', 0.93], ['ETS CHERIF MATERIAUX', 0.003], ['SNC BENYAHIA MATERIAUX', 0.003]];
			cands.forEach(([n, p], k) => {
				const y = PY + 60 + k * 64;
				const g = eo(seg(t, 38.15 + k * 0.12, 38.95 + k * 0.12));
				txt(n, 760, y + 8, { size: 20, f: 'm', al: 'right', a, c: k === 0 ? C.mist : C.t3 });
				rr(790, y - 14, 560, 30, 8); ctx.save(); ctx.globalAlpha = a * 0.35; ctx.fillStyle = C.s3; ctx.fill(); ctx.restore();
				rr(790, y - 14, 560 * p * g, 30, 8); ctx.save(); ctx.globalAlpha = a; ctx.fillStyle = k === 0 ? C.v2 : C.t4; if (k === 0) { ctx.shadowColor = C.violet; ctx.shadowBlur = 18; } ctx.fill(); ctx.restore();
				txt((p * g).toFixed(2).replace('.', ','), 1370, y + 9, { size: 20, f: 'm', w: 500, a, c: k === 0 ? C.v4 : C.t3 });
			});
			let x = 520;
			['squelette consonantique', 'Jaro-Winkler', 'alias commercial', 'montant'].forEach((f, k) => { x += chip(f, x, PY + 272, { size: 15, bg: C.s2, bd: C.line, c: C.t2, a: a * seg(t, 38.6 + k * 0.1, 38.9 + k * 0.1) }) + 10; });
			txt('régression logistique + calibration Platt · locale, sur CPU · aucun LLM', 960, PY + 330, { size: 18, c: C.v4, al: 'center', a: a * seg(t, 39.0, 39.3) });
		}
		{ // combo: subset sum inside that customer only
			const a = pa(3);
			const inv = [['2026-0475', '2 307 500,00'], ['2026-0486', '127 500,00'], ['2026-0374', '2 245 500,00'], ['2026-0067', '1 314 000,00']];
			const tries = [[0, 2], [1, 3], [0, 3], [2, 3], [0, 1]];
			const ti = Math.min(tries.length - 1, Math.floor(seg(t, 40.0, 41.0) * tries.length));
			const final = t > 41.0;
			txt('factures ouvertes de SARL MANSOURI MATERIAUX (extrait)', 960, PY + 40, { size: 18, c: C.t3, al: 'center', a });
			inv.forEach(([n, v], k) => {
				const on = tries[ti].includes(k);
				const x = 330 + k * 330;
				card(x, PY + 70, 290, 92, { r: 14, fill: on ? (final ? 'rgba(124,58,237,0.4)' : C.s3) : C.s1, stroke: on ? C.v3 : C.line, lw: 2, glow: on && final ? 24 : 0, a });
				txt(n, x + 20, PY + 108, { size: 19, f: 'm', a, c: C.t2 });
				txt(v, x + 270, PY + 145, { size: 24, f: 'd', w: 700, al: 'right', a });
			});
			const sum = final ? '2 307 500,00 + 127 500,00 = 2 435 000,00  ·  combinaison unique' : 'recherche…';
			txt(sum, 960, PY + 220, { size: 24, f: 'm', w: 500, al: 'center', c: final ? C.v4 : C.t3, a });
			txt('somme de sous-ensembles en centimes entiers · ≤ 6 factures · antérieures au paiement', 960, PY + 262, { size: 17, c: C.t3, al: 'center', a });
		}
		{ // ledger invariants
			const a = pa(4);
			const inv = ['I1  alloué + non affecté = montant', 'I2  jamais payé deux fois', 'I3  jamais avant l’émission', 'I4  engagé + réservé ≤ dû', 'I5  crédits = alloués + non affectés', 'I6  centimes entiers, aucun flottant'];
			inv.forEach((s, k) => {
				const x = k < 3 ? 400 : 1000, y = PY + 70 + (k % 3) * 56;
				const p = seg(t, 41.7 + k * 0.1, 41.95 + k * 0.1);
				check(x, y - 8, 26, C.v3, p, 4, a);
				txt(s, x + 28, y, { size: 21, f: 'm', a: a * clamp(p * 3) });
			});
		}
		{ // human approval + export
			const a = win(t, 43.0, 45.4, 0.3, 0.4);
			card(470, PY + 40, 980, 120, { r: 16, fill: C.s1, stroke: C.lineStrong, a });
			txt('Proposition · confiance 0,93 · modèle + algorithme', 500, PY + 84, { size: 21, a });
			const ok = t > 43.75;
			txt(ok ? 'Validé par Comptable' : 'En attente de validation', 500, PY + 122, { size: 18, c: ok ? C.v4 : C.t3, a });
			['J', 'K', 'A', 'R'].forEach((k, i) => key(k, 1210 + i * 62, PY + 100, { a, hot: k === 'A' && t > 43.55, pressed: k === 'A' ? Math.max(0, 1 - Math.abs(t - 43.65) / 0.12) : 0 }));
			const ex = eo(seg(t, 44.2, 44.8));
			card(lerp(820, 1500, ex), PY + 200, 280, 64, { r: 12, fill: C.s2, stroke: C.v3, a: a * clamp(ex * 3), glow: 14 });
			txt('odoo_payments.csv', lerp(820, 1500, ex) + 24, PY + 240, { size: 19, f: 'm', a: a * clamp(ex * 3) });
		}
		ctx.restore();
	});
	caption('Chaque ligne reste une proposition jusqu’à la validation humaine. Le modèle tourne sur CPU, en local.', t, 43.0, 45.3, 990);
}

// ---------------------------------------------------------------- scene 5 · process agent (45.3 – 54.3)
const ROLES = ['comptable', 'trésorier', 'caissier'];
const R5 = rng(5);
const EVENTS = [];
for (let r = 0; r < 3; r++) for (let k = 0; k < 6; k++) {
	const base = 0.08 + k * 0.15 + R5() * 0.03;
	const acts = r === 0 ? ['Excel · copier', 'Odoo · coller', 'Odoo · enregistrer'] : r === 1 ? ['Odoo · export', 'Excel · RECHERCHEV', 'Odoo · saisie'] : ['Caisse · encaisser', 'Caisse · imprimer', 'Odoo · saisie'];
	acts.forEach((a, j) => EVENTS.push({ r, k, j, x: base + j * 0.03, label: a }));
}
function sceneAgent(t) {
	if (t < 45.1 || t > 54.6) return;
	const A = win(t, 45.3, 54.4, 0.4, 0.5);
	chapterTitle(t, 45.3, 54.4, '04', 'Agent de processus', 'Traces OCEL 2.0 · clics inutiles · deux formats de recommandation');
	camera(t, 45.3, 54.4, () => {
		ctx.save();
		ctx.globalAlpha = A;
		const X0 = 300, X1 = 1180, Y0 = 360;
		const tl = eo(seg(t, 45.5, 46.0));
		const collapse = eio(seg(t, 48.4, 49.4));
		const ta = tl * (1 - collapse);
		seg2(X0, Y0 + 270, X1, Y0 + 270, { c: C.line, lw: 1.5, p: tl, a: ta });
		['08:00', '10:00', '12:00', '14:00', '16:00', '18:00'].forEach((h, i) => txt(h, X0 + (i / 5) * (X1 - X0), Y0 + 296, { size: 13, f: 'm', c: C.t4, al: 'center', a: ta }));
		ROLES.forEach((r, i) => txt(r, X0 - 24, Y0 + 40 + i * 80, { size: 18, c: C.t2, al: 'right', a: ta }));
		EVENTS.forEach((e, idx) => {
			const appear = 45.7 + (e.k * 3 + e.j) * 0.05 + e.r * 0.07;
			const a = eo(seg(t, appear, appear + 0.25));
			const x = X0 + e.x * (X1 - X0), y = Y0 + 34 + e.r * 80;
			const tx = e.r === 0 ? 1350 + e.j * 30 : e.r === 1 ? 1350 + e.j * 30 : 1350;
			const ty = e.r === 0 ? 370 : 540;
			const fx = lerp(x, tx, collapse), fy = lerp(y, ty, collapse);
			if (e.j > 0) {
				const prev = X0 + (e.x - 0.03) * (X1 - X0);
				const ca = eo(seg(t, 46.9 + e.k * 0.05, 47.3 + e.k * 0.05)) * (1 - collapse);
				seg2(prev, y, x, y, { c: e.r === 2 ? C.t4 : C.v3, lw: 3, a: ca * a });
			}
			if (e.j === 0 && t > 46.9 && collapse < 1) { const ca = eo(seg(t, 46.9, 47.3)) * (1 - collapse); card(x - 12, y - 18, 0.06 * (X1 - X0) + 24, 36, { r: 18, fill: 'rgba(124,58,237,0.12)', stroke: C.line, a: ca }); }
			dot(fx, fy, 6, e.r === 2 ? C.t3 : C.v4, a * (e.r === 2 ? 1 - collapse : 1 - seg(collapse, 0.7, 1)), 10);
		});
		// one event · three objects (no convergence inflation)
		const oa = win(t, 47.2, 48.6, 0.3, 0.3);
		if (oa > 0) {
			const ex = X0 + (0.08 + 0.06) * (X1 - X0), ey = Y0 + 34;
			['2026-0001', '2026-0017', '2026-0031'].forEach((o, k) => {
				const ox = ex + 40 + k * 140, oy = Y0 - 20;
				seg2(ex, ey, ox + 50, oy + 12, { c: C.v3, lw: 1.5, a: oa, p: eo(seg(t, 47.3 + k * 0.08, 47.6 + k * 0.08)) });
				chip(o, ox, oy, { size: 13, f: 'm', bg: C.s3, a: oa });
			});
			txt('1 événement · 3 factures · compté une seule fois', ex + 40, Y0 - 52, { size: 16, c: C.v4, a: oa });
		}
		// clusters + System 1 friction / risk
		const CL = [
			{ y: 300, name: 'copier réf. facture → coller → enregistrer', meta: '40 exéc./mois · 10 clics · médiane 4 min', fr: 'ressaisie redondante · p 0,91', risk: 0.7 },
			{ y: 470, name: 'export relevé → RECHERCHEV → saisie', meta: '40 exéc./mois · 22 clics · médiane 11 min', fr: 'rapprochement manuel · p 0,88', risk: 0.7 }
		];
		CL.forEach((c, i) => {
			const p = eo(seg(t, 48.8 + i * 0.2, 49.4 + i * 0.2));
			if (p <= 0) return;
			const x = 1300;
			card(x, c.y, 520, 140, { r: 16, fill: C.s1, stroke: C.lineStrong, a: p * (1 - 0.6 * seg(t, 50.8, 51.2)) });
			txt(c.name, x + 22, c.y + 38, { size: 18, f: 'd', w: 600, a: p });
			txt(c.meta, x + 22, c.y + 66, { size: 15, c: C.t3, a: p });
			chip('Système 1 · ' + c.fr, x + 22, c.y + 104, { size: 14, bg: 'rgba(124,58,237,0.35)', a: p * seg(t, 49.4 + i * 0.2, 49.8 + i * 0.2) });
			const g = seg(t, 49.7 + i * 0.2, 50.4 + i * 0.2);
			ring(x + 470, c.y + 88, 26, C.s3, 6, 1, p);
			ring(x + 470, c.y + 88, 26, C.v3, 6, c.risk * eo(g), p, 0);
			txt('risque', x + 470, c.y + 40, { size: 12, c: C.t3, al: 'center', a: p });
			txt((c.risk * eo(g)).toFixed(2).replace('.', ','), x + 470, c.y + 93, { size: 13, f: 'm', al: 'center', a: p });
		});
		// Format A / Format B
		const fa = eback(seg(t, 50.6, 51.2)), fb = eback(seg(t, 50.8, 51.4));
		if (fa > 0) {
			const x = 120, y = 660 + (1 - clamp(fa)) * 60;
			card(x, y, 840, 280, { r: 18, fill: C.s1, stroke: C.v3, lw: 2.5, glow: 20, a: clamp(fa) });
			txt('FORMAT A · ENTIÈREMENT AUTOMATISABLE', x + 28, y + 44, { size: 17, f: 'd', w: 700, c: C.v3, a: clamp(fa) });
			txt('−9 clics par exécution', x + 28, y + 96, { size: 40, f: 'd', w: 700, a: clamp(fa) });
			txt('essai à blanc réussi · runner Rust · invariants OK', x + 28, y + 132, { size: 17, c: C.t2, a: clamp(fa) });
			const yaml = 'steps: [classify_line, match_rules,\n        route_non_customer]\nhuman_step: approve';
			const shown = typed(yaml, seg(t, 51.2, 52.0));
			shown.split('\n').forEach((l, k) => txt(l, x + 28, y + 180 + k * 26, { size: 17, f: 'm', c: C.v4, a: clamp(fa) }));
			const sp = seg(t, 51.9, 53.2);
			ring(x + 720, y + 150, 70, C.s3, 10, 1, clamp(fa));
			ring(x + 720, y + 150, 70, C.v3, 10, eio(sp), clamp(fa), 14);
			txt(`${Math.round(14 * eio(sp))} j`, x + 720, y + 160, { size: 30, f: 'd', w: 700, al: 'center', a: clamp(fa) });
			txt('mode fantôme', x + 720, y + 248, { size: 15, c: C.t3, al: 'center', a: clamp(fa) });
			const live = eback(seg(t, 53.3, 53.7));
			if (live > 0) chip('0 divergence · activé par l’admin', x + 720, y + 40, { size: 15, al: 'center', bg: C.violet, a: clamp(live), glow: 20, gc: C.violet });
		}
		if (fb > 0) {
			const x = 1000, y = 660 + (1 - clamp(fb)) * 60;
			card(x, y, 800, 280, { r: 18, fill: C.s1, stroke: C.lineStrong, lw: 2, a: clamp(fb) });
			txt('FORMAT B · HUMAIN + FILE DE REVUE', x + 28, y + 44, { size: 17, f: 'd', w: 700, c: C.v4, a: clamp(fb) });
			const s = seg(t, 51.6, 52.2);
			txt('22', x + 28, y + 100, { size: 44, f: 'd', w: 700, c: s > 0.5 ? C.t4 : C.mist, a: clamp(fb) });
			seg2(x + 24, y + 86, x + 86, y + 86, { c: C.t3, lw: 3, p: s, a: clamp(fb) });
			txt('→  4 clics', x + 100, y + 100, { size: 44, f: 'd', w: 700, a: clamp(fb) * seg(t, 51.9, 52.3) });
			txt('Pourquoi un humain : cela déplace de l’argent (SCF 411 / 512).', x + 28, y + 150, { size: 17, c: C.t2, a: clamp(fb) });
			txt('File de revue avec preuves · validation groupée ≥ 0,85', x + 28, y + 180, { size: 17, c: C.t2, a: clamp(fb) });
			['J', 'K', 'A', 'R'].forEach((k, i) => key(k, x + 60 + i * 64, y + 230, { a: clamp(fb) }));
		}
		ctx.restore();
	});
	caption('Aucune automatisation silencieuse : 14 jours en mode fantôme, puis un administrateur active.', t, 51.0, 54.3, 990);
}

// ---------------------------------------------------------------- scene 6 · guarantees + outro (54.3 – 60)
function sceneOutro(t) {
	if (t < 54.1) return;
	const A = win(t, 54.3, 57.5, 0.4, 0.5);
	if (A > 0) {
		chapterTitle(t, 54.3, 57.5, '05', 'Garanties', 'Trois niveaux de calcul, une seule règle : Rust valide tout');
		const tiers = [
			['Système 0', 'Rust déterministe', ['centimes entiers (i64)', 'invariants MPA-1 · I1–I6', 'seul à écrire en base'], C.v3],
			['Système 1', 'décisions typées', ['choix · score · oui/non + p', '≥ 0,85 accepté · 0,50–0,85 escaladé', 'repli sur règles'], C.v2],
			['Système 2', 'raisonnement asynchrone', ['file ai_jobs, hors requêtes HTTP', 'YAML / JSON validé par Rust', 'désactivé par défaut'], C.t3]
		];
		tiers.forEach(([n, s, items, c], i) => {
			const p = eback(seg(t, 54.5 + i * 0.18, 55.1 + i * 0.18));
			if (p <= 0) return;
			const x = 170 + i * 540, y = 300 + (1 - clamp(p)) * 40;
			card(x, y, 480, 330, { r: 20, fill: C.s1, stroke: c, lw: 2, a: A * clamp(p), glow: i === 0 ? 24 : 0 });
			txt(n, x + 30, y + 54, { size: 34, f: 'd', w: 700, c, a: A * clamp(p) });
			txt(s, x + 30, y + 90, { size: 20, c: C.t2, a: A * clamp(p) });
			items.forEach((it, k) => { check(x + 42, y + 150 + k * 52, 20, c, seg(t, 55.2 + i * 0.15 + k * 0.1, 55.5 + i * 0.15 + k * 0.1), 3, A); txt(it, x + 66, y + 158 + k * 52, { size: 19, a: A * clamp(p) }); });
			if (i < 2) seg2(x + 486, y + 165, x + 534, y + 165, { c: C.lineStrong, lw: 2, a: A * clamp(p) });
		});
		const facts = ['100 % sur site', 'Bank Match n’appelle aucun LLM', '72,9 % de couverture confiante · jeu B synthétique', '126 tests Rust · 30 tests Python'];
		let x = 170;
		facts.forEach((f, k) => { x += chip(f, x, 720, { size: 19, bg: 'rgba(124,58,237,0.22)', bd: C.line, c: C.mist, a: A * eo(seg(t, 55.9 + k * 0.15, 56.3 + k * 0.15)) }) + 14; });
	}
	// final lockup
	const F2 = seg(t, 57.3, 58.1);
	if (F2 > 0) {
		const fade = 1 - seg(t, 59.55, 60);
		const g = ctx.createRadialGradient(960, 470, 0, 960, 470, 600);
		g.addColorStop(0, `rgba(124,58,237,${0.25 * F2})`);
		g.addColorStop(1, 'rgba(124,58,237,0)');
		ctx.fillStyle = g;
		ctx.fillRect(0, 0, W, H);
		const flash = Math.max(0, 1 - Math.abs(t - 58.2) / 0.6);
		mark(640, 470, 4.6, seg(t, 57.3, 58.3), fade, flash);
		txtReveal('MatchPay', 830, 515, seg(t, 57.9, 58.6), { size: 140, f: 'd', w: 700, a: fade });
		txt('Chaque virement, son client. Chaque facture, son paiement.', 960, 650, { size: 34, c: C.t2, al: 'center', a: fade * eo(seg(t, 58.4, 58.9)) });
		txt('Kodikos 3.0 · Pool 2 · Data & BI', 960, 710, { size: 22, c: C.v3, al: 'center', a: fade * eo(seg(t, 58.7, 59.1)) });
	}
}

// ---------------------------------------------------------------- frame
window.DURATION = DURATION;
window.renderFrame = function (t) {
	t = clamp(t, 0, DURATION);
	ctx.setTransform(1, 0, 0, 1, 0, 0);
	ctx.globalAlpha = 1;
	background(t);
	sceneIntro(t);
	sceneGate(t);
	sceneMesh(t);
	scenePlatform(t);
	sceneBank(t);
	sceneAgent(t);
	sceneOutro(t);
	chapterTitle(t, 7.5, 27.0, '01', 'Moteur de collecte', null);
	txt('Découvrir ce qui existe · sans rien ingérer', 172, 222, { size: 22, c: C.t3, a: win(t, 8.0, 19.3, 0.5, 0.4) });
	txt('Connecteurs · filtre PII · modèles de journaux (Drain)', 172, 222, { size: 22, c: C.t3, a: win(t, 19.4, 27.0, 0.5, 0.4) });
	chrome(t);
	vignette();
	const fadeIn = 1 - seg(t, 0, 0.5);
	if (fadeIn > 0) { ctx.fillStyle = `rgba(0,0,0,${fadeIn})`; ctx.fillRect(0, 0, W, H); }
};
