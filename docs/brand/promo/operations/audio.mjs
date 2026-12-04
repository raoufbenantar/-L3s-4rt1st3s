// Synthesized soundtrack (no samples, no licences): evolving pad, soft pulse, transition whooshes,
// and bell strikes on the "matched" moments. Writes soundtrack.wav (48 kHz, stereo, 16-bit).
//   node audio.mjs
import { writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const SR = 48000, DUR = 60, N = SR * DUR;
const L = new Float32Array(N), R = new Float32Array(N);
const hz = (m) => 440 * Math.pow(2, (m - 69) / 12);
let seed = 7;
const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296) * 2 - 1;

// Pad: Am9 → Fmaj7 → Cadd9 → G6 (twice), soft saw-ish voices (6 harmonics), ±4 cents detune, crossfaded.
const chords = [[45, 57, 60, 64, 71], [41, 57, 60, 64, 69], [48, 55, 60, 64, 74], [43, 55, 59, 62, 64]];
const step = 7.5;
for (let c = 0; c < 8; c++) {
	const notes = chords[c % 4], t0 = c * step - 1.2, t1 = t0 + step + 2.4;
	for (const m of notes) for (const det of [-4, 4]) {
		const f = hz(m) * Math.pow(2, det / 1200), pan = det < 0 ? 0.35 : 0.65;
		for (let i = Math.max(0, Math.floor(t0 * SR)); i < Math.min(N, Math.floor(t1 * SR)); i++) {
			const t = i / SR, u = (t - t0) / (t1 - t0);
			const env = Math.sin(Math.PI * Math.min(1, Math.max(0, u))) ** 1.5;
			let s = 0;
			for (let h = 1; h <= 6; h++) s += Math.sin(2 * Math.PI * f * h * t + h) / (h * h * 0.8 + 0.2);
			const v = s * env * 0.010 * (m < 50 ? 1.4 : 1) * (1 + 0.15 * Math.sin(t * 0.7 + m));
			L[i] += v * (1 - pan); R[i] += v * pan;
		}
	}
}
// Pulse from the first chapter: soft kick on the beat (100 BPM) and a quiet hat on the off-beat.
const beat = 60 / 100;
for (let b = 0; b * beat < DUR; b++) {
	const t0 = 7.4 + b * beat;
	if (t0 > 57.3) break;
	const energy = 0.55 + 0.45 * Math.min(1, (t0 - 7.4) / 20);
	for (let i = 0; i < SR * 0.35; i++) {
		const j = Math.floor(t0 * SR) + i; if (j >= N) break;
		const t = i / SR, f = 45 + 80 * Math.exp(-t * 30);
		const v = Math.sin(2 * Math.PI * f * t) * Math.exp(-t * 9) * 0.22 * energy;
		L[j] += v; R[j] += v;
	}
	const th = t0 + beat / 2;
	let lp = 0;
	for (let i = 0; i < SR * 0.06; i++) {
		const j = Math.floor(th * SR) + i; if (j >= N) break;
		const n = rnd(); lp = lp * 0.2 + n * 0.8;
		const v = (n - lp) * Math.exp(-(i / SR) * 70) * 0.05 * energy;
		L[j] += v * 0.8; R[j] += v;
	}
}
// Whooshes into each chapter: band-passed noise sweeping up.
for (const tc of [7.4, 19.3, 27.3, 35.3, 45.3, 54.3, 57.3]) {
	const t0 = tc - 0.9, len = 1.2;
	let b0 = 0, b1 = 0;
	for (let i = 0; i < SR * len; i++) {
		const j = Math.floor(t0 * SR) + i; if (j < 0 || j >= N) continue;
		const u = i / (SR * len), fc = 300 + 5000 * u * u, q = 0.18;
		const w = 2 * Math.sin((Math.PI * fc) / SR);
		const x = rnd();
		const hp = x - b1 - q * b0; b0 += w * hp; b1 += w * b0; // state-variable filter, band output b0
		const v = b0 * Math.sin(Math.PI * u) ** 2 * 0.08;
		L[j] += v * (1 - u * 0.6); R[j] += v * (0.4 + u * 0.6);
	}
}
// Bells: logo check, the payment matched, the pipeline activated, final logo.
for (const [tb, root, gain] of [[5.25, 81, 0.11], [42.85, 84, 0.13], [53.35, 79, 0.08], [58.25, 81, 0.12]]) {
	for (const [ratio, a, d] of [[1, 1, 2.2], [2.01, 0.5, 1.4], [3.0, 0.3, 0.9], [4.2, 0.15, 0.6]]) {
		const f = hz(root) * ratio;
		for (let i = 0; i < SR * 3; i++) {
			const j = Math.floor(tb * SR) + i; if (j >= N) break;
			const t = i / SR;
			const v = Math.sin(2 * Math.PI * f * t) * Math.exp(-t * (1 / d) * 1.6) * a * gain * Math.min(1, t * 400);
			L[j] += v * 0.9; R[j] += v;
		}
	}
}
// Room: two short feedback delays, then master fade, soft clip, normalize to -1 dBFS.
for (const [dl, g] of [[0.161, 0.22], [0.233, 0.16]]) {
	const d = Math.floor(dl * SR);
	for (let i = d; i < N; i++) { L[i] += R[i - d] * g; R[i] += L[i - d] * g; }
}
let peak = 0;
for (let i = 0; i < N; i++) {
	const t = i / SR, fade = Math.min(1, t / 1.2) * Math.min(1, (DUR - t) / 2.5);
	L[i] = Math.tanh(L[i] * fade * 1.4); R[i] = Math.tanh(R[i] * fade * 1.4);
	peak = Math.max(peak, Math.abs(L[i]), Math.abs(R[i]));
}
const norm = 0.89 / peak;
const buf = Buffer.alloc(44 + N * 4);
buf.write('RIFF', 0); buf.writeUInt32LE(36 + N * 4, 4); buf.write('WAVE', 8); buf.write('fmt ', 12);
buf.writeUInt32LE(16, 16); buf.writeUInt16LE(1, 20); buf.writeUInt16LE(2, 22); buf.writeUInt32LE(SR, 24);
buf.writeUInt32LE(SR * 4, 28); buf.writeUInt16LE(4, 32); buf.writeUInt16LE(16, 34); buf.write('data', 36); buf.writeUInt32LE(N * 4, 40);
for (let i = 0; i < N; i++) { buf.writeInt16LE(Math.round(L[i] * norm * 32767), 44 + i * 4); buf.writeInt16LE(Math.round(R[i] * norm * 32767), 46 + i * 4); }
const out = resolve(dirname(fileURLToPath(import.meta.url)), 'soundtrack.wav');
writeFileSync(out, buf);
console.log('wrote', out, 'peak', peak.toFixed(3));
