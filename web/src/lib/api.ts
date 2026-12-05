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

export interface DemoProof {
	payments: number;
	da_total: number;
	rule_only: { lines: number; da: number };
	matchpay: { proposed: number; da_proposed: number; confident: number; da_confident: number };
	truth: null | {
		dataset: string;
		rule: { n: number; correct: number };
		confident: { n: number; correct: number };
		review_top: { n: number; correct: number };
		exact?: { n: number; correct: number };
		note: string;
	};
}

export interface VpsChannelFile {
	name: string;
	bytes: number;
	sha256: string;
}
export interface VpsChannel {
	id: string;
	label: string;
	description: string;
	files: VpsChannelFile[];
}
export interface VpsScanCandidate extends ScanCandidate {
	sha256: string;
	duplicate_of: string;
	triage_status: 'approved' | 'duplicate_overridden' | 'decoy_refused' | 'rejected';
}
export interface VpsVerificationRow {
	row: number;
	date: string;
	amount: number;
	label: string;
	customer_key: string | null;
	customer_name: string | null;
	invoices: string[];
	expected_invoices: string[];
	band: Band | null;
	method: string | null;
	confidence: number | null;
	verdict: 'OK' | 'MISMATCH' | 'MISSING';
	highlight: string;
}
export interface VpsLogStep {
	step: string;
	time: string;
	title: string;
	lines: string[];
}
export interface VpsProof {
	available: boolean;
	meta?: {
		host: string;
		port: number;
		user: string;
		node: string;
		remote_base: string;
		stamp: string;
		scan_seconds: number;
		run_seconds: number;
		ledger_ok: boolean;
		matched_ok: number;
		matched_total: number;
		files_remote: number;
		files_scanned: number;
		ingestible_count: number;
		approved_count: number;
		rejected_count: number;
		ingested_counts?: { lines?: number; invoices?: number; customers?: number };
	};
	channels?: VpsChannel[];
	scan_candidates?: VpsScanCandidate[];
	verification_rows?: VpsVerificationRow[];
	audit?: AuditRow[];
	log_steps?: VpsLogStep[];
}

export interface BiTables {
	loaded: boolean;
	ran: boolean;
	kpis: {
		confident_rate: number;
		unapplied_ratio: number;
		unapplied_da: number;
		matched_da: number;
		total_credits_da: number;
		invoices_touched: number;
		invoices_closed_if_all_approved: number;
		ledger_ok: boolean;
		violations_count: number;
		lineage_batches: number;
		customers_count: number;
		lines_count: number;
		invoices_count: number;
	};
	tables: {
		fact_payment_match: {
			line_id: string;
			row: number;
			date: string;
			amount: number;
			label: string;
			customer_key: string | null;
			customer_name: string | null;
			invoices: string[];
			method: string | null;
			confidence: number | null;
			band: Band;
			status: Status;
			config_version: string;
		}[];
		fact_invoice: {
			invoice_no: string;
			customer_key: string;
			customer_name: string | null;
			residual_before: number;
			committed: number;
			reserved: number;
			reversed: number;
			residual_after: number;
			status: string;
		}[];
		dim_customer: {
			customer_key: string;
			name: string;
			aliases: string[];
			ref: string;
			open_invoices: number;
		}[];
		fact_bank_line: {
			line_id: string;
			row: number;
			date: string;
			amount: number;
			line_type: string;
			label: string;
			label_clean: string;
			cheque_no: string;
		}[];
		meta_lineage: {
			batch: string;
			kind: string;
			source: string;
			file_hash: string;
			profile: string;
			records: number;
			imported_at: string;
			checks: Record<string, unknown>;
		}[];
	};
}

export interface EngineLogs {
	trace: TraceStep[];
	summary: {
		ran_at: string | null;
		run_seconds: number | null;
		config_version: string;
		source: string | null;
		profile: string | null;
		ledger_ok: boolean | null;
		violations: string[];
	};
	audit: AuditRow[];
	ai_jobs: Job[];
}

