export interface Element {
	atomic_number: number;
	symbol: string;
	name: string;
	atomic_mass: number | null;
	category: string | null;
	period: number;
	group_num: number | null;
	block: string | null;
	standard_state: string | null;
	electron_configuration: string | null;
	electronegativity: number | null;
	atomic_radius: number | null;
	ionization_energy: number | null;
	electron_affinity: number | null;
	oxidation_states: string | null;
	density: number | null;
	melting_point: number | null;
	boiling_point: number | null;
	year_discovered: string | null;
	cpk_hex: string | null;
	summary: string | null;
	image_url: string | null;
	summary_source: string | null;
	summary_license: string | null;
	image_credit: string | null;
	image_page: string | null;
}
