// Cycle de vie du pont WASM. Aucune dépendance : node:test + exports bruts.
//
//   cargo build-wasm
//   node --test bindings/wasm/tests/lifecycle.test.mjs
//
// KAL_WASM permet de désigner un autre binaire.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";

const WASM_PATH =
	process.env.KAL_WASM ??
	new URL("../../../target/wasm32-unknown-unknown/wasm-release/liturgical_calendar_wasm.wasm", import.meta.url);
const MODULE = await WebAssembly.compile(readFileSync(WASM_PATH));

const OK = 0;
const NOT_READY = -20;
const MISMATCH = -22;
const LITS_TOO_SHORT = -30;
const LITS_MAGIC = -31;
const LITS_CHECKSUM = -34;
const LITS_CONTENT = -35;
const YEAR = 2026;

// ── Fixtures KALD v7 / LITS v2 ───────────────────────────────────────────────

// Une année ; 1er janvier : une principale (ids[0]) et une secondaire (ids[1]).
function makeKald(ids) {
	const poolOffset = 96 + 2 * 4 + 366 * 8;
	const b = Buffer.alloc(poolOffset + 2);
	b.write("KALD", 0);
	b.writeUInt16LE(7, 4); // version
	b.writeUInt16LE(YEAR, 8); // epoch
	b.writeUInt16LE(1, 10); // range
	b.writeUInt32LE(366, 12);
	b.writeUInt32LE(poolOffset, 16);
	b.writeUInt32LE(2, 20); // pool_size
	b.writeUInt32LE(96, 24);
	b.writeUInt32LE(2, 28); // registry_count
	b.write("romanus", 36);
	b.writeBigUInt64LE(0x0007070605040208n, 52); // layout_discriminant
	b.writeUInt16LE(ids[0], 96);
	b.writeUInt16LE(ids[1], 100);
	b.writeUInt16LE(1, 104); // jour 0 : primary_index
	b.writeUInt8(1, 109); // secondary_count
	b.writeUInt16LE(2, poolOffset);
	sha256(b.subarray(0, 64), b.subarray(96)).copy(b, 64);
	return b;
}

function sha256(...parts) {
	const hash = createHash("sha256");
	for (const p of parts) hash.update(p);
	return hash.digest();
}

function makeLits(kald, ids, tag) {
	const strings = ids.flatMap((id) => [`${tag}-label-${id}`, `${tag}-note-${id}`]);
	const pool = Buffer.from(strings.map((s) => `${s}\0`).join(""));
	const offset = (i) => Buffer.byteLength(strings.slice(0, i).map((s) => `${s}\0`).join(""));
	const poolOffset = 88 + ids.length * 14;
	const b = Buffer.alloc(poolOffset + pool.length);
	b.write("LITS", 0);
	b.writeUInt16LE(2, 4);
	b.write("la", 6);
	b.writeUInt32LE(ids.length, 12);
	b.writeUInt32LE(pool.length, 16);
	kald.copy(b, 24, 64, 96); // compat_id
	ids.forEach((id, i) => {
		const e = 88 + i * 14;
		b.writeUInt16LE(id, e);
		b.writeUInt16LE(YEAR, e + 2);
		b.writeUInt16LE(YEAR, e + 4);
		b.writeUInt32LE(offset(2 * i), e + 6);
		b.writeUInt32LE(offset(2 * i + 1), e + 10);
	});
	pool.copy(b, poolOffset);
	sha256(b.subarray(0, 56), b.subarray(88)).copy(b, 56);
	return b;
}

function dataset(ids, tag) {
	const kald = makeKald(ids);
	return { ids, tag, kald, lits: makeLits(kald, ids, tag) };
}

const A = dataset([11, 12], "A");
const B = dataset([21, 22], "B");

const corrupted = (buf, at) => {
	const c = Buffer.from(buf);
	c[at] ^= 0xff;
	return c;
};

// Offset de libellé au milieu d'une chaîne, empreinte recalculée.
function badOffset(lits) {
	const b = Buffer.from(lits);
	b.writeUInt32LE(1, 88 + 6);
	sha256(b.subarray(0, 56), b.subarray(88)).copy(b, 56);
	return b;
}

// ── Pilotage ─────────────────────────────────────────────────────────────────

let x;
beforeEach(async () => {
	x = (await WebAssembly.instantiate(MODULE, {})).exports;
});

