import { useEffect, useRef, useState } from 'react';
import { Check, Clipboard, FileText, FolderOpen, Loader2, X } from 'lucide-react';
import { api, errorText, inTauri, onJobProgress, type Done, type Progress, type Recent } from '@/lib/api';
import { mockDone, screen } from '@/lib/mock';
import { cn, date, duration } from '@/lib/format';
import { Bar, Button, Card } from '@/components/ui';

type Phase =
	| { kind: 'idle' }
	| { kind: 'running'; progress: Progress; startedAt: number }
	| { kind: 'done'; result: Done }
	| { kind: 'error'; message: string };

const STEPS: Array<{ stage: Progress['stage'][]; label: string }> = [
	{ stage: ['texto'], label: 'Descargando el texto del video' },
	{ stage: ['puntuacion'], label: 'Poniendo puntos, comas y mayúsculas' },
	{ stage: ['preparando', 'parrafos'], label: 'Ordenando en párrafos' },
	{ stage: ['guardando'], label: 'Guardando el documento de Word' },
];

function stepIndex(p: Progress): number {
	return STEPS.findIndex((s) => s.stage.includes(p.stage));
}

/** Overall 0..1. Paragraphing is ~90% of the time, so it gets most of the bar. */
function overall(p: Progress): number {
	switch (p.stage) {
		case 'texto':
			return 0.01;
		case 'puntuacion':
			return 0.02 + 0.04 * (p.done / Math.max(1, p.total));
		case 'preparando':
			return 0.07;
		case 'parrafos':
			return 0.08 + 0.9 * (p.done / Math.max(1, p.total));
		case 'guardando':
			return 0.99;
	}
}

/** Idle in the app; in browser mock mode, whatever ?screen= asks for. */
function initialPhase(): Phase {
	if (inTauri) return { kind: 'idle' };
	if (screen === 'running')
		return { kind: 'running', progress: { stage: 'parrafos', done: 205, total: 482 }, startedAt: Date.now() - 372_000 };
	if (screen === 'done') return { kind: 'done', result: mockDone };
	if (screen === 'error')
		return { kind: 'error', message: 'Este video no tiene subtítulos, así que no se puede sacar el texto.' };
	return { kind: 'idle' };
}

