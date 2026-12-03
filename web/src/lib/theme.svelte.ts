/** Shared reactive theme so canvas/SVG renderers can redraw when the user toggles it. */
export const theme = $state<{ value: 'dark' | 'light' }>({ value: 'dark' });

export function initTheme() {
	theme.value = (document.documentElement.dataset.theme as 'dark' | 'light') || 'dark';
}

export function toggleTheme() {
	theme.value = theme.value === 'dark' ? 'light' : 'dark';
	document.documentElement.dataset.theme = theme.value;
	localStorage.setItem('theme', theme.value);
}