function put(kind, buf) {
	const ptr = x[`kal_wasm_alloc_${kind}`](buf.length);
	assert.notEqual(ptr, 0);
	new Uint8Array(x.memory.buffer, ptr, buf.length).set(buf);
}
const commitKald = (buf) => (put("kald", buf), x.kal_wasm_commit_kald());
const commitLits = (buf) => (put("lits", buf), x.kal_wasm_commit_lits());
const TOO_BIG = 16 * 1024 * 1024;

const text = (ptr, len) => Buffer.from(x.memory.buffer, ptr, len).toString();
const label = () => text(x.kal_wasm_label_ptr(), x.kal_wasm_label_len());
const annotation = () => text(x.kal_wasm_annotation_ptr(), x.kal_wasm_annotation_len());
const bytes = (ptr, len) => [...new Uint8Array(x.memory.buffer, ptr, len)];

// Charge un jeu complet et remplit tous les tampons de sortie.
function loadAndRead(d) {
	assert.equal(commitKald(d.kald), OK);
	assert.equal(commitLits(d.lits), OK);
	assert.equal(x.kal_wasm_read_day(YEAR, 0), OK);
	assert.equal(x.kal_wasm_read_secondary(0, 1), OK);
	assert.equal(x.kal_wasm_read_feast(1), OK);
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
	assert.equal(label(), `${d.tag}-label-${d.ids[0]}`);
	assert.equal(annotation(), `${d.tag}-note-${d.ids[0]}`);
}

function assertNoLabel() {
	for (const f of ["label_ptr", "label_len", "annotation_ptr", "annotation_len"]) {
		assert.equal(x[`kal_wasm_${f}`](), 0, f);
	}
}

// Aucune lecture possible, aucun pointeur ni libellé résiduel.
function assertNotReady() {
	assertNoLabel();
	assert.equal(x.kal_wasm_read_day(YEAR, 0), NOT_READY);
	assert.equal(x.kal_wasm_read_feast(1), NOT_READY);
	assert.equal(x.kal_wasm_read_secondary(0, 1), NOT_READY);
	assert.equal(x.kal_wasm_get_label(YEAR, 0), NOT_READY);
	assert.equal(x.kal_wasm_get_label_by_id(A.ids[0], YEAR), NOT_READY);
	assertNoLabel();
}

// Aucune donnée issue de l'ancien .kald dans les tampons de sortie.
function assertKaldOutputsCleared() {
	assert.deepEqual(bytes(x.kal_wasm_entry_ptr(), 8), Array(8).fill(0));
	assert.deepEqual(bytes(x.kal_wasm_feast_ptr(), 4), Array(4).fill(0));
	assert.deepEqual(bytes(x.kal_wasm_secondary_ptr(), 2), [0, 0]);
}

// ── KALD : état entièrement invalidé ─────────────────────────────────────────

const kaldInvalidations = {
	"alloc_kald réussi": () => assert.notEqual(x.kal_wasm_alloc_kald(B.kald.length), 0),
	"alloc_kald en échec": () => assert.equal(x.kal_wasm_alloc_kald(TOO_BIG), 0),
	"commit_kald en échec": () => assert.notEqual(commitKald(corrupted(B.kald, 110)), OK),
};

for (const [name, invalidate] of Object.entries(kaldInvalidations)) {
	test(`${name} : aucune lecture, aucune donnée antérieure`, () => {
		loadAndRead(A);
		invalidate();
		assertNotReady();
		assertKaldOutputsCleared();
		assert.equal(x.kal_wasm_commit_lits(), NOT_READY, "le KALD validé a disparu");
		assertNotReady();
		loadAndRead(B);
	});
}

test("après un échec, commit_kald sans nouvelle allocation ne revalide rien", () => {
	loadAndRead(A);
	assert.equal(x.kal_wasm_alloc_kald(TOO_BIG), 0);
	assert.notEqual(x.kal_wasm_commit_kald(), OK);
	assertNotReady();
});

// ── LITS : au plus le KALD validé ────────────────────────────────────────────

const litsInvalidations = {
	"alloc_lits réussi": () => assert.notEqual(x.kal_wasm_alloc_lits(A.lits.length), 0),
	"alloc_lits en échec": () => assert.equal(x.kal_wasm_alloc_lits(TOO_BIG), 0),
	"commit_lits : .lits corrompu": () => assert.equal(commitLits(corrupted(A.lits, 0)), LITS_MAGIC),
	"commit_lits : contenu invalide": () => assert.equal(commitLits(badOffset(A.lits)), LITS_CONTENT),
	"commit_lits : .lits d'un autre .kald": () => assert.equal(commitLits(B.lits), MISMATCH),
	"commit_lits : .lits tronqué": () => assert.equal(commitLits(A.lits.subarray(0, 8)), LITS_TOO_SHORT),
};

