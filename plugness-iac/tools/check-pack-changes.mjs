// Local/CI guard. Optional: node tools/check-pack-changes.mjs --base previous.json
// Baseline shape: {packs:[{name,version,contentSha256}],scenarios:["scenarios/name"]}.
// A trusted previous-release artifact must supply the baseline; never generate it
// from the candidate revision when checking historical immutability.
import { readFileSync, readdirSync, lstatSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const root = fileURLToPath(new URL('../', import.meta.url));
const protectedPacks = new Set(['readonly', 'net-closed', 'shield-basic']);
const requiredScenarios = ['readonly-write-denied', 'net-closed-web-on-rejected', 'shield-basic-secret-blocked'];
const namePattern = /^[a-z0-9][a-z0-9-]{0,63}$/;
const hashPattern = /^[0-9a-f]{64}$/;
function fail(message) { throw new Error(message); }
function validatePacks(packs) {
  if (!Array.isArray(packs)) fail('packs must be an array');
  const index = new Map();
  for (const pack of packs) {
    if (!pack || Object.keys(pack).sort().join(',') !== 'contentSha256,name,version'
      || typeof pack.name !== 'string' || !namePattern.test(pack.name)
      || !Number.isSafeInteger(pack.version) || pack.version < 1
      || typeof pack.contentSha256 !== 'string' || !hashPattern.test(pack.contentSha256)) fail('invalid released pack entry');
    const id = `${pack.name}@${pack.version}`;
    if (index.has(id)) fail(`duplicate released pack ${id}`);
    index.set(id, pack);
  }
  return index;
}
function releasedYaml(text) {
  // Intentionally accepts only the checked-in manifest's small emitted grammar,
  // not arbitrary YAML. Unknown keys, duplicate rows and trailing data fail.
  const lines = text.replace(/^\uFEFF/, '').split(/\r?\n/).filter(line => line.trim() && !/^\s*#/.test(line));
  if (lines.shift() !== 'packs:') fail('expected RELEASED.yaml packs mapping');
  const packs = [];
  while (lines.length) {
    const name = /^  - name: ([a-z0-9][a-z0-9-]{0,63})$/.exec(lines.shift() ?? '');
    const version = /^    version: ([1-9][0-9]*)$/.exec(lines.shift() ?? '');
    const hash = /^    contentSha256: ([0-9a-f]{64})$/.exec(lines.shift() ?? '');
    if (!name || !version || !hash) fail('unexpected RELEASED.yaml layout');
    packs.push({name: name[1], version: Number(version[1]), contentSha256: hash[1]});
  }
  validatePacks(packs);
  if (!packs.length) fail('release inventory is empty');
  return packs;
}
function validateBaseline(base) {
  if (!base || Object.keys(base).sort().join(',') !== 'packs,scenarios' || !Array.isArray(base.scenarios)) fail('invalid baseline shape');
  validatePacks(base.packs);
  const seen = new Set();
  for (const path of base.scenarios) {
    if (typeof path !== 'string' || !/^scenarios\/[a-z0-9][a-z0-9-]*$/.test(path) || seen.has(path)) fail('invalid or duplicated baseline scenario path');
    seen.add(path);
  }
}
function compare(base, currentPacks, currentScenarios) {
  validateBaseline(base);
  const old = validatePacks(base.packs);
  const current = validatePacks(currentPacks);
  for (const [id, pack] of old) {
    if (!current.has(id)) fail(`released pack removed: ${id}`);
    if (current.get(id).contentSha256 !== pack.contentSha256) fail(`released pack changed: ${id}; publish a new version`);
  }
  const oldPaths = new Set(base.scenarios);
  for (const [id, pack] of current) {
    if (!old.has(id) && protectedPacks.has(pack.name)
      && !currentScenarios.some(s => !oldPaths.has(s.path) && s.pack === id)) {
      fail(`new protected pack ${id} requires a new denial scenario path for that version`);
    }
  }
}
function inventory() {
  const packs = releasedYaml(readFileSync(join(root, 'packs/RELEASED.yaml'), 'utf8'));
  const expected = validatePacks(packs);
  const actual = new Set();
  for (const name of readdirSync(join(root, 'packs'), {withFileTypes: true})) {
    if (name.name === 'RELEASED.yaml' && name.isFile()) continue;
    if (!name.isDirectory() || !namePattern.test(name.name)) fail(`unexpected pack inventory entry ${name.name}`);
    for (const version of readdirSync(join(root, 'packs', name.name), {withFileTypes: true})) {
      if (!version.isDirectory() || !/^[1-9][0-9]*$/.test(version.name)) fail(`unexpected version directory ${name.name}/${version.name}`);
      const id = `${name.name}@${version.name}`;
      if (!expected.has(id)) fail(`unreleased pack directory ${id}`);
      const metaPath = join(root, 'packs', name.name, version.name, 'pack.meta.yaml');
      if (!lstatSync(metaPath).isFile()) fail(`PackMeta is not a regular file: ${id}`);
      const meta = readFileSync(metaPath, 'utf8');
      const hashes = [...meta.matchAll(/^contentSha256: ([0-9a-f]{64})\r?$/gm)];
      if (hashes.length !== 1 || hashes[0][1] !== expected.get(id).contentSha256) fail(`release/PackMeta hash mismatch: ${id}`);
      actual.add(id);
    }
  }
  if (actual.size !== expected.size) fail('released pack directory missing');
  const scenarios = [];
  for (const entry of readdirSync(join(root, 'scenarios'), {withFileTypes: true})) {
    if (!entry.isDirectory() || !/^[a-z0-9][a-z0-9-]*$/.test(entry.name)) fail(`unexpected scenario entry ${entry.name}`);
    const path = `scenarios/${entry.name}`;
    const filename = join(root, path, 'expected.json');
    if (!lstatSync(filename).isFile()) fail(`scenario expected.json is not a regular file: ${path}`);
    const data = JSON.parse(readFileSync(filename, 'utf8'));
    if (!data || !expected.has(data.pack) || !data.expected || typeof data.expected !== 'object' || Array.isArray(data.expected) || !Object.keys(data.expected).length) fail(`scenario has no released pack/expected result: ${path}`);
    scenarios.push({path, pack: data.pack});
  }
  for (const name of requiredScenarios) if (!scenarios.some(s => s.path === `scenarios/${name}`)) fail(`required denial scenario missing: ${name}`);
  return {packs, scenarios};
}
function selfTest() {
  const entry = (name, version, hash = 'a') => ({name, version, contentSha256: hash.repeat(64)});
  const base = {packs: [entry('readonly', 1)], scenarios: ['scenarios/old']};
  assert.doesNotThrow(() => compare(base, base.packs, []));
  assert.throws(() => compare(base, [], []), /removed/);
  assert.throws(() => compare(base, [entry('readonly', 1, 'b')], []), /changed/);
  const next = [...base.packs, entry('readonly', 2)];
  assert.throws(() => compare(base, next, []), /new denial/);
  assert.throws(() => compare(base, next, [{path: 'scenarios/old', pack: 'readonly@2'}]), /new denial/);
  assert.throws(() => compare(base, next, [{path: 'scenarios/new', pack: 'readonly@1'}]), /new denial/);
  assert.doesNotThrow(() => compare(base, next, [{path: 'scenarios/new', pack: 'readonly@2'}]));
  assert.doesNotThrow(() => compare(base, [...base.packs, entry('starter', 2)], []));
  for (const name of ['net-closed', 'shield-basic']) assert.throws(() => compare(base, [...base.packs, entry(name, 1)], []), /new denial/);
  assert.throws(() => validatePacks([entry('readonly', 1), entry('readonly', 1)]), /duplicate/);
  assert.throws(() => validateBaseline({...base, scenarios: ['../escape']}), /scenario path/);
  const yaml = `packs:\n  - name: readonly\n    version: 1\n    contentSha256: ${'a'.repeat(64)}\n`;
  assert.deepEqual(releasedYaml(yaml), base.packs);
  assert.throws(() => releasedYaml(`${yaml}unknown: true\n`), /layout/);
  assert.throws(() => releasedYaml(yaml.replace('version: 1', 'version: 9007199254740992')), /invalid/);
  console.log('Pack change guard self-test passed (immutability, missing versions, protected-pack scenario additions, strict baseline/manifest).');
}
const args = process.argv.slice(2);
if (args.length === 1 && args[0] === '--self-test') selfTest();
else {
  if (!(args.length === 0 || (args.length === 2 && args[0] === '--base'))) fail('usage: check-pack-changes.mjs [--base baseline.json | --self-test]');
  const current = inventory();
  if (args.length) {
    compare(JSON.parse(readFileSync(args[1], 'utf8')), current.packs, current.scenarios);
    console.log(`Pack history comparison passed: ${current.packs.length} released versions; protected pack changes have new denial scenarios.`);
  } else console.log(`Pack inventory passed: ${current.packs.length} released versions, ${current.scenarios.length} denial scenarios. Historical baseline comparison NOT RUN (supply --base).`);
  console.log('This guard checks inventory/history, not scenario execution; Cargo build validates actual sealed bytes.');
}
