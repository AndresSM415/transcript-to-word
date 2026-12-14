#!/usr/bin/env bun
/**
 * Puts the pinned llama.cpp CPU build in src-tauri/binaries/llama/ for this OS: llama-server plus
 * the libraries it loads, nothing else. Tauri bundles that folder as the `llama/` resource.
 *
 *   bun scripts/fetch-llama.ts
 */
import { existsSync, mkdirSync, readdirSync, rmSync, copyFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';

const BUILD = 'b13263';
const isWin = process.platform === 'win32';
const asset = isWin ? `llama-${BUILD}-bin-win-cpu-x64.zip` : `llama-${BUILD}-bin-ubuntu-x64.tar.gz`;
const url = `https://github.com/ggml-org/llama.cpp/releases/download/${BUILD}/${asset}`;

const root = join(import.meta.dir, '..');
const dest = join(root, 'src-tauri', 'binaries', 'llama');
const exe = isWin ? 'llama-server.exe' : 'llama-server';

if (existsSync(join(dest, exe)) && existsSync(join(dest, '.build')) && (await Bun.file(join(dest, '.build')).text()) === BUILD) {
	console.log(`llama.cpp ${BUILD} already in ${dest}`);
	process.exit(0);
}

const work = join(tmpdir(), `t2w-llama-${BUILD}-${process.pid}`);
mkdirSync(work, { recursive: true });
const archive = join(work, asset);
console.log(`downloading ${url}`);
const res = await fetch(url);
if (!res.ok) throw new Error(`download failed: ${res.status}`);
await Bun.write(archive, res);

// Windows 10+ ships bsdtar, which also reads .zip.
const tar = Bun.spawnSync(['tar', '-xf', archive, '-C', work], { stdout: 'inherit', stderr: 'inherit' });
if (tar.exitCode !== 0) throw new Error('could not extract the archive');

function find(dir: string, name: string): string | null {
	for (const e of readdirSync(dir)) {
		const p = join(dir, e);
		if (statSync(p).isDirectory()) {
			const hit = find(p, name);
			if (hit) return hit;
		} else if (e === name) return dir;
	}
	return null;
}
const src = find(work, exe);
if (!src) throw new Error(`${exe} not found in ${asset}`);

rmSync(dest, { recursive: true, force: true });
mkdirSync(dest, { recursive: true });
const keep = (f: string) => f === exe || (isWin ? f.toLowerCase().endsWith('.dll') : /\.so(\.\d+)*$/.test(f));
let n = 0;
for (const f of readdirSync(src)) {
	if (keep(f)) {
		copyFileSync(join(src, f), join(dest, f));
		n++;
	}
}
await Bun.write(join(dest, '.build'), BUILD);
rmSync(work, { recursive: true, force: true });
console.log(`llama.cpp ${BUILD}: ${n} files -> ${dest}`);
