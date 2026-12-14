#!/usr/bin/env bun
/**
 * Publish a version: bump → tag → build on win11-dev → sign here → GitHub Release with latest.json.
 * The installed apps check releases/latest/download/latest.json at startup and update themselves.
 *
 *   bun scripts/release.ts 0.1.1 "Qué cambió (en español, lo ve nadie más que el changelog)"
 *
 * Needs: clean, pushed `main`; ssh win11-dev (repo cloned at ~\source\repos\transcript-to-word); `gh` logged in;
 * ~/.tauri/transcript-to-word.key + .password (the private key never leaves this machine).
 */
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const HOST = process.env.T2W_BUILD_HOST ?? 'win11-dev';
const REPO = 'AndresSM415/transcript-to-word';
const KEY = join(homedir(), '.tauri', 'transcript-to-word.key');
const PASSWORD = join(homedir(), '.tauri', 'transcript-to-word.password');

const root = join(import.meta.dir, '..');
const [version, notes = ''] = process.argv.slice(2);
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
	console.error('usage: bun scripts/release.ts <x.y.z> [notes]');
	process.exit(1);
}
const tag = `v${version}`;

function run(cmd: string[], opts: { cwd?: string; quiet?: boolean } = {}): string {
	if (!opts.quiet) console.log(`$ ${cmd.join(' ')}`);
	const p = Bun.spawnSync(cmd, { cwd: opts.cwd ?? root, stdout: 'pipe', stderr: 'pipe' });
	const out = p.stdout.toString();
	if (p.exitCode !== 0) {
		console.error(out, p.stderr.toString());
		throw new Error(`failed: ${cmd.join(' ')}`);
	}
	return out.trim();
}

// 1. clean, pushed main
if (run(['git', 'branch', '--show-current'], { quiet: true }) !== 'main') throw new Error('release from main');
if (run(['git', 'status', '--porcelain'], { quiet: true })) throw new Error('working tree not clean');
run(['git', 'fetch', '-q', 'origin']);
if (run(['git', 'rev-parse', 'HEAD'], { quiet: true }) !== run(['git', 'rev-parse', 'origin/main'], { quiet: true }))
	throw new Error('main is not pushed / not up to date');

// 2. bump the three version fields, commit, tag, push
const bump = (file: string, re: RegExp, to: string) => {
	const p = join(root, file);
	const s = readFileSync(p, 'utf8');
	if (!re.test(s)) throw new Error(`no version in ${file}`);
	writeFileSync(p, s.replace(re, to));
};
bump('package.json', /"version": "[^"]+"/, `"version": "${version}"`);
bump('src-tauri/tauri.conf.json', /"version": "[^"]+"/, `"version": "${version}"`);
bump('src-tauri/Cargo.toml', /^version = "[^"]+"/m, `version = "${version}"`);
run(['cargo', 'update', '-q', '--workspace', '--manifest-path', 'src-tauri/Cargo.toml']);
// the first release ships the version already in the files: nothing to commit then
if (run(['git', 'status', '--porcelain'], { quiet: true })) run(['git', 'commit', '-qam', `Release ${tag}`]);
run(['git', 'tag', tag]);
run(['git', 'push', '-q', 'origin', 'main', tag]);

// 3. build on the Windows host
// ASCII name: easier to download, link and scp than "Transcripción a Word_…"
const setupName = `TranscripcionAWord_${version}_x64-setup.exe`;
run(['scp', '-q', '-o', 'BatchMode=yes', join(root, 'scripts', 'build-windows.ps1'), `${HOST}:t2w-build-windows.ps1`]);
console.log(
	run([
		'ssh', '-o', 'BatchMode=yes', HOST,
		`powershell -NoProfile -ExecutionPolicy Bypass -File t2w-build-windows.ps1 -Tag ${tag} -Version ${version}`,
	]),
);

// 4. fetch + sign locally
const dist = join(root, 'dist-release', version);
mkdirSync(dist, { recursive: true });
const local = join(dist, setupName);
run(['scp', '-q', '-o', 'BatchMode=yes', `${HOST}:AppData/Local/Temp/${setupName}`, local]);
const env = {
	...process.env,
	TAURI_SIGNING_PRIVATE_KEY: readFileSync(KEY, 'utf8'),
	TAURI_SIGNING_PRIVATE_KEY_PASSWORD: readFileSync(PASSWORD, 'utf8').trim(),
};
const sign = Bun.spawnSync(['bun', 'x', 'tauri', 'signer', 'sign', local], { cwd: root, env, stdout: 'pipe', stderr: 'pipe' });
if (sign.exitCode !== 0) throw new Error(`signing failed: ${sign.stderr.toString()}`);
const signature = readFileSync(`${local}.sig`, 'utf8').trim();

// 5. latest.json + GitHub Release
const latest = {
	version,
	notes,
	pub_date: new Date().toISOString(),
	platforms: {
		'windows-x86_64': {
			signature,
			url: `https://github.com/${REPO}/releases/download/${tag}/${setupName}`,
		},
	},
};
const latestPath = join(dist, 'latest.json');
writeFileSync(latestPath, JSON.stringify(latest, null, 2));
run([
	'gh', 'release', 'create', tag, local, `${local}.sig`, latestPath,
	'-R', REPO, '--title', `Transcripción a Word ${version}`,
	'--notes', notes || `Versión ${version}`,
]);
console.log(`\n${tag} published: https://github.com/${REPO}/releases/tag/${tag}`);
