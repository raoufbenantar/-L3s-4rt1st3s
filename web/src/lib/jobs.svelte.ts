// Live status of asynchronous System 2 jobs over Server-Sent Events (/api/jobs/stream).
// The stream exists only on the Rust backend; elsewhere `connected` simply stays false.
export type JobEvent = { job_id: string; job_type: string; status: string; error?: string; at: number };

class JobStream {
	events = $state<JobEvent[]>([]);
	connected = $state(false);
	#source: EventSource | null = null;
	#listeners = 0;

	/** Subscribe; returns the unsubscribe function (use it as an $effect cleanup). */
	subscribe(onEvent?: (e: JobEvent) => void): () => void {
		this.#listeners++;
		if (!this.#source && typeof EventSource !== 'undefined') {
			const src = new EventSource('/api/jobs/stream');
			src.onopen = () => (this.connected = true);
			src.onerror = () => (this.connected = false);
			src.addEventListener('job', (msg) => {
				try {
					const e = { ...JSON.parse((msg as MessageEvent).data), at: Date.now() } as JobEvent;
					this.events = [e, ...this.events].slice(0, 30);
				} catch {
					/* ignore malformed */
				}
			});
			this.#source = src;
		}
		const handler = (msg: Event) => {
			try {
				onEvent?.(JSON.parse((msg as MessageEvent).data));
			} catch {
				/* ignore */
			}
		};
		this.#source?.addEventListener('job', handler);
		return () => {
			this.#source?.removeEventListener('job', handler);
			if (--this.#listeners === 0) {
				this.#source?.close();
				this.#source = null;
				this.connected = false;
			}
		};
	}
}

export const jobStream = new JobStream();
