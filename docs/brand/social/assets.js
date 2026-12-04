// MatchPay social and brand assets, drawn with the same primitives and tokens as the motion film
// (../promo/operations/scenes.js). Voice: calm, precise, accountant-to-accountant; no hype.
/* global cv, ctx, C, txt, txtReveal, measure, card, chip, seg2, dot, ring, check, key, mark, rr, fmtInt */

const ASSETS = {};
let AW = 1080, AH = 1080;

function canvasSize(w, h) {
	cv.width = AW = w;
	cv.height = AH = h;
	ctx.setTransform(1, 0, 0, 1, 0, 0);
}
function bgA(opts = {}) {
	ctx.fillStyle = opts.light ? C.mist : C.mid;
	ctx.fillRect(0, 0, AW, AH);
	if (opts.light) return;
	for (const [bx, by, r, al] of opts.glows || [[0.2, 0.15, 0.9, 0.22], [0.9, 0.85, 0.8, 0.16]]) {
		const g = ctx.createRadialGradient(bx * AW, by * AH, 0, bx * AW, by * AH, r * Math.max(AW, AH));
		g.addColorStop(0, `rgba(124,58,237,${al})`);
		g.addColorStop(1, 'rgba(124,58,237,0)');
		ctx.fillStyle = g;
		ctx.fillRect(0, 0, AW, AH);
	}
	ctx.save();
	ctx.strokeStyle = 'rgba(167,139,250,0.05)';
	ctx.lineWidth = 1;
	ctx.beginPath();
	for (let x = 0; x < AW; x += 54) { ctx.moveTo(x, 0); ctx.lineTo(x, AH); }
	for (let y = 0; y < AH; y += 54) { ctx.moveTo(0, y); ctx.lineTo(AW, y); }
	ctx.stroke();
	ctx.restore();
}
function brandFoot(page, total, y = AH - 64) {
	mark(92, y - 6, 0.62, 1);
	txt('MatchPay', 128, y + 2, { size: 26, f: 'd', w: 700 });
	if (page) txt(`${page} / ${total}`, AW - 64, y + 2, { size: 22, f: 'm', c: C.t3, al: 'right' });
}
function wrap(s, x, y, maxW, o) {
	const words = s.split(' ');
	let line = '', yy = y;
	const lh = (o.size || 28) * (o.lh || 1.22);
	for (const w of words) {
		const test = line ? line + ' ' + w : w;
		if (measure(test, o.size || 28, o.f || 's', o.w || 400) > maxW && line) { txt(line, x, yy, o); line = w; yy += lh; }
		else line = test;
	}
	if (line) txt(line, x, yy, o);
	return yy + lh;
}
const synth = (x, y) => chip('Données synthétiques', x, y, { size: 18, bg: 'rgba(124,58,237,0.22)', bd: C.line, c: C.v4 });

