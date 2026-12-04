const da = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const daShort = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 0 });
const pctFmt = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 1 });

export const money = (v: number | null | undefined) => (v == null ? '—' : `${da.format(v)} DA`);
export const moneyShort = (v: number | null | undefined) => {
	if (v == null) return '—';
	if (Math.abs(v) >= 1_000_000) return `${da.format(v / 1_000_000).replace(/,00$/, '')} M DA`;
	return `${daShort.format(v)} DA`;
};
export const pct = (v: number | null | undefined) => (v == null ? '—' : pctFmt.format(v));
export const date = (iso: string | null | undefined) => {
	if (!iso) return '—';
	const [y, m, d] = iso.slice(0, 10).split('-');
	return `${d}/${m}/${y}`;
};
export const time = (iso: string | null | undefined) => (iso ? iso.slice(11, 16) : '—');

export const BAND_LABEL: Record<string, string> = {
	confident: 'Confiant',
	review: 'À vérifier',
	unmatched: 'Non rapproché',
	not_customer: 'Hors clients',
	event: 'Chèque rejeté'
};
export const STATUS_LABEL: Record<string, string> = {
	proposed: 'Proposé',
	approved: 'Validé',
	changed: 'Corrigé',
	rejected: 'Écarté'
};
export const METHOD_LABEL: Record<string, string> = {
	rule: 'Règle (n° de facture)',
	model: 'Modèle (nom)',
	'model+algorithm': 'Modèle + combinaison',
	human: 'Comptable',
	baseline: 'Référence'
};
export const FLAG_LABEL: Record<string, string> = {
	partial: 'Paiement partiel',
	grouped: 'Plusieurs factures',
	single_fifo: 'Montant identique sur plusieurs factures',
	overpayment: 'Trop-perçu',
	none: 'Aucune facture ouverte',
	cheque_rejection: 'Rejet de chèque',
	unlinked: 'Remise introuvable',
	partially_allocated: 'Affectation partielle'
};
export const flagLabel = (f: string) => FLAG_LABEL[f] ?? (f.startsWith('linked:') ? 'Lié à la remise' : f);