for (const [name, invalidate] of Object.entries(litsInvalidations)) {
	test(`${name} : libellés invalidés, KALD conservé`, () => {
		loadAndRead(A);
		invalidate();
		assertNotReady();
		assert.equal(commitLits(A.lits), OK, "sans nouveau commit_kald");
		assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
		assert.equal(label(), "A-label-11");
	});
}

test("après un alloc_lits en échec, l'ancien .lits n'est pas réutilisable", () => {
	loadAndRead(A);
	assert.equal(x.kal_wasm_alloc_lits(TOO_BIG), 0);
	assert.equal(x.kal_wasm_commit_lits(), LITS_TOO_SHORT);
	assertNotReady();
});

// ── Intégrité et appariement ─────────────────────────────────────────────────

test("tout octet altéré du .lits est refusé", () => {
	assert.equal(commitKald(A.kald), OK);
	for (let at = 0; at < A.lits.length; at++) {
		const rc = commitLits(corrupted(A.lits, at));
		assert.ok(rc <= LITS_TOO_SHORT, `octet ${at} : ${rc}`);
		assertNoLabel();
	}
});

test("un .kald à l'en-tête altéré est refusé sans .lits", () => {
	for (const at of [6, 8, 32, 36]) {
		assert.notEqual(commitKald(corrupted(A.kald, at)), OK, `octet ${at}`);
	}
});

// ── Remplacement et succès ───────────────────────────────────────────────────

test("remplacement du couple : seules les données du nouveau sont lisibles", () => {
	loadAndRead(A);
	assert.equal(commitKald(B.kald), OK);
	assertNotReady();
	assertKaldOutputsCleared();
	assert.equal(x.kal_wasm_commit_lits(), LITS_TOO_SHORT, "le .lits de A est oublié");
	assert.equal(commitLits(A.lits), MISMATCH);
	assert.equal(commitLits(B.lits), OK);
	assert.equal(x.kal_wasm_get_label_by_id(A.ids[0], YEAR), 0);
	assertNoLabel();
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
	assert.equal(label(), "B-label-21");
});

test("remplacement du .lits seul", () => {
	loadAndRead(A);
	assert.equal(commitLits(makeLits(A.kald, A.ids, "A2")), OK);
	assertNoLabel();
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
	assert.equal(label(), "A2-label-11");
});

test("commit_kald réussi sur un état prêt exige un nouveau commit_lits", () => {
	loadAndRead(A);
	assert.equal(x.kal_wasm_commit_kald(), OK);
	assertNotReady();
	assert.equal(x.kal_wasm_commit_lits(), OK);
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
});

test("les deux allocations peuvent précéder les deux commits", () => {
	put("kald", A.kald);
	put("lits", A.lits);
	assert.equal(x.kal_wasm_commit_kald(), OK);
	assert.equal(x.kal_wasm_commit_lits(), OK);
});

test("une recherche sans résultat ne laisse pas le libellé précédent", () => {
	loadAndRead(A);
	assert.equal(x.kal_wasm_get_label(YEAR, 1), 0); // Padding
	assertNoLabel();
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
	assert.equal(x.kal_wasm_get_label_by_id(999, YEAR), 0);
	assertNoLabel();
});

// L'empreinte n'est vérifiée qu'au commit : la modifier ensuite (violation
// volontaire du contrat) ne change rien aux lectures.
test("les lectures ne recalculent pas l'empreinte", () => {
	assert.equal(commitKald(A.kald), OK);
	const ptr = x.kal_wasm_alloc_lits(A.lits.length);
	new Uint8Array(x.memory.buffer, ptr, A.lits.length).set(A.lits);
	assert.equal(x.kal_wasm_commit_lits(), OK);
	new Uint8Array(x.memory.buffer, ptr, A.lits.length)[56] ^= 0xff;
	assert.equal(x.kal_wasm_get_label(YEAR, 0), 1);
	assert.equal(label(), "A-label-11");
	assert.equal(x.kal_wasm_commit_lits(), LITS_CHECKSUM);
	assertNotReady();
});