// ---------------------------------------------------------------- LinkedIn carousel, 1080 × 1350
ASSETS['carousel-1'] = () => {
	canvasSize(1080, 1350);
	bgA();
	txt('Où est passé', 80, 250, { size: 104, f: 'd', w: 700 });
	txt('ce virement ?', 80, 370, { size: 104, f: 'd', w: 700, c: C.v3 });
	card(80, 520, 920, 190, { r: 22, fill: C.s1, stroke: C.lineStrong, lw: 2, glow: 30 });
	txt('27/11/2026', 120, 590, { size: 28, f: 'm', c: C.t3 });
	txt('VERSEMENT MANSNURI MATERIAUX', 120, 650, { size: 38, f: 'm', w: 500 });
	txt('+ 2 435 000,00 DA', 960, 590, { size: 36, f: 'd', w: 700, al: 'right' });
	txt('Pas de numéro de facture. Un nom mal écrit.', 80, 810, { size: 36, c: C.t2 });
	txt('Votre comptable cherche. Le client attend.', 80, 862, { size: 36, c: C.t2 });
	txt('Le DAF bloque un client qui a déjà payé.', 80, 914, { size: 36, c: C.t2 });
	txt('Glissez →', 1000, 1180, { size: 28, w: 600, c: C.v3, al: 'right' });
	brandFoot(1, 5);
};
ASSETS['carousel-2'] = () => {
	canvasSize(1080, 1350);
	bgA({ glows: [[0.85, 0.15, 0.9, 0.2]] });
	txt('Le même client,', 80, 230, { size: 84, f: 'd', w: 700 });
	txt('trois écritures.', 80, 330, { size: 84, f: 'd', w: 700, c: C.v3 });
	const rows = [['SARL BEN ALI MOHAMMED', 'Odoo · fiche client', 's'], ['VIR RECU DE ETS BENALI MED', 'Relevé bancaire', 'm'], ['بن علي محمد', 'Excel · suivi commercial', 'a']];
	rows.forEach(([s, src, f], i) => {
		const y = 430 + i * 170;
		card(80, y, 920, 140, { r: 20, fill: C.s1, stroke: C.line });
		txt(s, f === 'a' ? 960 : 120, y + 66, { size: f === 'a' ? 46 : 36, f, w: 500, al: f === 'a' ? 'right' : 'left' });
		txt(src, 120, y + 112, { size: 24, c: C.t3 });
	});
	card(80, 960, 920, 130, { r: 20, fill: 'rgba(124,58,237,0.3)', stroke: C.v3, lw: 2.5, glow: 30 });
	txt('Squelette consonantique : BNL MHMD', 120, 1020, { size: 34, f: 'm', w: 500, c: C.v4 });
	txt('Arabe et latin rapprochés, sans tableur.', 120, 1066, { size: 26, c: C.t2 });
	brandFoot(2, 5);
};
ASSETS['carousel-3'] = () => {
	canvasSize(1080, 1350);
	bgA();
	txt('MatchPay propose.', 80, 230, { size: 76, f: 'd', w: 700 });
	txt('Votre comptable décide.', 80, 326, { size: 76, f: 'd', w: 700, c: C.v3 });
	card(80, 430, 920, 520, { r: 24, fill: C.s1, stroke: C.lineStrong, lw: 2 });
	txt('Proposition', 120, 500, { size: 26, c: C.t3 });
	txt('SARL MANSOURI MATERIAUX', 120, 556, { size: 38, f: 'm', w: 500 });
	[['confiance', '0,93'], ['méthode', 'modèle + algorithme'], ['factures', '2026-0475 · 2026-0486']].forEach(([k, v], i) => {
		txt(k, 120, 640 + i * 62, { size: 26, c: C.t3 });
		txt(v, 960, 640 + i * 62, { size: 28, f: 'm', al: 'right' });
	});
	['J', 'K', 'A', 'R'].forEach((k, i) => key(k, 160 + i * 80, 870, { hot: k === 'A' }));
	txt('naviguer · valider · écarter', 500, 880, { size: 24, c: C.t3 });
	txt('Chaque ligne reste une proposition', 80, 1060, { size: 36, c: C.t2 });
	txt('jusqu’à la validation humaine.', 80, 1110, { size: 36, c: C.t2 });
	brandFoot(3, 5);
};
ASSETS['carousel-4'] = () => {
	canvasSize(1080, 1350);
	bgA({ glows: [[0.15, 0.9, 0.9, 0.2]] });
	txt('Mesuré contre', 80, 230, { size: 84, f: 'd', w: 700 });
	txt('des règles simples.', 80, 330, { size: 84, f: 'd', w: 700, c: C.v3 });
	synth(80, 400);
	txt('Lignes sans référence de facture · n = 280', 80, 480, { size: 26, c: C.t3 });
	const bars = [['Nom exact', 33.6, '0 / 94'], ['Nom approché', 46.1, '1 / 129'], ['Nom approché + montant', 66.1, '4 / 185'], ['MatchPay', 72.9, '4 / 204']];
	bars.forEach(([n, v, err], i) => {
		const y = 560 + i * 120, top = i === 3;
		txt(n, 80, y, { size: 28, w: top ? 700 : 400, c: top ? C.mist : C.t2 });
		rr(80, y + 18, 760, 40, 10); ctx.fillStyle = C.s2; ctx.fill();
		rr(80, y + 18, 760 * v / 100, 40, 10); ctx.save(); ctx.fillStyle = top ? C.v2 : C.t4; if (top) { ctx.shadowColor = C.violet; ctx.shadowBlur = 24; } ctx.fill(); ctx.restore();
		txt(`${String(v).replace('.', ',')} %`, 1000, y + 50, { size: 30, f: 'm', w: 500, al: 'right', c: top ? C.v4 : C.t2 });
	});
	txt('Couverture confiante · erreurs client dans cette bande :', 80, 1060, { size: 24, c: C.t3 });
	txt('0/94 · 1/129 · 4/185 · 4/204. Les règles gagnent quand la', 80, 1098, { size: 24, c: C.t3 });
	txt('facture est citée : c’est pourquoi elles passent en premier.', 80, 1136, { size: 24, c: C.t3 });
	brandFoot(4, 5);
};
ASSETS['carousel-5'] = () => {
	canvasSize(1080, 1350);
	bgA({ glows: [[0.5, 0.35, 0.9, 0.28]] });
	mark(540, 330, 5.2, 1, 1, 0.6);
	txt('Le fichier d’import Odoo,', 540, 560, { size: 64, f: 'd', w: 700, al: 'center' });
	txt('prêt avant midi.', 540, 640, { size: 64, f: 'd', w: 700, al: 'center', c: C.v3 });
	['Tout tourne sur votre machine.', 'Aucune donnée ne quitte l’entreprise.', 'Un humain valide chaque ligne.'].forEach((s, i) => {
		check(250, 742 + i * 64, 30, C.v3, 1, 5);
		txt(s, 290, 752 + i * 64, { size: 32, c: C.t2 });
	});
	card(140, 960, 800, 120, { r: 60, fill: C.violet, stroke: null, glow: 40 });
	txt('Test gratuit sur votre propre relevé', 540, 1032, { size: 34, f: 'd', w: 700, al: 'center' });
	txt('Message privé · ou WhatsApp', 540, 1140, { size: 26, c: C.t3, al: 'center' });
	brandFoot(5, 5);
};

