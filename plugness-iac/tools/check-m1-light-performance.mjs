import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {resolve, join} from 'node:path';
import {performance} from 'node:perf_hooks';
const root=fileURLToPath(new URL('../',import.meta.url));
const binary=resolve(process.argv[2]??join(root,'target/debug/plugness-frontend-yaml'+(process.platform==='win32'?'.exe':'')));
const child=spawn(binary,[],{stdio:['pipe','pipe','pipe'],windowsHide:true});
let buffer='',next=1,active;
child.stdout.on('data',data=>{buffer+=data;let end;while((end=buffer.indexOf('\n'))>=0){const response=JSON.parse(buffer.slice(0,end));buffer=buffer.slice(end+1);if(!active||response.id!==active.id)throw Error('Unexpected response');const request=active;active=undefined;clearTimeout(request.timer);if(response.error)request.reject(Error(JSON.stringify(response.error)));else request.resolve(response.result);}});
child.on('error',error=>active?.reject(error));
const exited=new Promise((resolve,reject)=>child.on('exit',code=>code===0?resolve():reject(Error('Frontend exit '+code))));
function call(method,params){return new Promise((resolve,reject)=>{const id=next++;active={id,resolve,reject,timer:setTimeout(()=>{child.kill();reject(Error(method+' exceeded 10 seconds'));},10000)};child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');});}
const results=[];
try {
  const requests=[['handshake',{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}}],['detect',{root:join(root,'../conformance/yaml/scenarios/minimal-project')}]];
  // Preset names come from the server's exact unknown-preset inventory contract.
  const source=await import('node:fs');
  const lib=source.readFileSync(join(root,'../crates/iac-protocol/src/lib.rs'),'utf8');
  const presets=[...lib.match(/const PRESETS[^=]*=\s*&?\[([\s\S]*?)\];/)[1].matchAll(/"([^"]+)"/g)].map(m=>m[1]);
  for(const preset of presets)requests.push(['init',{preset}]);
  requests.push(['packs.list',{}]);
  for(const name of presets.filter(name=>name!=='multi-agent'))requests.push(['packs.show',{name,version:1}]);
  for(const [method,params]of requests){const start=performance.now();await call(method,params);results.push({method,preset:params.preset,pack:params.name,elapsed_ms:Number((performance.now()-start).toFixed(3))});}
  child.stdin.end();await exited;
  console.log(JSON.stringify({platform:process.platform,deadline_ms:10000,results},null,2));
} finally {if(child.exitCode===null)child.kill();}
