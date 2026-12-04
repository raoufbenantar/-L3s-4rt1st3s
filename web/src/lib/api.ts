// Typed client for the local MatchPay API (same origin, /api). No third-party calls.

export type Band = 'confident' | 'review' | 'unmatched' | 'not_customer' | 'event';
export type Status = 'proposed' | 'approved' | 'changed' | 'rejected';

export interface Allocation {
	invoice_no: string;
	amount: number;
}
export interface LineView {
	line_id: string;
	date: string;
	amount: number;
	label: string;
	line_type: string;
	cheque_no: string;
	row: number;
	band: Band | null;
	status: Status | null;
	method: string | null;
	confidence: number | null;
	customer_key: string | null;
	customer_name: string | null;
	allocations: Allocation[];
	flags: string[];
	reasons: string[];
}
export interface Feature {
	feature: string;
	label: string;
	value: number;
	effect: number;
}
export interface CandidateView {
	customer_key: string;
	name: string;
	probability: number;
	evidence: { matched_form?: string; top_features?: Feature[]; rule?: string };
}
export interface OpenInvoice {
	invoice_no: string;
	date: string;
	due_date?: string;
	amount: number;
	available: number;
}
export interface LineDetail extends LineView {
	candidates: CandidateView[];
	open_invoices: Record<string, OpenInvoice[]>;
	approved_by: string;
	config_version: string;
	source: { file: string; row: number; bank: string; label_clean: string };
}
export interface CustomerView {
	customer_key: string;
	name: string;
	aliases: string[];
	ref: string;
	open_invoices: OpenInvoice[];
}
export interface Summary {
	payments: number;
	by_band: Partial<Record<Band, number>>;
	by_method: Record<string, number>;
	by_status: Partial<Record<Status, number>>;
	da: Record<string, number>;
	da_total: number;
	da_approved: number;
	da_unapplied: number;
	events: number;
	events_pending: number;
	not_customer: number;
	ran_at: string | null;
	run_seconds: number | null;
	config_version: string;
}
export interface AppStatus {
	loaded: boolean;
	ran: boolean;
	source: string | null;
	profile: string | null;
	warnings: string[];
	imported_at: string | null;
	ran_at: string | null;
	reimport?: boolean;
	checks?: Record<string, number | string>;
	counts: { lines: number; customers: number; invoices: number };
}
export interface Dataset {
	id: string;
	title: string;
	available: boolean;
}
export interface AuditRow {
	at: string;
	actor: string;
	action: string;
	object: string;
	detail: Record<string, unknown>;
}
export interface Metrics {
	n: number;
	confident: number;
	coverage: number;
	cust_precision: number | null;
	cust_errors: number;
	cust_err_upper95: number | null;
	alloc_precision: number | null;
	proposal_cust_correct: number;
	proposal_full_correct: number;
	review: number;
	unmatched: number;
}
export interface Results {
	set: string;
	n: number;
	thresholds: Record<string, number | string>;
	systems: Record<string, { overall: Metrics; no_reference: Metrics; by_kind: Record<string, Metrics> }>;
}

export interface LedgerTotals {
	credits: number;
	debits: number;
	allocated_committed: number;
	allocated_reserved: number;
	unapplied: number;
	unapplied_unmatched: number;
	fees: number;
	reversals: number;
	other_debits: number;
	net: number;
	lines: number;
	invoices_touched: number;
	invoices_closed_if_all_approved: number;
}
export interface Ledger {
	ok: boolean;
	violations: string[];
	totals: LedgerTotals;
}

export interface ScanCandidate {
	id: string;
	path: string;
	name: string;
	folder: string;
	ext: string;
	size: number;
	modified: string;
	kind: 'bank_statement' | 'invoices' | 'customers' | 'document_pdf' | 'image' | 'unknown';
	confidence: number;
	reason: string;
	ingestible: boolean;
	profile: string;
	columns: string[];
}
export interface Scan {
	roots: string[];
	scanned: number;
	seconds: number;
	candidates: ScanCandidate[];
	proposal: Partial<Record<'bank_statement' | 'invoices' | 'customers', string>>;
}
export interface TraceStep {
	process: string;
	module: string;
	ms: number;
	out: Record<string, number | boolean>;
}
export interface Processes {
	modules: string[];
	active: string[];
	processes: { name: string; title: string; steps: string[]; active: boolean; after?: string; outputs?: string[] }[];
	last_trace: TraceStep[];
}

