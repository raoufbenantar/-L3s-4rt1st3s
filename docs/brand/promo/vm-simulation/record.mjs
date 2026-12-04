// Records the split-screen simulation: the simulated company machine (left) and the REAL MatchPay
// app (right) discovering, approving, ingesting and mining it. Run ./run.sh first.
//   PUPPETEER_FROM=/path/to/package.json node record.mjs [--out ../matchpay-vm-connection.webm]
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(process.env.PUPPETEER_FROM || import.meta.url);
const puppeteer = require('puppeteer-core');
const arg = (k, d) => { const i = process.argv.indexOf(`--${k}`); return i > 0 ? process.argv[i + 1] : d; };
const OUT = resolve(here, arg('out', 'vm-connection.webm'));
const MP = 'http://127.0.0.1:8016';
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const b = await puppeteer.launch({ executablePath: process.env.CHROME || '/usr/bin/google-chrome', headless: true, args: ['--site-per-process'] });
const page = await b.newPage();
await page.setViewport({ width: 1920, height: 1080 });
await page.goto('http://127.0.0.1:8090/stage', { waitUntil: 'domcontentloaded' });
const mp = () => page.frames().find((f) => f.url().startsWith(MP));
const cap = (n, t) => page.evaluate((n, t) => window.setCap(n, t), n, t);
const pulse = () => page.evaluate(() => window.pulse());
async function go(path) {
	await mp().goto(MP + path, { waitUntil: 'networkidle2', timeout: 20000 }).catch(() => {});
	await sleep(600);
}
async function find(sel, text) {
	const h = await mp().evaluateHandle((sel, text) => [...document.querySelectorAll(sel)].find((e) => e.textContent.includes(text)) || null, sel, text);
	return h.asElement();
}
async function aim(el) {
	await el.evaluate((e) => e.scrollIntoView({ block: 'center' }));
	await sleep(300);
	const box = await el.boundingBox();
	if (box) await page.evaluate((x, y) => window.setCur(x, y), box.x + box.width / 2, box.y + box.height / 2);
	await sleep(600);
}
async function approve(name) {
	const row = await mp().evaluateHandle((name) => [...document.querySelectorAll('tr')].find((tr) => tr.textContent.includes(name) && [...tr.querySelectorAll('button')].some((b) => b.textContent.includes('Approuver'))) || null, name);
	const el = row.asElement();
	if (!el) return console.warn('no approvable row for', name);
	const btn = await el.$('button');
	await aim(btn);
	await btn.click();
	await pulse();
	await sleep(1300);
}

await sleep(1500);
const rec = await page.screencast({ path: OUT });
await cap('0', 'Une machine virtuelle simulée démarre : ERP Odoo, partage /srv, journal de caisse');
await sleep(5500);

await go('/catalog');
await cap('1', 'MatchPay sonde les ports autorisés et lit seulement les en-têtes des fichiers');
const scan = await find('button', 'Analyser');
await aim(scan);
await scan.click();
await pulse();
await sleep(4200);

await cap('2', 'Chaque source est classée et routée selon sa confiance · rien n’est encore ingéré');
await page.evaluate(() => window.setCur(1300, 640));
await sleep(3500);

await cap('3', 'L’administrateur approuve trois sources : le connecteur de chacune démarre alors');
for (const name of ['journal.sqlite', 'odoo-server.log', 'clients.csv']) await approve(name);
await sleep(1200);

await cap('4', 'Les connecteurs lisent en continu · secrets et identifiants masqués avant stockage');
for (let i = 0; i < 4; i++) {
	await go('/catalog');
	const counts = await find('.counts', 'Sources');
	if (counts) await counts.evaluate((e) => e.scrollIntoView({ block: 'center' }));
	await pulse();
	await sleep(2600);
}

await go('/processes');
await cap('5', 'L’agent reconstruit les processus à partir des événements collectés');
const mine = await find('button', 'Analyser les processus');
await aim(mine);
await mine.click();
await sleep(5000);
await go('/processes');
await sleep(2500);
await mp().evaluate(() => window.scrollBy({ top: 520, behavior: 'smooth' }));
await sleep(3000);

await cap('6', 'Format A : essai à blanc réussi → mode fantôme 14 jours, activé par l’administrateur');
const shadow = await find('button', 'Lancer en mode fantôme');
if (shadow) { await aim(shadow); await shadow.click(); await sleep(2500); }
await sleep(1500);

await go('/import');
await cap('7', 'Coupure générale : la collecte et tous les connecteurs s’arrêtent');
const kill = await find('button', 'Couper la collecte');
if (kill) { await aim(kill); await kill.click(); await pulse(); }
await sleep(4000);
await cap('✓', 'Tout s’est exécuté en local · aucune donnée n’a quitté les deux machines');
await sleep(3500);
await rec.stop();
await b.close();
console.log('wrote', OUT);