// ---- Enterprise platform (Rust backend only; the Python reference answers 404) ----
export type Route = 'accept' | 'escalate' | 'human';
export interface GateSource {
	source_id: string;
	connector_kind: string;
	location: string;
	name: string;
	size: number;
	source_class: string;
	confidence: number;
	route: Route;
	decided_by: string;
	contains_pii: boolean;
	target_table: string;
	ingestible: boolean;
	columns: string[];
}
export interface Manifest {
	manifest_id: string;
	host_id: string;
	generated_at: string;
	roots: string[];
	scanned: number;
	seconds: number;
	sources: GateSource[];
	ports: { host: string; service: string; port: number; open: boolean }[];
	signature: string;
}
export interface GateState {
	manifest: Manifest | null;
	live: Record<string, { approved: boolean; records: number; route: Route; source_class: string; decided_by: string }>;
	running: Record<string, string>;
	collection_enabled: boolean;
	ai: { system1: { enabled: boolean; breaker_open: boolean }; system2: { enabled: boolean; breaker_open: boolean; model: string } };
}
export interface CatalogSource {
	source_id: string;
	connector_kind: string;
	location: string;
	source_class: string;
	confidence: number;
	route: Route;
	decided_by: string;
	contains_pii: boolean;
	target_table: string;
	field_map: Record<string, string>;
	approved: boolean;
	records: number;
	detail: { name?: string; columns?: string[]; profile_ready?: boolean };
}
export interface Catalog {
	sources: CatalogSource[];
	counts: Record<string, number>;
}
export interface Concept {
	id: string;
	domain: string;
	scf_account: string;
	canonical_table: string;
	rea: string;
	required: string[];
}
export interface Ontology {
	concepts: Concept[];
	kpis: { id: string; domain: string; formula: string; signal: string }[];
	scf_accounts: { code: string; class: number; label_fr: string; tables: string[] }[];
	references: { topic: string; citation: string }[];
}
export interface Job {
	job_id: string;
	job_type: string;
	status: string;
	validation_ok: boolean;
	error: string;
	attempts: number;
	decided_by: string;
	created_at: string;
	completed_at: string;
}
export interface ReviewQueueSpec {
	queue_name: string;
	columns: string[];
	evidence_card: string[];
	triage_keys: string[];
	bulk_approve_min_confidence: number;
}
export type OptimizationReport =
	| {
			format: 'fully_automatable';
			process_name: string;
			detected_clicks_eliminated_per_run: number;
			estimated_hours_saved_per_month: number;
			bi_tables_touched: string[];
			generated_yaml_pipeline: string;
			dry_run_passed: boolean;
			rollback_strategy: string;
	  }
	| {
			format: 'hitl_optimizable';
			process_name: string;
			current_clicks_per_run: number;
			optimized_clicks_per_run: number;
			estimated_hours_saved_per_month: number;
			why_human_required: string;
			proposed_review_queue: ReviewQueueSpec;
			recommended_confidence_theta: number;
	  };
export interface ReportItem {
	report: {
		report_id: string;
		format: string;
		process_name: string;
		waste_hours_mo: number;
		status: string;
		shadow_until: string;
		pipeline_path: string;
		payload: {
			report: OptimizationReport;
			cluster: { name: string; runs: number; runs_per_month: number; median_duration_s: number; apps: string[]; variant: string[]; exception_rate: number };
			friction: { friction_class: string; consequence_risk: number; confidence: number; decided_by: string };
			validation: string[];
			decided_by: string;
		};
	};
	shadow: { runs: number; compared: number; divergences: number; invariant_violations: number };
	verdict: 'keep_shadowing' | 'eligible_for_live' | 'pause';
}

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

/** Same as `call`, but a 404 (route absent: Python backend) yields `null`. */
async function optional<T>(f: Fetch, path: string, init?: RequestInit): Promise<T | null> {
	try {
		return await call<T>(f, path, init);
	} catch (e) {
		if (e instanceof ApiError && /^(Not Found|Erreur 404)$/.test(e.message)) return null;
		if (e instanceof SyntaxError) return null; // an HTML page instead of JSON: route not served
		throw e;
	}
}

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
	exportUrl: (kind: string, user: string) => `/api/export/${kind}?user=${encodeURIComponent(user)}`,
	proof: (f: Fetch = fetch) => optional<DemoProof>(f, 'demo/proof'),
	vpsProof: (f: Fetch = fetch) => optional<VpsProof>(f, 'vps/proof'),
	biTables: (f: Fetch = fetch) => optional<BiTables>(f, 'bi/tables'),
	engineLogs: (f: Fetch = fetch) => optional<EngineLogs>(f, 'engine/logs'),
	// Enterprise platform (null = this backend does not offer it).
	gate: (f: Fetch = fetch) => optional<GateState>(f, 'gate/manifest'),
	gateScan: (user: string) => call<{ manifest: Manifest; jobs: { job_id: string; job_type: string }[] }>(fetch, 'gate/scan', json({ user })),
	gateApprove: (source_id: string, approved: boolean, user: string) =>
		call<{ approved: boolean; connector_running: boolean }>(fetch, 'gate/approve', json({ source_id, approved, user })),
	catalog: (f: Fetch = fetch) => optional<Catalog>(f, 'catalog'),
	remap: (id: string, source_class: string, user: string) => call<{ source: CatalogSource }>(fetch, `catalog/${id}/remap`, json({ source_class, user })),
	ontology: (f: Fetch = fetch) => optional<Ontology>(f, 'ontology'),
	jobs: (f: Fetch = fetch) => optional<{ jobs: Job[] }>(f, 'jobs'),
	reports: (f: Fetch = fetch) => optional<{ reports: ReportItem[]; events: number }>(f, 'processes/reports'),
	mine: (user: string) => call<{ events: number; findings: unknown[]; jobs: { job_id: string; cluster: string }[] }>(fetch, 'processes/mine', json({ user })),
	evaluateShadow: (user: string) => call<{ results: { report_id: string; compared: number; divergences: number }[] }>(fetch, 'processes/evaluate-shadow', json({ user })),
	activate: (id: string, action: 'shadow' | 'live' | 'pause' | 'reject' | 'accept', user: string) =>
		call<{ report: ReportItem['report'] }>(fetch, `processes/${id}/activate`, json({ action, user })),
	consent: (host_id: string, granted: boolean, user_label: string, user: string) =>
		call<{ host_id: string; consent: boolean }>(fetch, 'telemetry/consent', json({ host_id, granted, user_label, user }))
};
