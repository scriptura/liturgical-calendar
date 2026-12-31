// Intégration de `www/` : le binaire WASM livré dans `www/` et les artefacts
// générés par la Forge dans `artifacts/` forment un ensemble cohérent.
// Aucune dépendance : node:test + exports bruts.
//
//   cargo run --release -p liturgical-calendar-forge --bin kal-forge -- \
//     -t generale -t conferentiarum/galliae -t dioecesana/sancti_stephani \
//     --out artifacts
//   node --test bindings/wasm/tests/www_integration.test.mjs
//
// Prérequis : les artefacts (non versionnés) doivent exister dans `artifacts/`.
// Leur emplacement n'est pas une constante de ce test : il est extrait de
// `ARTIFACTS_ROOT` dans `www/app.js`, pour ne pas diverger silencieusement.
//
// Ce test n'ouvre pas de navigateur et ne sert aucun HTTP : il exerce le WASM
// livré et les fichiers que `app.js` déclare, pas le rendu DOM ni le serveur.
// KAL_WASM désigne un autre binaire (CI : celui qui vient d'être compilé, pour
// détecter un `www/` périmé).

import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const WWW = new URL("../../../www/", import.meta.url);
const APP = readFileSync(new URL("app.js", WWW), "utf8");

// Emplacement canonique des artefacts : lu dans `www/app.js`
// (`const ARTIFACTS_ROOT = `${APP_ROOT}<relatif>`;`), résolu depuis `www/`.
const ROOT_DECL = /^const ARTIFACTS_ROOT = `\$\{APP_ROOT\}([^`$]+)`;$/m.exec(
	APP,
);
assert.ok(
	ROOT_DECL,
	"ARTIFACTS_ROOT introuvable ou de forme inattendue dans www/app.js",
);
const REPO_ROOT = new URL("../../../", import.meta.url);
const ARTIFACTS = new URL(ROOT_DECL[1], REPO_ROOT);
assert.ok(
	existsSync(ARTIFACTS),
	`${ARTIFACTS.pathname} absent : générer les artefacts avec kal-forge (voir bindings/wasm/README.md)`,
);

const readWww = (name) => readFileSync(new URL(name, WWW));
const read = (name) => readFileSync(new URL(name, ARTIFACTS));

const MODULE = await WebAssembly.compile(
	process.env.KAL_WASM
		? readFileSync(process.env.KAL_WASM)
		: readWww("liturgical_calendar_wasm.wasm"),
);

const OK = 0;
const MISMATCH = -22;
const LITS_CHECKSUM = -34;
const LOCALES = ["la", "fr_FR", "en_EN"];
const DECODER = new TextDecoder("utf-8", { fatal: true });

// Calendriers déclarés par `app.js` (noms entre guillemets), sans liste en dur ;
// leur présence effective dans `artifacts/` est vérifiée par les tests.
const DECLARED = [...APP.matchAll(/"([^"/]+\.(?:kald|lits))"/g)].map(
	(m) => m[1],
);
const KALDS = DECLARED.filter((f) => f.endsWith(".kald")).sort();
const PRESENT = readdirSync(ARTIFACTS).filter((f) => /\.(kald|lits)$/.test(f));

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

test("app.js déclare les trois calendriers attendus, produits par la Forge, en v8", () => {
	assert.deepEqual(KALDS, [
		"romanus_conferentiarum_galliae.kald",
		"romanus_dioecesana_sancti_stephani.kald",
		"romanus_generale.kald",
	]);
	for (const name of KALDS) {
		const b = read(name);
		assert.equal(b.subarray(0, 4).toString(), "KALD");
		assert.equal(b.readUInt16LE(4), 8, `${name} : version`);
	}
	for (const name of DECLARED.filter((f) => f.endsWith(".lits"))) {
		const b = read(name);
		assert.equal(b.subarray(0, 4).toString(), "LITS");
		assert.equal(b.readUInt16LE(4), 2, `${name} : version`);
	}
});

test("chaque .kald a un .lits par locale, et app.js les déclare tous", () => {
	for (const kald of KALDS) {
		for (const file of [kald, ...LOCALES.map((l) => litsName(kald, l))]) {
			assert.ok(
				PRESENT.includes(file),
				`fichier absent de artifacts/ : ${file}`,
			);
			assert.ok(DECLARED.includes(file), `app.js ne déclare pas ${file}`);
		}
	}
	// Tout ce qui est déclaré est produit.
	for (const file of DECLARED) {
		assert.ok(PRESENT.includes(file), `déclaré mais non produit : ${file}`);
	}
	// Aucun artefact orphelin d'un calendrier déclaré : `artifacts/` peut
	// contenir d'autres cibles (usage local), jamais une variante non déclarée
	// d'un calendrier que `app.js` charge.
	for (const file of PRESENT) {
		const owner = KALDS.map((k) => k.replace(/\.kald$/, "")).find(
			(stem) => file === `${stem}.kald` || file.startsWith(`${stem}_`),
		);
		if (owner)
			assert.ok(DECLARED.includes(file), `artefact non déclaré : ${file}`);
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
			assert.equal(
				exports.kal_wasm_get_label(2025, DEC_25),
				1,
				`${kald}/${locale}`,
			);
			labels[locale] = label(exports);
			assert.ok(labels[locale].length > 0);
			assert.ok(!labels[locale].includes("\0"));
		}
		// Les trois locales produisent trois libellés : la traduction est réelle.
		assert.equal(
			new Set(Object.values(labels)).size,
			3,
			`${kald} : ${JSON.stringify(labels)}`,
		);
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
