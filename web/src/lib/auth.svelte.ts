// Auth state for AUTH_MODE=standalone|janus. The backend enforces
// everything; this only decides what the UI shows (Settings nav,
// user chip vs Log in). Identity items (profile, API keys,
// sessions) live in Janus and are deep-linked, never duplicated
// here — fleet pattern, see PATTERNS.md. Periodic Lab has no
// personal layer beyond the stored theme preference (Me.theme
// below, applied by the layout), so unlike Bandscope there are
// no canUsePersonal/canEdit helpers: public read for everyone,
// Settings for admin, `edit` grants nothing. A signed-in Janus
// user without the `login` grant gets the no-access state
// (isNoAccess below) instead of silently looking like a
// granted reader.
//
// Central logout: when Travis logs out of Janus, Janus tells
// this backend directly (back-channel logout) and the local
// session row is deleted — but a tab left open still shows the
// signed-in chip until something asks again. So the layout
// re-checks /api/me when the tab regains focus / becomes
// visible (refreshMe below, throttled); the answer comes back
// user:null and the UI drops to anonymous on its own.

export interface Me {
	app_name?: string;
	mode: 'standalone' | 'janus';
	issuer_url: string | null;
	/** Backend verdict: has this viewer been granted Periodic
	 * Lab (the Janus `login` role, or `admin`)? False for
	 * anonymous Janus visitors AND for signed-in users not
	 * granted access yet (the no-access state). */
	has_access?: boolean;
	roles?: string[];
	/** The signed-in Janus user's stored theme preference
	 * (migration 021), applied on login by the layout via
	 * theme.svelte.ts so it follows them across devices. Null
	 * when none is stored, signed out, or standalone (there
	 * localStorage is the store). */
	theme?: 'dark' | 'light' | null;
	user: {
		sub: string;
		username: string;
		display_name: string;
		picture: string | null;
		colour: string;
		roles: string[];
	} | null;
}

export const auth = $state<{ me: Me | null; loaded: boolean }>({ me: null, loaded: false });

let loadPromise: Promise<void> | null = null;
let lastMeCheck = 0;

/** How close together focus/visibility re-checks may fire.
 * Both events usually arrive together when returning to a tab,
 * so this mainly dedupes that pair; it is short enough that
 * logging out of Janus and coming straight back still sees the
 * signed-out state on the next focus. */
export const ME_RECHECK_THROTTLE_MS = 2000;

export function loadMe(): Promise<void> {
	// Cached: layout and pages may both await auth state; one
	// /api/me request serves everyone.
	loadPromise ??= (async () => {
		lastMeCheck = Date.now();
		try {
			const res = await fetch('/api/me');
			auth.me = res.ok ? ((await res.json()) as Me) : null;
		} catch {
			auth.me = null;
		}
		auth.loaded = true;
	})();
	return loadPromise;
}

/** Re-check /api/me after the tab regains focus, so a central
 * Janus logout (which deletes the local session server-side via
 * back-channel logout) is reflected in a tab that stayed open:
 * the chip falls back to Log in, Settings hides, and a Settings
 * page already open drops to its login wall. Throttled and
 * in-flight-deduped; only Janus mode with a signed-in user has
 * anything to lose, so standalone/anonymous tabs never poll.
 * A failed re-check keeps the previous state — a network blip
 * must not look like a logout; a real logout answers 200 with
 * user:null, which is what updates the UI. */
export function refreshMe(): Promise<void> {
	if (!auth.loaded || auth.me?.mode !== 'janus' || !auth.me.user) {
		return Promise.resolve();
	}
	const now = Date.now();
	if (now - lastMeCheck < ME_RECHECK_THROTTLE_MS) return Promise.resolve();
	lastMeCheck = now;
	loadPromise = (async () => {
		try {
			const res = await fetch('/api/me');
			if (res.ok) auth.me = (await res.json()) as Me;
		} catch {
			// Keep the previous state; see above.
		}
		auth.loaded = true;
	})();
	return loadPromise;
}

/** Wait until auth state is known (mode + user, if any). */
export const ensureAuth = loadMe;

export const isJanus = () => auth.me?.mode === 'janus';
export const currentUser = () => auth.me?.user ?? null;
/** Settings visibility: standalone's local user always; Janus
 * mode needs the admin role. Mirrors src/auth.rs classify. */
export const isAdmin = () =>
	auth.me?.mode === 'standalone' || (auth.me?.user?.roles.includes('admin') ?? false);
/** Granted Periodic Lab at all: standalone always; Janus mode
 * needs the `login` grant (`admin` implies it) — mirrors
 * CurrentUser::has_access in src/auth.rs. Prefer the backend's
 * has_access verdict; the role list is only a fallback for an
 * older backend without the field. */
export const hasAccess = () => {
	if (auth.me?.mode === 'standalone') return true;
	if (typeof auth.me?.has_access === 'boolean') return auth.me.has_access;
	return (
		auth.me?.user?.roles.some((r) => r === 'login' || r === 'admin') ?? false
	);
};
/** Signed in through Janus but not granted Periodic Lab yet:
 * show the dedicated no-access state (lib/NoAccess.svelte +
 * layout banner), keep the public reference working, and never
 * fire Settings fetches that would 403. Distinct from
 * anonymous (public read + Log in) and from a granted user
 * missing the admin role (Settings wall). */
export const isNoAccess = () =>
	auth.loaded && isJanus() && !!currentUser() && !hasAccess();

export function csrfToken(): string {
	const match = document.cookie.match(/(?:^|;\s*)periodic_lab_csrf=([^;]*)/);
	return match ? decodeURIComponent(match[1]) : '';
}

/** Header for mutating fetches: double-submit CSRF (the cookie is
 * set at login; standalone has none and needs none). */
export function csrfHeader(): Record<string, string> {
	const token = csrfToken();
	return token ? { 'x-csrf-token': token } : {};
}

export async function logout(): Promise<void> {
	try {
		const res = await fetch('/auth/logout', {
			method: 'POST',
			headers: { 'x-csrf-token': csrfToken() }
		});
		const data = (await res.json().catch(() => ({}))) as { redirect?: string };
		location.href = data.redirect || '/';
	} catch {
		location.href = '/';
	}
}
