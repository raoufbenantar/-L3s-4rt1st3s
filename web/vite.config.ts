import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// MatchPay runs on the customer's own machine: the API (FastAPI, port 8000) serves this SPA from web/build.
// In development, Vite proxies /api to the local API.
export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			adapter: adapter({ fallback: '200.html' })
		})
	],
	server: {
		proxy: { '/api': 'http://127.0.0.1:8000' }
	}
});
