import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { cn } from '@/lib/format';

type Variant = 'primary' | 'secondary' | 'ghost';

const variants: Record<Variant, string> = {
	primary: 'bg-brand text-white hover:bg-brand-dark disabled:bg-faint',
	secondary: 'bg-panel text-ink border border-edge hover:bg-sub disabled:text-faint',
	ghost: 'text-muted hover:text-ink hover:bg-sub',
};

export function Button({
	variant = 'secondary',
	big = false,
	className,
	children,
	...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; big?: boolean; children: ReactNode }) {
	return (
		<button
			{...rest}
			className={cn(
				'inline-flex items-center justify-center gap-2 rounded-(--radius-ctl) font-medium transition-colors',
				'focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand',
				big ? 'px-6 py-3.5 text-xl' : 'px-4 py-2 text-base',
				variants[variant],
				className,
			)}
		>
			{children}
		</button>
	);
}

export function Card({ className, children }: { className?: string; children: ReactNode }) {
	return <section className={cn('rounded-(--radius-card) bg-panel p-6 shadow-sm', className)}>{children}</section>;
}

export function Bar({ value }: { value: number }) {
	const pct = Math.max(0, Math.min(100, value * 100));
	return (
		<div className="h-3 w-full overflow-hidden rounded-full bg-hair" role="progressbar" aria-valuenow={Math.round(pct)}>
			<div className="h-full rounded-full bg-brand transition-[width] duration-500" style={{ width: `${pct}%` }} />
		</div>
	);
}
