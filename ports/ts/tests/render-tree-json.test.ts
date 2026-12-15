import { expect, test } from "bun:test";
import { readdir, readFile } from "node:fs/promises";
import { resolve } from "node:path";

import { decodeRenderTreeJson } from "../src/tree";
import { canonicalTreeJsonBytes } from "./render-tree-json-encoder";

const repoRoot = resolve(import.meta.dir, "..", "..", "..");
const treeRoot = resolve(repoRoot, "vectors", "tree");
const treeFiles = (await readdir(treeRoot)).filter((file) => file.endsWith(".json")).sort();

test("render-tree corpus is non-empty", () => {
  expect(treeFiles.length).toBeGreaterThan(0);
});

test("wild corpus carries version 2 trees beside version 1", () => {
  // A later wild generation names its trees <id>__v<version>__<mood>.json.
  // Requiring them by name means a lost file fails here instead of
  // silently dropping out of the per-file decoding tests below.
  for (const mood of ["neutral", "working", "happy", "waiting", "blocked", "sad", "sleepy"]) {
    expect(treeFiles).toContain(`wild-port-0022__v2__${mood}.json`);
    expect(treeFiles).toContain(`wild-port-0005__${mood}.json`);
  }
});

test("wild corpus carries version 5 Blocked trees for every reference genome", () => {
  // Version 5 draws only the Blocked mood differently from version 4, so its
  // trees are the twelve reference genomes in Blocked.
  const references = [
    "0005", "0031", "0009", "0022", "0077", "0043", "0016", "0021", "0000", "0001", "0002", "0007",
  ];
  for (const id of references) {
    expect(treeFiles).toContain(`wild-port-${id}__v5__blocked.json`);
  }
  expect(treeFiles.filter((file) => file.includes("__v5__"))).toHaveLength(references.length);
});

function assertBytesEqual(name: string, actual: Uint8Array, expected: Uint8Array): void {
  const commonLength = Math.min(actual.length, expected.length);
  let offset = 0;
  while (offset < commonLength && actual[offset] === expected[offset]) offset += 1;
  if (offset === actual.length && offset === expected.length) return;
  throw new Error(
    `${name}: canonical JSON differs at byte ${offset} (actual ${actual.length} bytes, expected ${expected.length})`,
  );
}

for (const file of treeFiles) {
  test(`decodes and preserves ${file}`, async () => {
    const bytes = new Uint8Array(await readFile(resolve(treeRoot, file)));
    const actual = canonicalTreeJsonBytes(decodeRenderTreeJson(bytes));

    // Byte equality proves the decoder preserved every emitted field; it does
    // not establish that the fixture's source geometry is itself correct.
    assertBytesEqual(file, actual, bytes);
  });
}

test("rejects malformed render-tree JSON instead of defaulting fields", () => {
  const primitive =
    '{"clip":null,"effects":[],"label":"x","opacity":null,"paint":{"kind":"none"},"role":null,"shape":{"cx":0,"cy":0,"kind":"circle","r":1},"stroke":null,"transform":null}';
  const invalidDocuments = [
    '{"canvas":1,"masks":[],"primitives":[]}',
    '{"background":null,"canvas":1,"extra":0,"masks":[],"primitives":[]}',
    '{"background":null,"canvas":1.0,"masks":[],"primitives":[]}',
    '{"background":null,"canvas":4294967296,"masks":[],"primitives":[]}',
    `{"background":null,"canvas":1,"masks":[],"primitives":[${primitive.replace('"kind":"none"', '"kind":"unknown"')}]}`,
    `{"background":null,"canvas":1,"masks":[],"primitives":[${primitive.replace('"r":1', '"r":9223372036854775808')}]}`,
  ];

  for (const document of invalidDocuments) {
    expect(() => decodeRenderTreeJson(document)).toThrow();
  }
});

const roleDocument =
  '{"background":null,"canvas":1,"masks":[],"primitives":[{"clip":null,"effects":[],"label":"diagnostic","opacity":null,"paint":{"kind":"none"},"role":"ground_shadow","shape":{"cx":0,"cy":0,"kind":"circle","r":1},"stroke":null,"transform":null}]}';

test("role decoder rejects unknown values", () => {
  expect(() => decodeRenderTreeJson(roleDocument.replace('"ground_shadow"', '"unknown_role"'))).toThrow();
});

test("role decoder preserves known and null values and requires presence", () => {
  expect(decodeRenderTreeJson(roleDocument).primitives[0]!.role).toBe("ground_shadow");
  expect(decodeRenderTreeJson(roleDocument.replace('"ground_shadow"', "null")).primitives[0]!.role).toBeNull();
  expect(() => decodeRenderTreeJson(roleDocument.replace(',"role":"ground_shadow"', ""))).toThrow();
});
