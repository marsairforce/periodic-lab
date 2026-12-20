/** Shared reactive theme so canvas/SVG renderers can redraw when the user toggles it.
 *
 * Persistence, two layers (fleet theme harmonization):
 * - localStorage always: app.html reads it before first paint,
 *   so there is no flash of the wrong theme, and in standalone
 *   mode (or signed out) it is the only store.
 * - Server, when signed in through Janus: the toggle PUTs to
 *   /api/me/theme and /api/me reports the stored choice on
 *   login (applyServerTheme, called from the layout), so the
 *   theme follows the user across devices. The server value
 *   also lands in localStorage as the cache for the next paint.
 */
import { auth, csrfHeader, loadMe } from './auth.svelte.ts';

export type Theme = 'dark' | 'light';

export const theme = $state<{ value: Theme }>({ value: 'dark' });

function applyTheme(value: Theme) {
	theme.value = value;
	document.documentElement.dataset.theme = value;
	localStorage.setItem('theme', value);
}

export function initTheme() {
	const painted = document.documentElement.dataset.theme;
	theme.value = painted === 'light' ? 'light' : 'dark';
}

/** Apply the theme /api/me reported for the signed-in Janus
 * user. Once per page load: login is a full redirect, so the
 * first /api/me answer is the login moment; later focus
 * re-checks (refreshMe) must not fight a toggle made since.
 * Null/absent means no stored preference — keep whatever
 * localStorage already painted. */
let serverThemeSeen = false;
let toggledBeforeServerTheme = false;
export function applyServerTheme(value: unknown) {
	if (serverThemeSeen) return;
	serverThemeSeen = true;
	// Toggled before /api/me answered: that choice is already
	// being PUT (see toggleTheme), so it wins over the stored
	// value this load started with.
	if (toggledBeforeServerTheme) return;
	if (value === 'dark' || value === 'light') applyTheme(value);
}

export function toggleTheme() {
	const next: Theme = theme.value === 'dark' ? 'light' : 'dark';
	if (!serverThemeSeen) toggledBeforeServerTheme = true;
	applyTheme(next);
	persistTheme(next);
}

/** Store the choice server-side — but only in Janus mode with
 * a signed-in user. Standalone and anonymous visitors keep
 * localStorage only and never PUT. If /api/me has not answered
 * yet, wait for it rather than guessing the mode; a failed
 * PUT is silent (localStorage already holds the choice, and
 * the next successful toggle re-syncs the server). */
function persistTheme(value: Theme) {
	const put = () => {
		if (auth.me?.mode === 'janus' && auth.me.user) {
			void fetch('/api/me/theme', {
				method: 'PUT',
				headers: { 'content-type': 'application/json', ...csrfHeader() },
				body: JSON.stringify({ theme: value })
			}).catch(() => {});
		}
	};
	if (auth.loaded) put();
	else void loadMe().then(put);
}