// ---------------------------------------------------------------- square posts, 1080 × 1080
ASSETS['post-hook'] = () => {
	canvasSize(1080, 1080);
	bgA({ glows: [[0.5, 0.4, 0.9, 0.3]] });
	mark(540, 250, 4.6, 1, 1, 0.5);
	txt('Chaque virement, son client.', 540, 470, { size: 62, f: 'd', w: 700, al: 'center' });
	txt('Chaque facture, son paiement.', 540, 550, { size: 62, f: 'd', w: 700, al: 'center', c: C.v3 });
	txt('ما تبقاش تحوّس على شكون خلّص', 540, 680, { size: 50, f: 'a', w: 600, al: 'center', c: C.t2 });
	txt('Rapprochement bancaire pour les grossistes algériens · sur site', 540, 820, { size: 28, c: C.t3, al: 'center' });
	brandFoot(null, null, 1000);
};
ASSETS['post-trust'] = () => {
	canvasSize(1080, 1080);
	bgA({ light: true });
	ctx.fillStyle = C.mid;
	rr(60, 60, 960, 960, 36); ctx.fill();
	txt('Ce que MatchPay', 120, 200, { size: 64, f: 'd', w: 700 });
	txt('ne fait jamais.', 120, 280, { size: 64, f: 'd', w: 700, c: C.v3 });
	['Écrire dans votre ERP sans validation.', 'Envoyer vos relevés dans le cloud.', 'Payer une facture deux fois (invariants vérifiés).', 'Cacher pourquoi il propose un client.', 'Dire « 99 % de précision ».'].forEach((s, i) => {
		const y = 400 + i * 104;
		dot(150, y - 10, 22, 'rgba(248,113,113,0.18)');
		seg2(140, y - 20, 160, y, { c: C.red, lw: 4 }); seg2(160, y - 20, 140, y, { c: C.red, lw: 4 });
		txt(s, 200, y, { size: 32, c: C.t2 });
	});
	brandFoot(null, null, 960);
};

