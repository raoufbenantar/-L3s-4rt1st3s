// Render the animation to MP4 (or stills) with headless Chrome + ffmpeg.
//   node render.mjs --stills 1,4,9,13            -> stills/t-<s>.png
//   node render.mjs --out matchpay-operations-60s.mp4 [--fps 60] [--audio soundtrack.wav]
// Needs: puppeteer-core (NODE_PATH or local node_modules), Google Chrome, ffmpeg.
import { spawn } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createRequire } from 'node:module';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(process.env.PUPPETEER_FROM || import.meta.url);
const puppeteer = require('puppeteer-core');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i > 0 ? process.argv[i + 1] : d; };
const chrome = process.env.CHROME || '/usr/bin/google-chrome';
const fps = Number(arg('fps', 60));

const browser = await puppeteer.launch({ executablePath: chrome, headless: true, args: ['--allow-file-access-from-files', '--disable-gpu-vsync', '--force-device-scale-factor=1'] });
const page = await browser.newPage();
await page.setViewport({ width: 1920, height: 1080, deviceScaleFactor: 1 });
page.on('pageerror', (e) => { console.error('page error:', e.message); process.exitCode = 1; });
await page.goto(pathToFileURL(resolve(here, 'index.html')).href + '?render=1');
await page.evaluate(async () => { await document.fonts.load('700 40px SG'); await document.fonts.load('400 40px IN'); await document.fonts.load('400 40px AR'); await document.fonts.load('400 40px MO'); await document.fonts.load('500 40px MO'); await document.fonts.ready; });
const grab = (t) => page.evaluate((t) => { window.renderFrame(t); return document.getElementById('c').toDataURL('image/png'); }, t);

const stills = arg('stills');
if (stills) {
	mkdirSync(resolve(here, 'stills'), { recursive: true });
	for (const s of stills.split(',').map(Number)) {
		const url = await grab(s);
		writeFileSync(resolve(here, `stills/t-${String(s).padStart(5, '0')}.png`), Buffer.from(url.split(',')[1], 'base64'));
	}
	await browser.close();
	process.exit();
}

const out = resolve(here, arg('out', 'matchpay-operations-60s.mp4'));
const audio = arg('audio');
const total = Math.round((await page.evaluate(() => window.DURATION)) * fps);
const ff = spawn('ffmpeg', [
	'-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', String(fps), '-i', '-',
	...(audio ? ['-i', resolve(here, audio)] : []),
	'-c:v', 'libx264', '-preset', 'slow', '-crf', '16', '-pix_fmt', 'yuv420p', '-movflags', '+faststart',
	...(audio ? ['-c:a', 'aac', '-b:a', '192k', '-shortest'] : []),
	out
], { stdio: ['pipe', 'inherit', 'inherit'] });
const started = Date.now();
for (let f = 0; f < total; f++) {
	const url = await page.evaluate((t) => { window.renderFrame(t); return document.getElementById('c').toDataURL('image/jpeg', 0.96); }, f / fps);
	if (!ff.stdin.write(Buffer.from(url.split(',')[1], 'base64'))) await new Promise((r) => ff.stdin.once('drain', r));
	if (f % 300 === 0) console.log(`frame ${f}/${total} · ${((Date.now() - started) / 1000).toFixed(0)} s`);
}
ff.stdin.end();
await new Promise((r) => ff.on('close', r));
await browser.close();
console.log('wrote', out);
