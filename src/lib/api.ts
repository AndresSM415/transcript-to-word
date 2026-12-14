import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type ModelsStatus = { ready: boolean; have_bytes: number; total_bytes: number };

export type AppInfo = { version: string; logical_cpus: number; default_output_dir: string };

export type Recent = { title: string; path: string; url: string; created: number };

export type Settings = { threads: number | null; output_dir: string | null; recent: Recent[] };

export type Done = { title: string; path: string; paragraphs: number; seconds: number };

export type Progress =
	| { stage: 'texto' }
	| { stage: 'puntuacion'; done: number; total: number }
	| { stage: 'preparando' }
	| { stage: 'parrafos'; done: number; total: number }
	| { stage: 'guardando' };

import { mockApi, mockDownloadProgress, mockJobProgress } from './mock';

/** False when the page runs in a plain browser (mock mode, for looking at screens). */
export const inTauri = '__TAURI_INTERNALS__' in window;

const tauriApi = {
	appInfo: () => invoke<AppInfo>('app_info'),
	modelsStatus: () => invoke<ModelsStatus>('models_status'),
	downloadModels: () => invoke<void>('download_models'),
	cancelDownload: () => invoke<void>('cancel_download'),
	startJob: (url: string) => invoke<Done>('start_job', { url }),
	cancelJob: () => invoke<void>('cancel_job'),
	getSettings: () => invoke<Settings>('get_settings'),
	saveSettings: (settings: Settings) => invoke<Settings>('save_settings', { settings }),
	openDocument: (path: string) => invoke<void>('open_document', { path }),
	showInFolder: (path: string) => invoke<void>('show_in_folder', { path }),
};

export const api: typeof tauriApi = inTauri ? tauriApi : mockApi;

export function onDownloadProgress(cb: (done: number, total: number) => void): Promise<UnlistenFn> {
	if (!inTauri) return mockDownloadProgress(cb);
	return listen<[number, number]>('download://progress', (e) => cb(e.payload[0], e.payload[1]));
}

export function onJobProgress(cb: (p: Progress) => void): Promise<UnlistenFn> {
	if (!inTauri) return mockJobProgress(cb);
	return listen<Progress>('job://progress', (e) => cb(e.payload));
}

/** Tauri rejects with the Rust error string. */
export function errorText(e: unknown): string {
	if (typeof e === 'string') return e;
	if (e instanceof Error) return e.message;
	return 'Ocurrió un error inesperado.';
}