// ---------------------------------------------------------------- story, 1080 × 1920
ASSETS['story'] = () => {
	canvasSize(1080, 1920);
	bgA({ glows: [[0.5, 0.25, 0.9, 0.3], [0.5, 0.9, 0.7, 0.18]] });
	mark(540, 330, 5.4, 1, 1, 0.5);
	txt('400 lignes de relevé.', 540, 620, { size: 70, f: 'd', w: 700, al: 'center' });
	txt('60 sans référence.', 540, 710, { size: 70, f: 'd', w: 700, al: 'center' });
	txt('Bouclé avant midi.', 540, 800, { size: 70, f: 'd', w: 700, al: 'center', c: C.v3 });
	const steps = [['1', 'Importer', 'relevé, factures, clients'], ['2', 'Vérifier', 'les propositions, preuves à l’appui'], ['3', 'Exporter', 'le fichier d’import Odoo']];
	steps.forEach(([n, s, d], i) => {
		const y = 960 + i * 180;
		card(120, y, 840, 140, { r: 24, fill: C.s1, stroke: C.line });
		dot(200, y + 70, 36, C.violet, 1, 20);
		txt(n, 200, y + 82, { size: 36, f: 'd', w: 700, al: 'center' });
		txt(s, 270, y + 62, { size: 38, f: 'd', w: 700 });
		txt(d, 270, y + 104, { size: 26, c: C.t3 });
	});
	synth(540 - 130, 1560);
	txt('Test gratuit sur votre relevé · lien en bio', 540, 1680, { size: 32, w: 600, al: 'center', c: C.v4 });
	brandFoot(null, null, 1840);
};

// ---------------------------------------------------------------- LinkedIn banner, 1584 × 396
ASSETS['linkedin-banner'] = () => {
	canvasSize(1584, 396);
	bgA({ glows: [[0.75, 0.5, 0.6, 0.3]] });
	mark(560, 175, 2.4, 1);
	txt('MatchPay', 680, 200, { size: 74, f: 'd', w: 700 });
	txt('Chaque virement, son client. Chaque facture, son paiement.', 560, 268, { size: 28, c: C.t2 });
	txt('Rapprochement bancaire sur site · grossistes B2B · Algérie', 560, 314, { size: 22, c: C.v3 });
};

