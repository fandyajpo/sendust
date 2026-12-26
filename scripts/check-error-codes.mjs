#!/usr/bin/env node
/**
 * Error-code producibility guard.
 *
 * `check-docs.mjs` proves the structure and `check-doc-claims.mjs` proves a
 * guide names only catalogued codes. This proves the catalogue itself is real:
 *
 * - every code in `docs/architecture/error-model.md` §3.1 is constructed by a
 *   non-test path in the core, the adapter, or the facade, or its row marks it
 *   deprecated;
 * - every code the core defines in `error_codes!` is catalogued, so the table
 *   and the enum cannot drift apart in the other direction either.
 *
 * This is the check that would have caught the audit's unproducible codes
 * (M-10, M-11) as a CI failure instead of an audit finding.
 *
 * Usage: node scripts/check-error-codes.mjs
 */

import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)));
const posix = (path) => relative(ROOT, path).split(sep).join("/");
const failures = [];
const fail = (message) => failures.push(message);

/** Every `| `CODE` | ... |` row of error-model.md section 3.1. */
function catalog() {
  const model = readFileSync(join(ROOT, "docs/architecture/error-model.md"), "utf8");
  const section = /^### 3\.1 Stable codes$([\s\S]*?)^### /m.exec(model)?.[1] ?? "";
  if (section === "") {
    fail("docs/architecture/error-model.md: section 3.1 (Stable codes) was not found");
    return [];
  }

  const rows = [];
  for (const line of section.split("\n")) {
    const match = /^\| `([A-Z][A-Z0-9_]+)` \|/.exec(line);
    if (match) {
      rows.push({ code: match[1], deprecated: /deprecated/i.test(line) });
    }
  }
  if (rows.length === 0) {
    fail("docs/architecture/error-model.md: section 3.1 lists no codes");
  }
  return rows;
}

/** Variant name -> code string, read from the core's `error_codes!` table. */
function coreCodes() {
  const source = readFileSync(join(ROOT, "crates/sendust-core/src/errors/mod.rs"), "utf8");
  const block = /error_codes! \{([\s\S]*?)\n\}/.exec(source)?.[1] ?? "";
  const variants = new Map();
  for (const match of block.matchAll(/([A-Z][A-Za-z0-9]*)\s*=>\s*\(\s*"([A-Z0-9_]+)"/g)) {
    variants.set(match[1], match[2]);
  }
  if (variants.size === 0) {
    fail("crates/sendust-core/src/errors/mod.rs: no error_codes! entries were read");
  }
  return variants;
}

/** Non-test Rust sources: `crates/` minus test and example targets. */
function rustSources() {
  const files = [];
  const walk = (directory) => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== "tests" && entry.name !== "examples") walk(path);
      } else if (entry.name.endsWith(".rs")) {
        files.push(path);
      }
    }
  };
  walk(join(ROOT, "crates"));
  return files;
}

/**
 * Codes a non-test Rust path constructs.
 *
 * `errors/mod.rs` defines the enum and its own tests, so it is skipped. A
 * source file's trailing `#[cfg(test)]` modules are cut off, so a code only
 * asserted in a test does not count as produced.
 */
function producedInRust(variants) {
  const produced = new Set();
  for (const file of rustSources()) {
    if (posix(file) === "crates/sendust-core/src/errors/mod.rs") continue;
    let text = readFileSync(file, "utf8");
    const testModule = /^\s*#\[cfg\(test\)\]/m.exec(text);
    if (testModule) text = text.slice(0, testModule.index);

    for (const match of text.matchAll(/ErrorCode::([A-Z][A-Za-z0-9]*)/g)) {
      const code = variants.get(match[1]);
      if (code === undefined) {
        fail(`${posix(file)}: ErrorCode::${match[1]} is not defined in error_codes!`);
      } else {
        produced.add(code);
      }
    }
  }
  return produced;
}

/** Codes the facade raises itself, as a string literal in `ts/src`. */
function producedInFacade(codes) {
  const produced = new Set();
  const files = [];
  const walk = (directory) => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith(".ts")) files.push(path);
    }
  };
  walk(join(ROOT, "ts/src"));

  for (const file of files) {
    const text = readFileSync(file, "utf8");
    for (const code of codes) {
      if (text.includes(`"${code}"`) || text.includes(`'${code}'`)) {
        produced.add(code);
      }
    }
  }
  return produced;
}

const rows = catalog();
const variants = coreCodes();
const catalogued = new Set();

for (const row of rows) {
  if (catalogued.has(row.code)) {
    fail(`docs/architecture/error-model.md: \`${row.code}\` is listed twice in section 3.1`);
  }
  catalogued.add(row.code);
}

for (const [variant, code] of variants) {
  if (!catalogued.has(code)) {
    fail(
      `crates/sendust-core/src/errors/mod.rs: ErrorCode::${variant} (${code}) is not in the error-model catalogue`,
    );
  }
}

const produced = new Set([
  ...producedInRust(variants),
  ...producedInFacade([...catalogued]),
]);

const deprecated = [];
for (const row of rows) {
  if (produced.has(row.code)) continue;
  if (row.deprecated) {
    deprecated.push(row.code);
    continue;
  }
  fail(
    `docs/architecture/error-model.md: \`${row.code}\` has no non-test path that constructs it and its row is not marked deprecated`,
  );
}

if (failures.length > 0) {
  for (const message of failures) {
    console.error(`FAIL: ${message}`);
  }
  process.exit(1);
}
console.log(
  `PASS: ${rows.length} catalogued error codes, ${rows.length - deprecated.length} produced by a path${
    deprecated.length > 0 ? `, ${deprecated.length} marked deprecated (${deprecated.join(", ")})` : ""
  }`,
);
