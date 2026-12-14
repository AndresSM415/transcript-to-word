import { fileURLToPath, URL } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Tauri serves ./dist and drives dev on a fixed port (same setup as radio-bridge's apps).
export default defineConfig({
	plugins: [react(), tailwindcss()],
	resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
	clearScreen: false,
	server: {
		port: 1420,
		strictPort: true,
		// The Rust side is cargo's to rebuild; watching src-tauri/target makes Vite trip on locked files.
		watch: { ignored: ['**/src-tauri/**', '**/research/**'] },
	},
	build: {
		sourcemap: false,
		target: 'chrome105',
	},
});
