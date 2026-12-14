import { check } from '@tauri-apps/plugin-updater';
import { relaunch } from '@tauri-apps/plugin-process';
import { inTauri } from './api';

export type UpdateState = { version: string; done: number; total: number | null };

/**
 * Looks for a newer signed release on GitHub and, if there is one, installs it and restarts.
 * Called once at startup, before any job can run. Offline or any failure → keep going silently.
 */
export async function updateIfAvailable(onState: (s: UpdateState) => void): Promise<void> {
	if (!inTauri) return;
	let update;
	try {
		update = await check({ timeout: 15_000 });
	} catch {
		return;
	}
	if (!update) return;
	const state: UpdateState = { version: update.version, done: 0, total: null };
	onState({ ...state });
	try {
		await update.downloadAndInstall((e) => {
			if (e.event === 'Started') state.total = e.data.contentLength ?? null;
			if (e.event === 'Progress') state.done += e.data.chunkLength;
			onState({ ...state });
		});
		await relaunch();
	} catch {
		/* a failed update must never block the app */
	}
}