export function Main({ recent, onFinished }: { recent: Recent[]; onFinished: () => void }) {
	const [url, setUrl] = useState('');
	const [phase, setPhase] = useState<Phase>(initialPhase);
	const [now, setNow] = useState(Date.now());
	const parStart = useRef<{ t: number; done: number } | null>(null);
	const [eta, setEta] = useState<number | null>(null);

	useEffect(() => {
		const un = onJobProgress((p) => {
			setPhase((ph) => (ph.kind === 'running' ? { ...ph, progress: p } : ph));
			if (p.stage === 'parrafos') {
				const t = Date.now() / 1000;
				if (!parStart.current || p.done === 0) parStart.current = { t, done: p.done };
				const s = parStart.current;
				if (p.done > s.done && t - s.t > 5) setEta(((p.total - p.done) * (t - s.t)) / (p.done - s.done));
			}
		});
		return () => void un.then((f) => f());
	}, []);

	useEffect(() => {
		if (phase.kind !== 'running') return;
		const id = setInterval(() => setNow(Date.now()), 1000);
		return () => clearInterval(id);
	}, [phase.kind]);

	async function paste() {
		try {
			const text = await navigator.clipboard.readText();
			if (text) setUrl(text.trim());
		} catch {
			/* clipboard not allowed: she can still use Ctrl+V */
		}
	}

	async function start() {
		const link = url.trim();
		if (!link) return;
		parStart.current = null;
		setEta(null);
		setPhase({ kind: 'running', progress: { stage: 'texto' }, startedAt: Date.now() });
		try {
			const result = await api.startJob(link);
			setPhase({ kind: 'done', result });
			setUrl('');
			onFinished();
			void api.openDocument(result.path);
		} catch (e) {
			setPhase({ kind: 'error', message: errorText(e) });
		}
	}

	const running = phase.kind === 'running';

	return (
		<div className="space-y-6">
			<Card className="space-y-4">
				<label htmlFor="url" className="block text-xl font-semibold">
					Pegue aquí el enlace del video de YouTube
				</label>
				<div className="flex gap-3">
					<input
						id="url"
						value={url}
						onChange={(e) => setUrl(e.target.value)}
						onKeyDown={(e) => e.key === 'Enter' && !running && void start()}
						disabled={running}
						placeholder="https://www.youtube.com/watch?v=…"
						className="min-w-0 flex-1 rounded-(--radius-ctl) border border-edge bg-panel px-4 py-3 text-lg outline-none focus:border-brand disabled:bg-sub"
						autoFocus
						spellCheck={false}
					/>
					<Button onClick={() => void paste()} disabled={running} title="Pegar">
						<Clipboard className="size-5" /> Pegar
					</Button>
				</div>
				<Button variant="primary" big className="w-full" onClick={() => void start()} disabled={running || !url.trim()}>
					{running ? <Loader2 className="size-6 animate-spin" /> : <FileText className="size-6" />}
					{running ? 'Trabajando…' : 'Crear documento'}
				</Button>
			</Card>

			{phase.kind === 'running' && (
				<Card className="space-y-4">
					<Bar value={overall(phase.progress)} />
					<ol className="space-y-2">
						{STEPS.map((s, i) => {
							const cur = stepIndex(phase.progress);
							const state = i < cur ? 'done' : i === cur ? 'now' : 'later';
							return (
								<li key={s.label} className={cn('flex items-center gap-3 text-lg', state === 'later' && 'text-faint')}>
									{state === 'done' && <Check className="size-5 text-ok" />}
									{state === 'now' && <Loader2 className="size-5 animate-spin text-brand" />}
									{state === 'later' && <span className="inline-block size-5" />}
									<span className={cn(state === 'now' && 'font-semibold')}>{s.label}</span>
									{state === 'now' && phase.progress.stage === 'parrafos' && (
										<span className="text-muted">
											{Math.round((100 * phase.progress.done) / Math.max(1, phase.progress.total))}%
										</span>
									)}
								</li>
							);
						})}
					</ol>
					<div className="flex items-center justify-between text-base text-muted">
						<span>
							Lleva {duration((now - phase.startedAt) / 1000)}
							{eta !== null && ` · faltan unos ${duration(eta)}`}
						</span>
						<Button variant="ghost" onClick={() => void api.cancelJob()}>
							<X className="size-4" /> Cancelar
						</Button>
					</div>
					<p className="text-sm text-faint">Puede dejar la computadora sola; el documento se abrirá al terminar.</p>
				</Card>
			)}

			{phase.kind === 'done' && (
				<Card className="space-y-4 border-l-4 border-ok">
					<p className="text-xl font-semibold text-ok">¡Listo! El documento está guardado.</p>
					<p className="text-lg">{phase.result.title}</p>
					<div className="flex flex-wrap gap-3">
						<Button variant="primary" onClick={() => void api.openDocument(phase.result.path)}>
							<FileText className="size-5" /> Abrir documento
						</Button>
						<Button onClick={() => void api.showInFolder(phase.result.path)}>
							<FolderOpen className="size-5" /> Mostrar en la carpeta
						</Button>
					</div>
				</Card>
			)}

			{phase.kind === 'error' && (
				<Card className="space-y-2 border-l-4 border-bad">
					<p className="text-xl font-semibold text-bad">No se pudo crear el documento</p>
					<p className="text-lg">{phase.message}</p>
				</Card>
			)}

			{recent.length > 0 && (
				<Card>
					<h2 className="mb-3 text-lg font-semibold text-muted">Documentos recientes</h2>
					<ul className="divide-y divide-hair">
						{recent.map((r) => (
							<li key={r.path}>
								<button
									onClick={() => void api.openDocument(r.path).catch((e) => setPhase({ kind: 'error', message: errorText(e) }))}
									className="flex w-full items-center gap-3 rounded-(--radius-ctl) px-2 py-3 text-left hover:bg-sub"
								>
									<FileText className="size-5 shrink-0 text-brand" />
									<span className="min-w-0 flex-1 truncate text-base">{r.title}</span>
									<span className="shrink-0 text-sm text-faint">{date(r.created)}</span>
								</button>
							</li>
						))}
					</ul>
				</Card>
			)}
		</div>
	);
}
