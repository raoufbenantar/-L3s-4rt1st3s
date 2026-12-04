// Guided demo state (presenter mode), persisted per browser tab.
class Guide {
	open = $state(false);
	step = $state(0);

	constructor() {
		try {
			const s = JSON.parse(sessionStorage.getItem('matchpay.guide') ?? '{}');
			this.open = !!s.open;
			this.step = Number(s.step) || 0;
		} catch {
			/* storage unavailable */
		}
	}

	save() {
		try {
			sessionStorage.setItem('matchpay.guide', JSON.stringify({ open: this.open, step: this.step }));
		} catch {
			/* ignore */
		}
	}

	start() {
		this.open = true;
		this.step = 0;
		this.save();
	}

	close() {
		this.open = false;
		this.save();
	}

	go(i: number) {
		this.step = i;
		this.save();
	}
}

export const guide = new Guide();
