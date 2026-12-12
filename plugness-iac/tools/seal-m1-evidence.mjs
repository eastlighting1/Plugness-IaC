// Record the source inputs behind local M1 verification, excluding build outputs.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../../', import.meta.url));
const files = [];
function add(path) {
  files.push({path: relative(root, path).replaceAll('\\', '/'), sha256: createHash('sha256').update(readFileSync(path)).digest('hex')});
}
function scan(path) {
  for (const entry of readdirSync(path, {withFileTypes: true})) {
    if (entry.isSymbolicLink()) throw Error(`Unexpected source link: ${entry.name}`);
    const child = join(path, entry.name);
    if (entry.isDirectory()) scan(child); else add(child);
  }
}
for (const directory of ['crates', 'packs', 'presets', 'scenarios', 'corpus', 'ci', 'vendor', 'conformance', 'tests', 'tools']) scan(join(root, 'plugness-iac', directory));
for (const file of ['Cargo.toml', 'Cargo.lock']) add(join(root, 'plugness-iac', file));
for (const directory of ['plugness-ir', 'plugness-types', 'plugness-platform', 'plugness-core']) {
  scan(join(root, 'crates', directory, 'src'));
  add(join(root, 'crates', directory, 'Cargo.toml'));
}
for (const file of ['Cargo.toml', 'Cargo.lock']) add(join(root, 'plugness', file));
scan(join(root, 'spec'));
add(join(root, 'docs/history/WBS.md'));
add(join(root, 'docs/design/SRS-Annexes/D1-yaml-frontend-specification.md'));
files.sort((a,b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
const report = {scope: 'M1 frontend source, fixtures, tools and consumed local core sources; execution results are separate evidence', files};
writeFileSync(join(root, 'plugness-iac/evidence/m1-source-manifest.json'), JSON.stringify(report, null, 2) + '\n');
console.log(`${files.length} source inputs sealed with SHA-256`);
