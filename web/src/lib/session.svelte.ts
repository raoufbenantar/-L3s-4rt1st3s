// Demo-only role switch (no custom auth, per hackathon rules). The role is recorded on every decision.
import { createContext } from 'svelte';

export type Role = { id: string; label: string; title: string };
export const ROLES: Role[] = [
	{ id: 'comptable', label: 'Comptable', title: 'Valide les rapprochements' },
	{ id: 'daf', label: 'DAF', title: 'Suit les montants non affectés' }
];

export class Session {
	role = $state<Role>(ROLES[0]);

	constructor() {
		try {
			const saved = localStorage.getItem('matchpay.role');
			const r = ROLES.find((x) => x.id === saved);
			if (r) this.role = r;
		} catch {
			/* storage unavailable */
		}
	}

	setRole(id: string) {
		const r = ROLES.find((x) => x.id === id);
		if (!r) return;
		this.role = r;
		try {
			localStorage.setItem('matchpay.role', id);
		} catch {
			/* ignore */
		}
	}
}

export const [getSession, setSession] = createContext<Session>();
