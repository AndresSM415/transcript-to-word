export function gb(bytes: number): string {
	return `${(bytes / 1e9).toFixed(1).replace('.', ',')} GB`;
}

/** "3 min", "1 h 05 min", "menos de 1 min" */
export function duration(seconds: number): string {
	if (!Number.isFinite(seconds) || seconds < 0) return '';
	if (seconds < 60) return 'menos de 1 min';
	const m = Math.round(seconds / 60);
	if (m < 60) return `${m} min`;
	return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

export function date(unixSeconds: number): string {
	return new Date(unixSeconds * 1000).toLocaleDateString('es-MX', {
		day: 'numeric',
		month: 'long',
		year: 'numeric',
	});
}

export function cn(...parts: Array<string | false | null | undefined>): string {
	return parts.filter(Boolean).join(' ');
}
