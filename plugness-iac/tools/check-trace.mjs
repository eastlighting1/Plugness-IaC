// Strict minimal mapping reader; this syntax slice does not certify other YF areas.
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
const root = fileURLToPath(new URL('../', import.meta.url));
const text=readFileSync(join(root,'tests/TRACE.yaml'),'utf8');
const files=readdirSync(join(root,'../crates/iac-syntax/tests')).filter(name=>name.endsWith('.rs'));
const tests=new Set();
for(const file of files) {
  const source=readFileSync(join(root,'../crates/iac-syntax/tests',file),'utf8');
  for(const match of source.matchAll(/#\[test\]\s*(?:#\[[^\]]+\]\s*)*fn\s+(\w+)\s*\(/g)) {
    if(tests.has(match[1]))throw new Error(`Duplicate test name ${match[1]}`);
    tests.add(match[1]);
  }
}
const mapped=new Map();
for(const line of text.split(/\r?\n/)) {
  if(!line.trim()||line.trim().startsWith('#'))continue;
  const match=/^(YF-SYN-\d{2}): (.+)$/.exec(line);
  if(!match||mapped.has(match[1]))throw new Error(`Invalid/duplicate trace row ${line}`);
  mapped.set(match[1],match[2]);
}
for(let index=1;index<=17;index++) {
  const id=`YF-SYN-${String(index).padStart(2,'0')}`;
  const names=mapped.get(id);
  if(!names)throw new Error(`Unmapped ${id}`);
  for(const name of names.split(',')) {
    if(!name.startsWith(`yf_syn_${String(index).padStart(2,'0')}_`)||!tests.has(name))throw new Error(`Missing/wrong test ${id}: ${name}`);
  }
}
if(mapped.size!==17)throw new Error('Unexpected syntax requirement');
console.log(`${mapped.size} syntax requirements linked to existing tests. Scalar-helper coverage does not certify C3 field routing or scenario-to-IR integration.`);
