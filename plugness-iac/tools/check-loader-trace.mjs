import {readFileSync,readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const testRoot=join(root,'../crates/iac-loader/tests');
const sources=[...readdirSync(testRoot).filter(p=>p.endsWith('.rs')).map(p=>join(testRoot,p)),join(root,'../crates/iac-loader/src/secure_tests.rs')];
const tests=new Set();
for(const file of sources) for(const match of readFileSync(file,'utf8').matchAll(/#\[test\]\s*fn\s+(\w+)\s*\(/g)) {
  if(tests.has(match[1])) throw new Error(`Duplicate test ${match[1]}`);
  tests.add(match[1]);
}
const rows=new Map();
for(const row of readFileSync(join(root,'tests/LOADER-TRACE.yaml'),'utf8').split(/\r?\n/)) {
  if(!row.trim()||row.startsWith('#')) continue;
  const match=/^(YF-LDR-\d{2}): (.+)$/.exec(row);
  if(!match||rows.has(match[1])) throw new Error(`Invalid trace row ${row}`);
  rows.set(match[1],match[2].split(','));
}
for(let i=1;i<=19;i++) {
  const id=`YF-LDR-${String(i).padStart(2,'0')}`;
  if(!rows.has(id)) throw new Error(`Unmapped ${id}`);
  for(const name of rows.get(id)) if(!tests.has(name)||!name.startsWith('yf_ldr_')) throw new Error(`Missing ${id}: ${name}`);
}
if(rows.size!==19) throw new Error('Unexpected loader requirement');
console.log('19 loader requirements linked; Linux-only link graph tests and later integration gates remain separately reported.');
