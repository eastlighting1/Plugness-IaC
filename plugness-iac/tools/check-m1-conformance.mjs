// Execute the real FEP binary against independently reviewed scenario snapshots.
import {spawn} from 'node:child_process';
import {readFileSync,mkdtempSync,mkdirSync,writeFileSync,realpathSync,rmSync} from 'node:fs';
import {resolve,join,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
const root=fileURLToPath(new URL('../',import.meta.url));
const binary=resolve(process.argv[2]??join(root,'target/debug',process.platform==='win32'?'plugness-frontend-yaml.exe':'plugness-frontend-yaml'));
const canonical=x=>x===null||typeof x!=='object'?JSON.stringify(x):Array.isArray(x)?`[${x.map(canonical).join(',')}]`:`{${Object.keys(x).sort().map(k=>`${JSON.stringify(k)}:${canonical(x[k])}`).join(',')}}`;
const project=(name)=>`apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: ${name}}\nspec:\n  use: [plugness:pack/starter@1]\n  domains: [main]\n`;
const bp=(name,tools)=>`apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: ${name}}\nspec:\n  instructions: Read and report.\n  tools: [${tools.join(', ')}]\n`;
const child=spawn(binary,[],{stdio:['pipe','pipe','pipe'],windowsHide:true});
let pending=new Map(),next=1,buf='',stderr='';
const deadline=setTimeout(()=>{child.kill();throw new Error('FEP conformance timed out');},600000);
child.stderr.on('data',d=>{stderr+=d;});
child.stdout.on('data',d=>{buf+=d;let p;while((p=buf.indexOf('\n'))>=0){const line=buf.slice(0,p);buf=buf.slice(p+1);let r;try{r=JSON.parse(line);}catch{throw new Error(`Non-protocol stdout: ${line.slice(0,100)}`);}if(r.jsonrpc!=='2.0'||!pending.has(r.id))throw new Error('Invalid response envelope');const {resolve,reject}=pending.get(r.id);pending.delete(r.id);r.error?reject(new Error(JSON.stringify(r.error))):resolve(r.result);}});
child.on('error',e=>{for(const p of pending.values())p.reject(e);});
const exited=new Promise((res,rej)=>child.on('exit',(code)=>code===0?res():rej(new Error(`FEP exit ${code}: ${stderr}`))));
function call(method,params){return new Promise((resolve,reject)=>{const id=next++;const timeout=setTimeout(()=>{pending.delete(id);reject(new Error(method+' request exceeded 30 seconds'));child.kill();},30000);pending.set(id,{resolve:value=>{clearTimeout(timeout);resolve(value);},reject:error=>{clearTimeout(timeout);reject(error);}});child.stdin.write(JSON.stringify({jsonrpc:'2.0',id,method,params})+'\n');});}
function resources(result){if(!result.ir||result.diagnostics.some(d=>d.severity==='error'))throw new Error(JSON.stringify(result));return result.ir.resources.map(({kind,name,spec})=>({kind,name,spec}));}
const hashes={};
let temp;
try{
 const hello=await call('handshake',{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}});if(hello.name!=='yaml')throw new Error('Wrong frontend');
 for(const name of ['minimal-project','code-worker-basic','readonly-reviewer']){
  const params={root:resolve(root,'../conformance/yaml/scenarios',name)};
  const a=await call('compile',params),b=await call('compile',params);
  const expected=JSON.parse(readFileSync(join(params.root,'expected.ir.json'),'utf8'));
  if(canonical(resources(a))!==canonical(expected)||canonical(a.ir.resources)!==canonical(b.ir.resources))throw new Error(`${name}: golden or reproducibility mismatch`);
  if(a.diagnostics.length)throw new Error(`${name}: unexpected diagnostics ${JSON.stringify(a.diagnostics)}`);
  hashes[name]=createHash('sha256').update(canonical(resources(a))).digest('hex');
 }
 const parent=resolve(root,'target');mkdirSync(parent,{recursive:true});temp=mkdtempSync(join(parent,'m1-reproduce-'));
 for(let i=0;i<200;i++){
  const dir=join(temp,`p${i}`);mkdirSync(join(dir,'.plugness/blueprints'),{recursive:true});
  writeFileSync(join(dir,'plugness.yaml'),project(`project-${i}`));
  writeFileSync(join(dir,'.plugness/blueprints/a.yaml'),bp('worker-a',i%2?['Read','Grep']:['Grep','Read']));
  writeFileSync(join(dir,'.plugness/blueprints/b.yaml'),bp('worker-b',['Read']));
  const a=await call('compile',{root:dir,selector:{blueprint:'worker-a',domain:'main'}});
  const b=await call('compile',{root:dir,selector:{blueprint:'worker-b',domain:'main'}});
  if(canonical(resources(a))!==canonical(resources(b)))throw new Error(`Generated project ${i} is filtered or nondeterministic`);
  const names=a.ir.resources.filter(r=>r.kind==='Blueprint').map(r=>r.name);if(names.join(',')!=='worker-a,worker-b')throw new Error('Selector filtered project');
 }
 child.stdin.end();await exited;
 console.log(JSON.stringify({scenarios:3,generated_projects:200,repeated_compile_calls:406,resource_sha256:hashes},null,2));
}finally{
 clearTimeout(deadline);if(child.exitCode===null)child.kill();
 if(temp){const expectedParent=realpathSync(resolve(root,'target'));if(dirname(realpathSync(temp))!==expectedParent)throw new Error('Unsafe fixture cleanup');rmSync(temp,{recursive:true});}
}

