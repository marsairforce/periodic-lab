/** Approximate visible color for a wavelength in nm (Bruton), returned as an rgb() string. */
export function wavelengthToRgb(w: number): string {
	let r = 0, g = 0, b = 0;
	if (w >= 380 && w < 440) { r = -(w - 440) / 60; b = 1; }
	else if (w < 490) { g = (w - 440) / 50; b = 1; }
	else if (w < 510) { g = 1; b = -(w - 510) / 20; }
	else if (w < 580) { r = (w - 510) / 70; g = 1; }
	else if (w < 645) { r = 1; g = -(w - 645) / 65; }
	else if (w <= 780) { r = 1; }
	// dim toward the edges of vision
	const f = w < 420 ? 0.3 + (0.7 * (w - 380)) / 40 : w > 645 ? 0.3 + (0.7 * (780 - w)) / 135 : 1;
	const c = (v: number) => Math.round(255 * Math.pow(Math.max(0, v) * f, 0.8));
	return `rgb(${c(r)},${c(g)},${c(b)})`;
}

/** Relative brightness 0.15..1 on a log scale across the element's own intensity range. */
export function brightness(intensity: number, min: number, max: number): number {
	if (max <= min) return 1;
	const t = (Math.log10(intensity) - Math.log10(min)) / (Math.log10(max) - Math.log10(min));
	return 0.15 + 0.85 * Math.min(1, Math.max(0, t));
}
