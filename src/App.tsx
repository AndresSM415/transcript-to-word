import { useCallback, useEffect, useState } from 'react';
import { Settings as Gear } from 'lucide-react';
import { api, errorText, inTauri, type AppInfo, type ModelsStatus, type Settings } from '@/lib/api';
import { screen } from '@/lib/mock';
import { Bar, Button, Card } from '@/components/ui';
import { updateIfAvailable, type UpdateState } from '@/lib/updates';
import { SettingsDialog } from '@/components/SettingsDialog';
import { Main } from '@/screens/Main';
import { Setup } from '@/screens/Setup';

export function App() {
	const [info, setInfo] = useState<AppInfo | null>(null);
	const [status, setStatus] = useState<ModelsStatus | null>(null);
	const [settings, setSettings] = useState<Settings | null>(null);
	const [showSettings, setShowSettings] = useState(!inTauri && screen === 'settings');
	const [fatal, setFatal] = useState<string | null>(null);

	const refresh = useCallback(async () => {
		try {
			const [i, st, s] = await Promise.all([api.appInfo(), api.modelsStatus(), api.getSettings()]);
			setInfo(i);
			setStatus(st);
			setSettings(s);
		} catch (e) {
			setFatal(errorText(e));
		}
	}, []);

	const [updating, setUpdating] = useState<UpdateState | null>(null);

	useEffect(() => {
		void refresh();
		void updateIfAvailable(setUpdating);
	}, [refresh]);

	if (updating)
		return (
			<main className="mx-auto flex h-full max-w-xl flex-col justify-center p-8">
				<Card className="space-y-4 p-8">
					<h1 className="text-2xl font-semibold">Actualizando el programa…</h1>
					<p className="text-lg text-muted">Versión {updating.version}. Se abrirá solo cuando termine.</p>
					<Bar value={updating.total ? updating.done / updating.total : 0} />
				</Card>
			</main>
		);
	if (fatal) return <p className="p-8 text-bad">{fatal}</p>;
	if (!info || !status || !settings) return null;
	if (!status.ready) return <Setup status={status} onReady={() => void refresh()} />;

	return (
		<div className="h-full overflow-y-auto">
			<main className="mx-auto max-w-3xl space-y-6 p-6">
				<header className="flex items-center justify-between">
					<h1 className="text-2xl font-semibold">Transcripción a Word</h1>
					<Button variant="ghost" onClick={() => setShowSettings(true)}>
						<Gear className="size-5" /> Ajustes
					</Button>
				</header>
				<Main recent={settings.recent} onFinished={() => void api.getSettings().then(setSettings)} />
			</main>
			{showSettings && (
				<SettingsDialog info={info} settings={settings} onClose={() => setShowSettings(false)} onSaved={setSettings} />
			)}
		</div>
	);
}
