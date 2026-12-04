// Render every asset to PNG, plus the LinkedIn carousel as one PDF (one 1080×1350 page per slide).
//   PUPPETEER_FROM=/path/to/package.json node render.mjs
import { mkdirSync, writeFileSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createRequire } from 'node:module';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(process.env.PUPPETEER_FROM || import.meta.url);
const puppeteer = require('puppeteer-core');
const out = resolve(here, 'out');
mkdirSync(out, { recursive: true });
const b = await puppeteer.launch({ executablePath: process.env.CHROME || '/usr/bin/google-chrome', headless: true, args: ['--allow-file-access-from-files'] });
const p = await b.newPage();
p.on('pageerror', (e) => { console.error('page error:', e.message); process.exitCode = 1; });
await p.goto(pathToFileURL(resolve(here, 'index.html')).href);
await p.evaluate(async () => { for (const f of ['700 40px SG', '400 40px IN', '600 40px IN', '400 40px AR', '600 40px AR', '400 40px MO', '500 40px MO']) await document.fonts.load(f); await document.fonts.ready; });
const names = await p.evaluate(() => window.ASSET_NAMES);
for (const n of names) {
	const url = await p.evaluate((n) => { window.drawAsset(n); return document.getElementById('c').toDataURL('image/png'); }, n);
	writeFileSync(resolve(out, `matchpay-${n}.png`), Buffer.from(url.split(',')[1], 'base64'));
	console.log('wrote', `out/matchpay-${n}.png`);
}
const slides = names.filter((n) => n.startsWith('carousel-')).map((n) => readFileSync(resolve(out, `matchpay-${n}.png`)).toString('base64'));
const pdf = await b.newPage();
await pdf.setContent(`<html><head><style>@page{size:1080px 1350px;margin:0}body{margin:0}img{display:block;width:1080px;height:1350px;page-break-after:always}</style></head><body>${slides.map((s) => `<img src="data:image/png;base64,${s}">`).join('')}</body></html>`);
await pdf.pdf({ path: resolve(out, 'matchpay-carousel-ou-est-passe-ce-virement.pdf'), width: '1080px', height: '1350px', printBackground: true });
console.log('wrote out/matchpay-carousel-ou-est-passe-ce-virement.pdf');
await b.close();
