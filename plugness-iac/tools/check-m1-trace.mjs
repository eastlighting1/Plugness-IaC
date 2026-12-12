import {readFileSync,readdirSync,existsSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const tests=new Set();
function scan(dir){for(const entry of readdirSync(dir,{withFileTypes:true})){const p=join(dir,entry.name);if(entry.isDirectory())scan(p);else if(p.endsWith('.rs'))for(const m of readFileSync(p,'utf8').matchAll(/#\[test\]\s*(?:#\[[^\]]+\]\s*)*fn\s+(\w+)\s*\(/g))tests.add(m[1]);}}
for(const crate of ['iac-syntax','iac-loader','iac-model','iac-packs','iac-merge','iac-rules','iac-tools','iac-diagnostics','iac-protocol'])scan(join(root,'../crates',crate));
let deferred=0;
for(const [file,family,count] of [['DGN-TRACE.yaml','DGN',10],['FEP-TRACE.yaml','FEP',14]]){
 const rows=new Map();for(const line of readFileSync(join(root,'tests',file),'utf8').split(/\r?\n/)){if(!line.trim()||line.startsWith('#'))continue;const m=/^(YF-\w+-\d{2}): (.+)$/.exec(line);if(!m||rows.has(m[1]))throw Error(`Invalid trace ${line}`);rows.set(m[1],m[2]);}
 for(let n=1;n<=count;n++){const id=`YF-${family}-${String(n).padStart(2,'0')}`;const value=rows.get(id);if(!value)throw Error(`Missing ${id}`);for(const item of value.split(',')){if(item.startsWith('deferred:')){deferred++;continue;}if(item.startsWith('check:')){if(!existsSync(join(root,item.slice(6))))throw Error(`Missing ${item}`);}else if(!tests.has(item))throw Error(`Missing test ${id}: ${item}`);}}
 if(rows.size!==count)throw Error(`Unexpected ${file} requirement count`);
}
console.log(`24 DGN/FEP scoped links verified; ${deferred} explicitly deferred checks are not acceptance passes.`);
const required=new Set();
for(const line of readFileSync(join(root,'../docs/design/SRS-Annexes/D1-yaml-frontend-specification.md'),'utf8').split(/\r?\n/)){const m=/^\| (YF-[A-Z]+-\d{2}) \|/.exec(line);if(m){const cells=line.split('|');if(/\bM1\b/.test(cells.at(-2)))required.add(m[1]);}}
const master=new Map();let pending=[];
for(const line of readFileSync(join(root,'tests/M1-TRACE.yaml'),'utf8').split(/\r?\n/)){if(!line.trim()||line.startsWith('#'))continue;const m=/^(YF-[A-Z]+-\d{2}): (.+)$/.exec(line);if(!m||master.has(m[1]))throw Error(`Invalid master row ${line}`);master.set(m[1],m[2]);for(const item of m[2].split(',')){if(item.startsWith('deferred:'))pending.push(`${m[1]} ${item.slice(9)}`);else if(item.startsWith('check:')){if(!existsSync(join(root,item.slice(6))))throw Error(`Missing ${item}`);}else if(!tests.has(item))throw Error(`Missing master test ${m[1]} ${item}`);}}
for(const id of required)if(!master.has(id))throw Error(`Unmapped M1 requirement ${id}`);
for(const id of master.keys())if(!required.has(id))throw Error(`Unexpected M1 requirement ${id}`);
console.log(`${master.size} M1 requirements linked to scoped evidence; deferred: ${pending.join('; ')||'none'}. Hosted/platform measurements are separately reported.`);
if(process.argv.includes('--require-complete')&&pending.length)throw Error('M1 full acceptance still has explicit deferred evidence');
