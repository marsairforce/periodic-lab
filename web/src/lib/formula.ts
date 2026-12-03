/** Unique element symbols in a formula, in order of appearance: "Sr2CaCu2(BiO4)2" -> Sr, Ca, Cu, Bi, O. */
export function elementsIn(formula: string): string[] {
	return [...new Set(formula.match(/[A-Z][a-z]?/g) ?? [])];
}
