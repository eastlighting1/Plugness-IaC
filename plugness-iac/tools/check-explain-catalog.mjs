// Exact explanation set over actual emitted FEP events and producing-component tests.
import {readFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {join,resolve} from 'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const binary=resolve(process.argv[2]??join(root,'target/debug','plugness-frontend-yaml'+(process.platform==='win32'?'.exe':'')));
const catalog=JSON.parse(readFileSync(join(root,'../crates/iac-tools/src/explain-catalog.json'),'utf8'));
const requests=[{jsonrpc:'2.0',id:1,method:'handshake',params:{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}}},...catalog.map((e,i)=>({jsonrpc:'2.0',id:i+2,method:'explain',params:{code:e.code}}))];
const processResult=spawnSync(binary,[],{input:requests.map(JSON.stringify).join('\n')+'\n',encoding:'utf8',timeout:30000,maxBuffer:4*1024*1024});
if(processResult.error)throw processResult.error;
if(processResult.status!==0)throw Error(`frontend exit ${processResult.status}`);
const rows=processResult.stdout.trim().split('\n').map(JSON.parse);
if(rows.length!==42)throw Error(`Expected handshake+41 explanations, got ${rows.length}`);
for(let i=0;i<catalog.length;i++){const got=rows[i+1];if(got.error||got.id!==i+2)throw Error(JSON.stringify(got));for(const key of ['code','cause','resolution','example'])if(got.result[key]!==catalog[i][key])throw Error(`Explanation differs: ${catalog[i].code}.${key}`);}
console.log(JSON.stringify({count:catalog.length,explanations:rows.slice(1).map(r=>r.result)},null,2));
