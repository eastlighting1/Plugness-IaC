// Local isolated bundle only. No global installation or PATH changes.
import {copyFileSync,mkdirSync,readFileSync,writeFileSync,realpathSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
const root=fileURLToPath(new URL('../',import.meta.url));
const suffix=process.platform==='win32'?'.exe':'';
const core=resolve(process.argv[2]??join(root,'../target/debug/plugness'+suffix));
const yaml=resolve(process.argv[3]??join(root,'target/debug/plugness-frontend-yaml'+suffix));
const target=resolve(root,'target');mkdirSync(target,{recursive:true});
const bundle=resolve(target,'m1-bundle');if(dirname(bundle)!==target)throw Error('bundle escaped target');mkdirSync(bundle,{recursive:true});
const binary=join(bundle,'plugness'+suffix);copyFileSync(core,binary);copyFileSync(yaml,join(bundle,'plugness-frontend-yaml'+suffix));
const hash=createHash('sha256').update(readFileSync(yaml)).digest('hex');
const platform=process.platform==='win32'?'windows-x64':process.platform==='linux'?'linux-x64':null;if(!platform||process.arch!=='x64')throw Error('unsupported verification platform');
writeFileSync(join(bundle,'frontends.lock'),JSON.stringify({formatVersion:1,frontends:[{name:'yaml',version:'0.1.0',platform,sha256:hash}]})+'\n');
const results=[];
for(const name of ['minimal-project','code-worker-basic','readonly-reviewer']){
 const project=realpathSync(join(root,'../conformance/yaml/scenarios',name));
 const run=spawnSync(binary,['--root',project,'--json','validate','--frontend','yaml','--reproduce'],{encoding:'utf8',timeout:90000,maxBuffer:16*1024*1024,windowsHide:true});
 if(run.error)throw run.error;let output;try{output=JSON.parse(run.stdout);}catch{throw Error(`CLI JSON parse failed (${run.status}): ${run.stdout} ${run.stderr}`);}
 const text=JSON.stringify(output);if(text.includes('PLG-8101')||text.includes('frontend_hash_mismatch')||text.includes('fep_protocol_violation')||text.includes('frontend_failure'))throw Error(`CLI frontend failure ${text}`);
 const reproduced=output.data?.reproduced===true;
 results.push({scenario:name,exit_code:run.status,reproduced,result:output});
 if(!reproduced)throw Error(`CLI did not expose successful reproduction: ${text}`);
 if(![0,1,3].includes(run.status))throw Error(`Unexpected CLI exit ${run.status}`);
}
const report={platform,binary_sha256:hash,scope:'real CLI to locked YAML frontend with reproduction; later runtime validation may remain pending',results};
const evidence=join(root,'evidence');mkdirSync(evidence,{recursive:true});writeFileSync(join(evidence,`m1-cli-${process.platform}.json`),JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report));
