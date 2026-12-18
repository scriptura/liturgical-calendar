// Intégration de `www/` : le binaire WASM et les artefacts livrés forment un
// ensemble cohérent. Aucune dépendance : node:test + exports bruts.
//
//   node --test bindings/wasm/tests/www_integration.test.mjs
//
// Ce test n'ouvre pas de navigateur : il exerce le WASM livré et les fichiers
// que `app.js` charge, pas le rendu DOM. KAL_WASM désigne un autre binaire
// (CI : celui qui vient d'être compilé, pour détecter un `www/` périmé).
import { readFileSync, readdirSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";

const WWW = new URL("../../../www/", import.meta.url);
const read = (name) => readFileSync(new URL(name, WWW));

const MODULE = await WebAssembly.compile(
	process.env.KAL_WASM
		? readFileSync(process.env.KAL_WASM)
		: read("liturgical_calendar_wasm.wasm"),
);

const OK = 0;
const MISMATCH = -22;
const LITS_CHECKSUM = -34;
const LOCALES = ["la", "fr_FR", "en_EN"];
const DECODER = new TextDecoder("utf-8", { fatal: true });

// Calendriers livrés : chaque `.kald` du dossier, sans liste en dur.
const KALDS = readdirSync(WWW)
	.filter((f) => f.endsWith(".kald"))
	.sort();

function instance() {
	const { exports } = new WebAssembly.Instance(MODULE, {});
	return exports;
}

function put(exports, alloc, bytes) {
	const ptr = exports[alloc](bytes.length);
	assert.notEqual(ptr, 0, `${alloc} refusé (${bytes.length} octets)`);
	new Uint8Array(exports.memory.buffer, ptr, bytes.length).set(bytes);
}

/** Charge un couple ; retourne les codes des deux commits. */
function load(kaldName, litsBytes) {
	const exports = instance();
	put(exports, "kal_wasm_alloc_kald", read(kaldName));
	const kald = exports.kal_wasm_commit_kald();
	if (kald !== OK) return { exports, kald };
	put(exports, "kal_wasm_alloc_lits", litsBytes);
	return { exports, kald, lits: exports.kal_wasm_commit_lits() };
}

function label(exports) {
	return DECODER.decode(
		new Uint8Array(
			exports.memory.buffer,
			exports.kal_wasm_label_ptr(),
			exports.kal_wasm_label_len(),
		),
	);
}

const litsName = (kald, locale) => kald.replace(/\.kald$/, `_${locale}.lits`);

test("www/ contient les trois calendriers attendus, en v7", () => {
	assert.deepEqual(KALDS, [
		"romanus_conferentiarum_galliae.kald",
		"romanus_dioecesana_sancti_stephani.kald",
		"romanus_generale.kald",
	]);
	for (const name of KALDS) {
		const b = read(name);
		assert.equal(b.subarray(0, 4).toString(), "KALD");
		assert.equal(b.readUInt16LE(4), 7, `${name} : version`);
	}
	for (const name of readdirSync(WWW).filter((f) => f.endsWith(".lits"))) {
		const b = read(name);
		assert.equal(b.subarray(0, 4).toString(), "LITS");
		assert.equal(b.readUInt16LE(4), 2, `${name} : version`);
	}
});

test("chaque .kald a un .lits par locale, et app.js les déclare tous", () => {
	const app = readFileSync(new URL("app.js", WWW), "utf8");
	const files = readdirSync(WWW).filter((f) => /\.(kald|lits)$/.test(f));
	for (const kald of KALDS) {
		for (const file of [kald, ...LOCALES.map((l) => litsName(kald, l))]) {
			assert.ok(files.includes(file), `fichier absent : ${file}`);
			assert.ok(app.includes(`"${file}"`), `app.js ne déclare pas ${file}`);
		}
	}
	// Aucun artefact orphelin : tout ce qui est livré est déclaré.
	for (const file of files) {
		assert.ok(app.includes(`"${file}"`), `artefact non déclaré : ${file}`);
	}
});

test("chaque couple KALD/LITS livré est accepté", () => {
	for (const kald of KALDS) {
		for (const locale of LOCALES) {
			const r = load(kald, read(litsName(kald, locale)));
			assert.equal(r.kald, OK, `${kald} : commit_kald`);
			assert.equal(r.lits, OK, `${litsName(kald, locale)} : commit_lits`);
		}
	}
});

test("un .lits d'un autre calendrier est refusé comme couple étranger", () => {
	for (const kald of KALDS) {
		for (const other of KALDS.filter((k) => k !== kald)) {
			const r = load(kald, read(litsName(other, "la")));
			assert.equal(r.lits, MISMATCH, `${kald} + ${litsName(other, "la")}`);
		}
	}
});

test("une corruption est un code d'erreur, distinct d'une absence", () => {
	const kald = "romanus_generale.kald";
	const lits = Buffer.from(read(litsName(kald, "la")));
	lits[lits.length - 2] ^= 0x01;
	assert.equal(load(kald, lits).lits, LITS_CHECKSUM);

	const { exports, lits: rc } = load(kald, read(litsName(kald, "la")));
	assert.equal(rc, OK);
	// Identifiant inconnu : absence (0), jamais une erreur.
	assert.equal(exports.kal_wasm_get_label_by_id(0xfffe, 2025), 0);
	// Année hors de toute entrée : absence également.
	assert.equal(exports.kal_wasm_get_label_by_id(1, 1), 0);
});

test("lectures : Noël 2025 et traductions, pour chaque calendrier", () => {
	const DEC_25 = 335 + 24; // layout 366 slots, comme app.js
	for (const kald of KALDS) {
		const labels = {};
		for (const locale of LOCALES) {
			const { exports, lits } = load(kald, read(litsName(kald, locale)));
			assert.equal(lits, OK);
			assert.equal(exports.kal_wasm_read_day(2025, DEC_25), OK);
			assert.equal(exports.kal_wasm_get_label(2025, DEC_25), 1, `${kald}/${locale}`);
			labels[locale] = label(exports);
			assert.ok(labels[locale].length > 0);
			assert.ok(!labels[locale].includes("\0"));
		}
		// Les trois locales produisent trois libellés : la traduction est réelle.
		assert.equal(new Set(Object.values(labels)).size, 3, `${kald} : ${JSON.stringify(labels)}`);
	}
});

test("les calendriers diffèrent là où la composition diffère", () => {
	// Saint Étienne : sa fête propre doit apparaître dans le diocésain seulement.
	const day = (kald) => {
		const { exports } = load(kald, read(litsName(kald, "la")));
		const out = [];
		for (let doy = 0; doy < 366; doy++) {
			exports.kal_wasm_read_day(2025, doy);
			if (exports.kal_wasm_get_label(2025, doy) === 1) out.push(label(exports));
		}
		return out;
	};
	const general = day("romanus_generale.kald");
	const diocesan = day("romanus_dioecesana_sancti_stephani.kald");
	assert.ok(general.length > 200 && diocesan.length > 200);
	assert.notDeepEqual(general, diocesan);
});
