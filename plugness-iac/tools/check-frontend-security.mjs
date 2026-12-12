// Static runtime audit complements (does not replace) OS file/network traces.
import {spawnSync} from 'node:child_process';
import {readFileSync,readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join,dirname,resolve} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const metadata=spawnSync('cargo',['metadata','--offline','--locked','--format-version','1'],{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024});
if(metadata.status!==0)throw Error(metadata.stderr||'cargo metadata failed');
const graph=JSON.parse(metadata.stdout),packages=new Map(graph.packages.map(p=>[p.id,p])),nodes=new Map(graph.resolve.nodes.map(n=>[n.id,n]));
const frontend=graph.packages.find(p=>p.name==='iac-protocol');if(!frontend)throw Error('missing iac-protocol');
const visited=new Set();function walk(id){if(visited.has(id))return;visited.add(id);for(const dep of nodes.get(id).deps)if(dep.dep_kinds.some(k=>k.kind===null))walk(dep.pkg);}walk(frontend.id);
const denied=/^(reqwest|hyper|hyper-util|tokio|async-std|ureq|curl|curl-sys|surf|attohttpc|isahc|openssl|native-tls)$/;
for(const id of visited){const p=packages.get(id);if(denied.test(p.name))throw Error(`Network/runtime crate in frontend: ${p.name}`);if(p.name==='plugness-core')throw Error('core must remain dev-only');}
let files=0;const findings=[];
function scan(dir){for(const entry of readdirSync(dir,{withFileTypes:true})){if(entry.name==='tests'||entry.name==='tests.rs'||entry.name.endsWith('_tests.rs'))continue;const path=join(dir,entry.name);if(entry.isDirectory())scan(path);else if(path.endsWith('.rs')){files++;const source=readFileSync(path,'utf8').split(/#\[cfg\(test\)\]/)[0];for(const [rule,pattern] of [
 ['process spawn',/\b(?:Command|Process)\s*::\s*(?:new|spawn)\s*\(/g],
 ['network socket',/\b(?:TcpStream|TcpListener|UdpSocket)\s*::/g],
 ['filesystem write',/\b(?:fs|File|std::fs)\s*::\s*(?:write|create|create_new|create_dir|create_dir_all|remove_file|remove_dir|remove_dir_all|rename|copy|set_permissions)\s*\(/g],
 ['write open options',/\boptions\s*\.\s*(?:write|create|create_new|append|truncate)\s*\(/g],
 ['ambient environment enumeration',/\benv\s*::\s*vars(?:_os)?\s*\(/g],
 ['ambient environment read',/\benv\s*::\s*var(?:_os)?\s*\(/g],
 ])if(pattern.test(source))findings.push(`${rule}: ${path}`);}}}
for(const id of visited){const p=packages.get(id);if(!p.source){const source=join(dirname(p.manifest_path),'src');scan(source);}}
if(findings.length)throw Error(findings.join('\n'));
console.log(`Frontend normal dependency graph: ${visited.size} packages; ${files} local runtime Rust files audited; no forbidden network/process/write/env APIs. Build scripts/dev tests excluded; external OS traces remain separate evidence.`);