export class ApiError extends Error {
	problems: string[];
	constructor(message: string, problems: string[] = []) {
		super(message);
		this.problems = problems;
	}
}

type Fetch = typeof fetch;

async function call<T>(f: Fetch, path: string, init?: RequestInit): Promise<T> {
	let res: Response;
	try {
		res = await f(`/api/${path}`, init);
	} catch {
		throw new ApiError("Le serveur MatchPay local ne répond pas. Lancez `make demo`.");
	}
	if (!res.ok) {
		let message = `Erreur ${res.status}`;
		let problems: string[] = [];
		try {
			const body = await res.json();
			const d = body.detail;
			if (typeof d === 'string') message = d;
			else if (d?.message) {
				message = d.message;
				problems = d.problems ?? [];
			}
		} catch {
			/* not JSON */
		}
		throw new ApiError(message, problems);
	}
	return res.json() as Promise<T>;
}

const json = (body: unknown): RequestInit => ({
	method: 'POST',
	headers: { 'content-type': 'application/json' },
	body: JSON.stringify(body)
});

export const api = {
	status: (f: Fetch = fetch) => call<AppStatus>(f, 'status'),
	summary: (f: Fetch = fetch) => call<Summary>(f, 'summary'),
	datasets: (f: Fetch = fetch) => call<Dataset[]>(f, 'datasets'),
	health: (f: Fetch = fetch) => call<{ ok: boolean; model: boolean; profiles: string[] }>(f, 'health'),
	importDemo: (id: string) => call<AppStatus>(fetch, `import/demo/${id}`, { method: 'POST' }),
	importFiles: (form: FormData) => call<AppStatus>(fetch, 'import', { method: 'POST', body: form }),
	run: (user: string) => call<Summary>(fetch, 'run', json({ user })),
	lines: (f: Fetch = fetch) => call<LineView[]>(f, 'lines'),
	line: (id: string) => call<LineDetail>(fetch, `lines/${id}`),
	customers: (q: string) => call<CustomerView[]>(fetch, `customers?q=${encodeURIComponent(q)}`),
	decide: (
		id: string,
		body: { action: 'approve' | 'reject' | 'change' | 'reopen'; user: string; customer_key?: string; allocations?: Allocation[]; note?: string }
	) => call<LineView>(fetch, `lines/${id}/decision`, json(body)),
	approveBulk: (user: string) => call<Summary & { approved: number }>(fetch, 'approve-bulk', json({ band: 'confident', user })),
	audit: (f: Fetch = fetch) => call<AuditRow[]>(f, 'audit'),
	quality: (f: Fetch = fetch) =>
		call<{ lineage: Record<string, unknown>[]; warnings: string[]; checks: Record<string, number | string>; tables: string[]; reimport: boolean }>(f, 'quality'),
	results: (f: Fetch = fetch) => call<Results>(f, 'results'),
	ledger: (f: Fetch = fetch) => call<Ledger>(f, 'ledger'),
	processes: (f: Fetch = fetch) => call<Processes>(f, 'processes'),
	scan: (user: string) => call<Scan>(fetch, `sources/scan?user=${encodeURIComponent(user)}`),
	sourcesState: (f: Fetch = fetch) => call<{ enabled: boolean; config_enabled: boolean; switched_off_by: string; at: string }>(f, 'sources/state'),
	switchSources: (enabled: boolean, user: string) =>
		call<{ enabled: boolean; config_enabled: boolean; switched_off_by: string; at: string }>(fetch, 'sources/switch', json({ enabled, user })),
	approveSources: (body: { statement: string; invoices: string; customers: string; user: string }) =>
		call<AppStatus>(fetch, 'sources/approve', json(body)),
	exportUrl: (kind: string, user: string) => `/api/export/${kind}?user=${encodeURIComponent(user)}`
};
