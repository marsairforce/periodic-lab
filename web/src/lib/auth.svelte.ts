// Auth state for AUTH_MODE=standalone|janus. The backend enforces
// everything; this only decides what the UI shows (Settings nav,
// user chip vs Log in). Identity items (profile, API keys,
// sessions) live in Janus and are deep-linked, never duplicated
// here — fleet pattern, see PATTERNS.md. Periodic Lab has no
// personal layer, so unlike Bandscope there are no
// canUsePersonal/canEdit helpers: public read for everyone,
// Settings for admin, `edit` grants nothing. A signed-in Janus
// user without the `login` grant gets the no-access state
// (isNoAccess below) instead of silently looking like a
// granted reader.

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

export function loadMe(): Promise<void> {
	// Cached: layout and pages may both await auth state; one
	// /api/me request serves everyone.
	loadPromise ??= (async () => {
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