// ---------------------------------------------------------------- brand sheet v2, 1920 × 1080
ASSETS['brand-sheet-v2'] = () => {
	canvasSize(1920, 1080);
	bgA({ glows: [[0.15, 0.2, 0.6, 0.18]] });
	txt('MatchPay · identité v2', 80, 110, { size: 52, f: 'd', w: 700 });
	txt('Calme, précis, conçu pour les comptables. Un seul système pour l’app, le deck, les posts et la vidéo.', 80, 156, { size: 24, c: C.t3 });
	// logo
	card(80, 200, 560, 380, { r: 24, fill: C.s1, stroke: C.line });
	txt('Logo', 110, 245, { size: 22, w: 600, c: C.v3 });
	mark(210, 380, 2.4, 1);
	txt('MatchPay', 300, 402, { size: 58, f: 'd', w: 700 });
	txt('flèches = collecter · anneau = organiser · coche = décider', 110, 540, { size: 18, c: C.t3 });
	// palette
	card(670, 200, 560, 380, { r: 24, fill: C.s1, stroke: C.line });
	txt('Couleurs', 700, 245, { size: 22, w: 600, c: C.v3 });
	[['Midnight', '#0F1026', 'fond, texte'], ['Violet', '#7C3AED', 'action, marque'], ['Violet clair', '#8B5CF6', 'secondaire'], ['Amber', '#F59E0B', 'uniquement « rapproché »'], ['Mist', '#F4F4F6', 'surfaces claires']].forEach(([n, hex, use], i) => {
		const y = 280 + i * 58;
		rr(700, y, 44, 44, 10); ctx.fillStyle = hex; ctx.fill(); ctx.strokeStyle = C.line; ctx.stroke();
		txt(n, 762, y + 20, { size: 22, w: 600 });
		txt(`${hex} · ${use}`, 762, y + 42, { size: 17, f: 'm', c: C.t3 });
	});
	// type
	card(1260, 200, 580, 380, { r: 24, fill: C.s1, stroke: C.line });
	txt('Typographie', 1290, 245, { size: 22, w: 600, c: C.v3 });
	txt('Space Grotesk', 1290, 310, { size: 44, f: 'd', w: 700 });
	txt('titres, chiffres clés', 1290, 340, { size: 18, c: C.t3 });
	txt('Inter · texte courant', 1290, 400, { size: 32 });
	txt('IBM Plex Mono · 1 147 000,00', 1290, 455, { size: 26, f: 'm' });
	txt('بن علي محمد', 1290 + measure('بن علي محمد', 34, 'a', 600), 520, { size: 34, f: 'a', w: 600, al: 'right' });
	txt('· IBM Plex Sans Arabic', 1310 + measure('بن علي محمد', 34, 'a', 600), 518, { size: 22, c: C.t3 });
	// statuses
	card(80, 610, 860, 220, { r: 24, fill: C.s1, stroke: C.line });
	txt('Statuts', 110, 655, { size: 22, w: 600, c: C.v3 });
	let x = 110;
	[['Rapproché', C.amber, '#1a1203'], ['À vérifier', C.v2, C.white], ['Non trouvé', C.s3, C.t2], ['Hors client', C.s2, C.t3], ['Chèque rejeté', 'rgba(248,113,113,0.25)', C.red]].forEach(([s, bg, c]) => { x += chip(s, x, 720, { size: 20, w: 600, bg, c }) + 14; });
	ring(140, 785, 18, C.amber, 5, 1); check(140, 785, 20, C.white, 1, 3.5);
	txt('L’ambre est réservé au moment « rapproché » : jamais pour décorer.', 180, 793, { size: 19, c: C.t2 });
	// voice
	card(970, 610, 870, 220, { r: 24, fill: C.s1, stroke: C.line });
	txt('Voix', 1000, 655, { size: 22, w: 600, c: C.v3 });
	txt('Oui : « Chaque ligne reste une proposition jusqu’à votre validation. »', 1000, 705, { size: 20 });
	txt('Oui : « Mesuré contre des règles simples, données synthétiques. »', 1000, 745, { size: 20 });
	txt('Non : « IA magique », « 99 % de précision », « autonome ».', 1000, 785, { size: 20, c: C.red });
	// touchpoints
	txt('Points de contact', 80, 885, { size: 22, w: 600, c: C.v3 });
	x = 80;
	['Application web (desktop + mobile)', 'Figma', 'Deck', 'Film 60 s', 'Carrousel LinkedIn', 'Posts · story · bannière', 'One-pager WhatsApp'].forEach((s) => { x += chip(s, x, 930, { size: 19, bg: 'rgba(124,58,237,0.2)', bd: C.line }) + 12; });
	txt('Tokens partagés : web/src/app.css · docs/brand/social/assets.js · docs/brand/promo/operations/scenes.js', 80, 1010, { size: 18, f: 'm', c: C.t4 });
};

window.ASSET_NAMES = Object.keys(ASSETS);
window.drawAsset = (name) => { ASSETS[name](); return [AW, AH]; };
