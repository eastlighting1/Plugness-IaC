// Real init plans -> core-owned pack lock -> warning-free frontend compile.
import {spawn,spawnSync} from 'node:child_process';
import {mkdtempSync,mkdirSync,writeFileSync,readFileSync,realpathSync,rmSync,copyFileSync} from 'node:fs';
import {join,dirname,resolve,relative,isAbsolute} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
const workspace=fileURLToPath(new URL('../',import.meta.url));
const suffix=process.platform==='win32'?'.exe':'';
const core=resolve(process.argv[2]??join(workspace,'../target/debug/plugness'+suffix));
const frontend=resolve(process.argv[3]??join(workspace,'target/debug/plugness-frontend-yaml'+suffix));
const parent=realpathSync(join(workspace,'target'));
const temp=mkdtempSync(join(parent,'m1-presets-'));
const bundle=join(temp,'bin');mkdirSync(bundle);
copyFileSync(core,join(bundle,'plugness'+suffix));copyFileSync(frontend,join(bundle,'plugness-frontend-yaml'+suffix));
const platform=process.platform==='win32'?'windows-x64':'linux-x64';
writeFileSync(join(bundle,'frontends.lock'),JSON.stringify({formatVersion:1,frontends:[{name:'yaml',version:'0.1.0',platform,sha256:createHash('sha256').update(readFileSync(frontend)).digest('hex')}]}));
const child=spawn(frontend,[],{stdio:['pipe','pipe','pipe'],windowsHide:true});
let next=1,buffer='',pending;
child.stdout.on('data',bytes=>{buffer+=bytes;let end;while((end=buffer.indexOf('\n'))>=0){const response=JSON.parse(buffer.slice(0,end));buffer=buffer.slice(end+1);if(!pending||response.id!==pending.id)throw Error('Unexpected FEP reply');const request=pending;pending=undefined;clearTimeout(request.timer);response.error?request.reject(Error(JSON.stringify(response.error))):request.resolve(response.result);}});
const exit=new Promise((resolve,reject)=>child.on('exit',code=>code===0?resolve():reject(Error('Frontend exit '+code))));
function call(method,params){return new Promise((resolve,reject)=>{const id=next++;pending={id,resolve,reject,timer:setTimeout(()=>{child.kill();reject(Error('FEP timeout'));},30000)};child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');});}
function cli(root,args){const result=spawnSync(join(bundle,'plugness'+suffix),['--root',root,'--json',...args],{encoding:'utf8',timeout:90000,windowsHide:true});if(result.error)throw result.error;return {exit_code:result.status,result:JSON.parse(result.stdout)};}
const results=[];
try {
 await call('handshake',{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}});
 for(const preset of ['starter','readonly','code-worker','reviewer','net-closed','shield-basic','multi-agent']){
  const root=join(temp,preset);mkdirSync(root);
  const plan=await call('init',{preset});
  for(const file of plan.files){const path=resolve(root,file.path),rel=relative(root,path);if(isAbsolute(rel)||rel==='..'||rel.startsWith('..\\')||rel.startsWith('../')||file.path.endsWith('packs.lock'))throw Error('Unsafe init plan');mkdirSync(dirname(path),{recursive:true});writeFileSync(path,file.content);}
  const unlocked=await call('compile',{root});
  if(!unlocked.ir||unlocked.diagnostics.some(d=>d.severity==='error'))throw Error(JSON.stringify({preset,unlocked}));
  writeFileSync(join(workspace,'evidence/m1-preset-unlocked-'+preset+'.json'),JSON.stringify(unlocked,null,2)+'\n');
  const lock=cli(root,['pack','lock']);if(lock.exit_code!==0)throw Error(JSON.stringify({preset,lock}));
  const bytes=readFileSync(join(root,'.plugness/packs.lock'));
  const check=cli(root,['pack','lock','--check']);if(check.exit_code!==0||!bytes.equals(readFileSync(join(root,'.plugness/packs.lock'))))throw Error(JSON.stringify({preset,check}));
  const compiled=await call('compile',{root});if(!compiled.ir||compiled.diagnostics.length)throw Error(JSON.stringify({preset,compiled}));
  const validation=cli(root,['validate','--frontend','yaml','--reproduce']);
  if(validation.result.data?.reproduced!==true)throw Error(JSON.stringify({preset,validation}));
  results.push({preset,lock,check,frontend_diagnostics:0,validation});
 }
 child.stdin.end();await exit;
 const report={platform,results};writeFileSync(join(workspace,'evidence/m1-presets-'+process.platform+'.json'),JSON.stringify(report,null,2)+'\n');console.log(JSON.stringify(report,null,2));
} finally {if(pending)clearTimeout(pending.timer);if(child.exitCode===null)child.kill();await exit.catch(()=>{});if(dirname(realpathSync(temp))!==parent)throw Error('Unsafe cleanup');rmSync(temp,{recursive:true});}
