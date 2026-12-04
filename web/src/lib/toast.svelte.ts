export type Toast = { id: number; kind: 'ok' | 'error' | 'info'; text: string };

class Toasts {
	items = $state<Toast[]>([]);
	#next = 1;

	push(text: string, kind: Toast['kind'] = 'ok', ms = 3600) {
		const id = this.#next++;
		this.items.push({ id, kind, text });
		setTimeout(() => this.dismiss(id), ms);
	}

	dismiss(id: number) {
		this.items = this.items.filter((t) => t.id !== id);
	}
}

export const toasts = new Toasts();
