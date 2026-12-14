// Browser-only stand-in for the Tauri backend, used to look at the screens without the desktop app:
//   bun run dev, then open http://localhost:1420/?screen=setup|idle|running|done|error|settings
// Never active inside Tauri (see api.ts).
import type { AppInfo, Done, ModelsStatus, Progress, Settings } from './api';

export const screen = new URLSearchParams(location.search).get('screen') ?? 'idle';

const never = <T>() => new Promise<T>(() => {});
const day = 24 * 3600;
const now = Math.floor(Date.now() / 1000);

const done: Done = {
	title: 'Lucas 8:40-44.  Cuando la fe es puesta a prueba  - Parte 1',
	path: 'C:\\Users\\Mamá\\Documents\\Transcripciones\\Lucas 840-44.docx',
	paragraphs: 99,
	seconds: 812,
};

export const mockApi = {
	appInfo: async (): Promise<AppInfo> => ({
		version: '0.1.0',
		logical_cpus: 8,
		default_output_dir: 'C:\\Users\\Mamá\\Documents\\Transcripciones',
	}),
	modelsStatus: async (): Promise<ModelsStatus> =>
		screen === 'setup'
			? { ready: false, have_bytes: 1.62e9, total_bytes: 3.862e9 }
			: { ready: true, have_bytes: 3.862e9, total_bytes: 3.862e9 },
	downloadModels: () => never<void>(),
	cancelDownload: async () => {},
	startJob: (): Promise<Done> =>
		screen === 'error' ? Promise.reject('Este video no tiene subtítulos, así que no se puede sacar el texto.') : never(),
	cancelJob: async () => {},
	getSettings: async (): Promise<Settings> => ({
		threads: null,
		output_dir: null,
		recent: [
			{ title: done.title, path: done.path, url: '', created: now - day },
			{ title: 'Juan 3:16 - El amor de Dios', path: 'b.docx', url: '', created: now - 6 * day },
			{ title: 'Salmo 23: El Señor es mi pastor', path: 'c.docx', url: '', created: now - 13 * day },
		],
	}),
	saveSettings: async (s: Settings) => s,
	openDocument: async () => {},
	showInFolder: async () => {},
};

export function mockDownloadProgress(cb: (done: number, total: number) => void) {
	const id = setInterval(() => cb(1.62e9 + Math.random() * 1e6, 3.862e9), 400);
	return Promise.resolve(() => clearInterval(id));
}

export function mockJobProgress(cb: (p: Progress) => void) {
	const id = setTimeout(() => cb({ stage: 'parrafos', done: 205, total: 482 }), 50);
	return Promise.resolve(() => clearTimeout(id));
}

/** For ?screen=running|done|error: what Main shows first. */
export const mockDone = done;
