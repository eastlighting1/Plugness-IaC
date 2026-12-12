import {readFileSync,readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const tests=new Set();
function scan(directory) {
  for(const entry of readdirSync(directory,{withFileTypes:true})) {
    const path=join(directory,entry.name);
    if(entry.isDirectory()) scan(path);
    else if(path.endsWith('.rs')) for(const match of readFileSync(path,'utf8').matchAll(/#\[test\]\s*fn\s+(\w+)\s*\(/g)) {
      if(tests.has(match[1])) throw new Error(`Duplicate test ${match[1]}`);
      tests.add(match[1]);
    }
  }
}
scan(join(root,'../crates/iac-rules/src'));scan(join(root,'../crates/iac-rules/tests'));
const rows=new Map();
for(const row of readFileSync(join(root,'tests/RULES-TRACE.yaml'),'utf8').split(/\r?\n/)) {
  if(!row.trim()||row.startsWith('#')) continue;
  const match=/^(YF-RUL-\d{2}): (.+)$/.exec(row);
  if(!match||rows.has(match[1])) throw new Error(`Invalid trace row ${row}`);
  rows.set(match[1],match[2].split(','));
}
for(let i=1;i<=18;i++) {
  const id=`YF-RUL-${String(i).padStart(2,'0')}`;
  if(!rows.has(id)) throw new Error(`Unmapped ${id}`);
  for(const name of rows.get(id)) if(!tests.has(name)||!name.startsWith('yf_rul_')) throw new Error(`Missing ${id}: ${name}`);
}
if(rows.size!==18) throw new Error('Unexpected rule requirement');
console.log('18 rule requirements linked to compiler tests; runtime activation and FEP wire acceptance remain separately gated.');



