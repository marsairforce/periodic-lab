// Auth state for AUTH_MODE=standalone|janus. The backend enforces
// everything; this only decides what the UI shows (Settings nav,
// user chip vs Log in). Identity items (profile, API keys,
// sessions) live in Janus and are deep-linked, never duplicated
// here — fleet pattern, see PATTERNS.md. Periodic Lab has no
// personal layer, so unlike Bandscope there are no
// canUsePersonal/canEdit helpers: public read for everyone,
// Settings for admin, `edit` grants nothing.

export interface Me {
	mode: 'standalone' | 'janus';
	issuer_url: string | null;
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
