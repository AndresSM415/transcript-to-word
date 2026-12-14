import { useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { FolderOpen, X } from 'lucide-react';
import { api, errorText, type AppInfo, type Settings } from '@/lib/api';
import { Button } from '@/components/ui';

export function SettingsDialog({
	info,
	settings,
	onClose,
	onSaved,
}: {
	info: AppInfo;
	settings: Settings;
	onClose: () => void;
	onSaved: (s: Settings) => void;
}) {
	const [auto, setAuto] = useState(settings.threads === null);
	const [threads, setThreads] = useState(settings.threads ?? info.logical_cpus);
	const [dir, setDir] = useState(settings.output_dir ?? '');
	const [error, setError] = useState<string | null>(null);

	async function pickFolder() {
		const picked = await open({ directory: true, defaultPath: dir || info.default_output_dir });
		if (typeof picked === 'string') setDir(picked);
	}

	async function save() {
		try {
			const saved = await api.saveSettings({ ...settings, threads: auto ? null : threads, output_dir: dir || null });
			onSaved(saved);
			onClose();
		} catch (e) {
			setError(errorText(e));
		}
	}

	return (
		<div className="fixed inset-0 z-10 flex items-center justify-center bg-ink/30 p-6" onClick={onClose}>
			<div
				role="dialog"
				aria-labelledby="ajustes"
				className="w-full max-w-lg space-y-6 rounded-(--radius-card) bg-panel p-6 shadow-xl"
				onClick={(e) => e.stopPropagation()}
			>
				<div className="flex items-center justify-between">
					<h2 id="ajustes" className="text-2xl font-semibold">
						Ajustes
					</h2>
					<Button variant="ghost" onClick={onClose} aria-label="Cerrar">
						<X className="size-5" />
					</Button>
				</div>

				<section className="space-y-3">
					<h3 className="text-lg font-semibold">Velocidad</h3>
					<label className="flex items-center gap-3 text-base">
						<input type="checkbox" className="size-5" checked={auto} onChange={(e) => setAuto(e.target.checked)} />
						Automática (usa toda la computadora; es lo más rápido)
					</label>
					{!auto && (
						<div className="space-y-1">
							<input
								type="range"
								min={1}
								max={info.logical_cpus}
								value={threads}
								onChange={(e) => setThreads(Number(e.target.value))}
								className="w-full"
							/>
							<p className="text-sm text-muted">
								Usar {threads} de {info.logical_cpus} núcleos. Menos núcleos deja la computadora más libre, pero tarda más.
							</p>
						</div>
					)}
				</section>

				<section className="space-y-3">
					<h3 className="text-lg font-semibold">Dónde guardar los documentos</h3>
					<div className="flex gap-2">
						<input
							readOnly
							value={dir || info.default_output_dir}
							className="min-w-0 flex-1 rounded-(--radius-ctl) border border-edge bg-sub px-3 py-2 text-sm"
						/>
						<Button onClick={() => void pickFolder()}>
							<FolderOpen className="size-4" /> Cambiar
						</Button>
					</div>
					{dir && (
						<button className="text-sm text-brand hover:underline" onClick={() => setDir('')}>
							Volver a la carpeta de siempre
						</button>
					)}
				</section>

				{error && <p className="rounded-(--radius-ctl) bg-bad-bg p-3 text-bad">{error}</p>}

				<div className="flex items-center justify-between border-t border-hair pt-4">
					<span className="text-sm text-faint">Versión {info.version}</span>
					<div className="flex gap-2">
						<Button onClick={onClose}>Cancelar</Button>
						<Button variant="primary" onClick={() => void save()}>
							Guardar
						</Button>
					</div>
				</div>
			</div>
		</div>
	);
}
