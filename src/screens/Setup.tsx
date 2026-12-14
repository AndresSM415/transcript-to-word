import { useEffect, useRef, useState } from 'react';
import { Download, RotateCw } from 'lucide-react';
import { api, errorText, onDownloadProgress, type ModelsStatus } from '@/lib/api';
import { duration, gb } from '@/lib/format';
import { Bar, Button, Card } from '@/components/ui';

/** First run: the models are downloaded once (≈3.9 GB) before anything else can happen. */
export function Setup({ status, onReady }: { status: ModelsStatus; onReady: () => void }) {
	const [done, setDone] = useState(status.have_bytes);
	const [running, setRunning] = useState(false);
	const [error, setError] = useState<string | null>(null);
	const [eta, setEta] = useState<number | null>(null);
	const samples = useRef<Array<[number, number]>>([]);
	const total = status.total_bytes;

	useEffect(() => {
		const un = onDownloadProgress((d) => {
			setDone(d);
			const now = Date.now() / 1000;
			samples.current.push([now, d]);
			samples.current = samples.current.filter(([t]) => now - t < 20);
			const [t0, d0] = samples.current[0];
			if (now - t0 > 3 && d > d0) setEta((total - d) / ((d - d0) / (now - t0)));
		});
		return () => void un.then((f) => f());
	}, [total]);

	async function start() {
		setRunning(true);
		setError(null);
		samples.current = [];
		try {
			await api.downloadModels();
			onReady();
		} catch (e) {
			setError(errorText(e));
		} finally {
			setRunning(false);
		}
	}

	// StrictMode runs effects twice in dev; two downloads into the same .part files must never happen.
	const started = useRef(false);
	useEffect(() => {
		if (started.current) return;
		started.current = true;
		void start();
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, []);

	return (
		<main className="mx-auto flex h-full max-w-xl flex-col justify-center p-8">
			<Card className="space-y-5 p-8">
				<div className="flex items-center gap-3">
					<Download className="size-8 text-brand" />
					<h1 className="text-2xl font-semibold">Preparando el programa</h1>
				</div>
				<p className="text-lg text-muted">
					La primera vez hay que descargar los archivos de inteligencia artificial ({gb(total)}). Se hace una sola
					vez; después el programa funciona en esta computadora.
				</p>
				<Bar value={total ? done / total : 0} />
				<div className="flex justify-between text-base text-muted">
					<span>
						{gb(done)} de {gb(total)}
					</span>
					{running && eta !== null && <span>Faltan unos {duration(eta)}</span>}
				</div>
				{error && (
					<div className="space-y-3 rounded-(--radius-ctl) bg-bad-bg p-4 text-bad">
						<p>{error}</p>
						<Button variant="secondary" onClick={() => void start()}>
							<RotateCw className="size-4" /> Reintentar
						</Button>
					</div>
				)}
				{running && <p className="text-sm text-faint">Puede dejar la computadora sola mientras se descarga.</p>}
			</Card>
		</main>
	);
}
