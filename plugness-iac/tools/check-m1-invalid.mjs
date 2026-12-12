// Real-protocol invalid corpus. Oracles use source coordinates, never record-from-implementation.
import{spawn}from'node:child_process';import{readFileSync,writeFileSync,mkdirSync,mkdtempSync,rmSync,realpathSync,symlinkSync}from'node:fs';import{resolve,join,dirname}from'node:path';import{fileURLToPath}from'node:url';
const root=fileURLToPath(new URL('../',import.meta.url)),binary=resolve(process.argv[2]??join(root,'target/debug',process.platform==='win32'?'plugness-frontend-yaml.exe':'plugness-frontend-yaml'));
const parent=resolve(root,'target');mkdirSync(parent,{recursive:true});const temp=mkdtempSync(join(parent,'m1-invalid-fep-'));
const child=spawn(binary,[],{stdio:['pipe','pipe','pipe'],windowsHide:true});let buf='',id=0,waiters=new Map(),errors=[];
child.stdout.on('data',d=>{buf+=d;let p;while((p=buf.indexOf('\n'))>=0){const r=JSON.parse(buf.slice(0,p));buf=buf.slice(p+1);const w=waiters.get(r.id);waiters.delete(r.id);if(!w)throw Error('Unknown response');r.error?w.reject(Error(JSON.stringify(r.error))):w.resolve(r.result);}});child.stderr.on('data',d=>process.stderr.write(d));
const exit=new Promise((res,rej)=>child.on('exit',c=>c===0?res():rej(Error(`exit ${c}`))));
function call(method,params){return new Promise((resolve,reject)=>{const n=++id;waiters.set(n,{resolve,reject});child.stdin.write(JSON.stringify({jsonrpc:'2.0',id:n,method,params})+'\n');});}
const timer=setTimeout(()=>{child.kill();throw Error('Invalid corpus timeout');},180000);
const project='apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}\n';
const tuple=d=>({code:d.code,file:d.file,line:d.line,column:d.column});const stable=x=>JSON.stringify(x);let count=0;const coverage={},wire_results=[];
async function run(name,files,expected,setup){for(const d of expected)coverage[d.code]=(coverage[d.code]??0)+1;const dir=join(temp,`case-${count++}`);mkdirSync(dir);for(const[path,bytes]of Object.entries(files)){mkdirSync(dirname(join(dir,path)),{recursive:true});writeFileSync(join(dir,path),bytes);}if(setup)setup(dir);let r;try{r=await call('compile',{root:dir});}catch(e){errors.push({name,rpc_error:e.message});return;}wire_results.push({name,result:r});const got=r.diagnostics.map(tuple).sort((a,b)=>stable(a).localeCompare(stable(b)));expected.sort((a,b)=>stable(a).localeCompare(stable(b)));if(stable(got)!==stable(expected))errors.push({name,expected,actual:got});if(expected.some(d=>!['PLG-1201','PLG-5004'].includes(d.code))&&r.ir!==null)errors.push({name,error:'Expected null IR'});if(expected.every(d=>['PLG-1201','PLG-5004'].includes(d.code))&&r.ir===null)errors.push({name,error:'Warnings must preserve IR'});}
try{
await call('handshake',{protocol:1,irVersions:['plugness.dev/ir/v1alpha1'],core:{name:'plugness',version:'0.1.0'}});
const manifest=JSON.parse(readFileSync(join(root,'../conformance/yaml/invalid/manifest.json'),'utf8'));
for(const c of manifest){if(c.name==='envelope')continue;const paths=c.files??[c.file],files={'plugness.yaml':project};for(const p of paths)files['.plugness/blueprints/'+p]=readFileSync(join(root,'../conformance/yaml/invalid',p));await run(c.name,files,c.expected.map(d=>({...d,file:'.plugness/blueprints/'+d.file})));}
const syntax=readFileSync(join(root,'corpus/syntax/manifest.tsv'),'utf8').trim().split(/\r?\n/).map(l=>l.split('\t'));for(const code of ['PLG-2001','PLG-2002','PLG-2003','PLG-2004','PLG-2005','PLG-2007']){for(const row of syntax.filter(r=>r[2]===code).slice(0,3))await run(row[0],{'plugness.yaml':readFileSync(join(root,'corpus/syntax',row[0]))},[{code,file:'plugness.yaml',line:+row[3],column:+row[4]}]);}
await run('missing-envelope',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':JSON.stringify({apiVersion:'plugness/v1alpha1',kind:'Blueprint',spec:{}})},[{code:'PLG-3101',file:'.plugness/blueprints/a.yaml',line:1,column:1}]);
await run('missing-entry',{},[{code:'PLG-1001',file:'plugness.yaml',line:1,column:1}]);
await run('nonmapping',{'plugness.yaml':'1\n'},[{code:'PLG-2008',file:'plugness.yaml',line:1,column:1}]);
for(const [reference,code]of[['plugness:pack/starter','PLG-1101'],['plugness:pack/missing@1','PLG-1102'],['plugness:pack/starter@99','PLG-1103'],['https://example.invalid/p@1','PLG-1401']]){const text=JSON.stringify({apiVersion:'plugness/v1alpha1',kind:'Project',metadata:{name:'sample'},spec:{use:[reference],domains:['main']}});await run(code,{'plugness.yaml':text},[{code,file:'plugness.yaml',line:1,column:text.indexOf(JSON.stringify(reference))+1}]);}
await run('outside-reference',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':'apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec: {instructions: file://../secret.txt, tools: [Read]}\n'},[{code:'PLG-1002',file:'.plugness/blueprints/a.yaml',line:4,column:22}]);
await run('missing-reference',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':'apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec: {instructions: file://missing.txt, tools: [Read]}\n'},[{code:'PLG-1004',file:'.plugness/blueprints/a.yaml',line:4,column:22}]);
await run('link-escape',{'plugness.yaml':project},[{code:'PLG-1006',file:'.plugness/policies',line:1,column:1}],dir=>{const outside=join(temp,'outside');mkdirSync(outside);mkdirSync(join(dir,'.plugness'));symlinkSync(outside,join(dir,'.plugness/policies'),process.platform==='win32'?'junction':'dir');});
await run('oversize',{'plugness.yaml':'x'.repeat(1048577)},[{code:'PLG-1005',file:'plugness.yaml',line:1,column:1}]);
await run('extension',{'plugness.yaml':project,'.plugness/policies/a.yml':'x'},[{code:'PLG-1007',file:'.plugness/policies/a.yml',line:1,column:1}]);
await run('include',{'plugness.yaml':project.replace('spec: {','spec: {include: [missing.yaml], ')},[{code:'PLG-1301',file:'plugness.yaml',line:4,column:18}]);
for(const [name,text]of[['scalar','x'.repeat(65537)],['key','x'.repeat(257)+': x'],['depth','['.repeat(25)+'x'+']'.repeat(25)]])await run('limit-'+name,{'plugness.yaml':text},[{code:'PLG-2006',file:'plugness.yaml',line:1,column:name==='depth'?25:1}]);
const env=(kind,name,spec)=>JSON.stringify({apiVersion:'plugness/v1alpha1',kind,metadata:{name},spec});
const operator=env('Blueprint','worker',{instructions:'Task',tools:['Read'],class:{$append:['standard']}});
await run('operator',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':operator},['PLG-3106','PLG-5002'].map(code=>({code,file:'.plugness/blueprints/a.yaml',line:1,column:operator.indexOf('{"$append"')+1})));
const rules=env('Blueprint','worker',{instructions:'Task',tools:['Read'],rules:[{id:'a',when:'before_tool',apply:{guardrails:{file_access:'read_only'}}},{id:'b',when:'before_tool',apply:{guardrails:{file_access:'workcell'}}}]});
await run('conflict',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':rules},[{code:'PLG-5003',file:'.plugness/blueprints/a.yaml',line:1,column:rules.lastIndexOf('"file_access"')+1}]);
const shared=env('Blueprint','worker',{instructions:'Task',tools:['Read'],check:'shared',rules:[{id:'fields',when:'on_complete',apply:{output:{required_fields:['new']}}}]});
await run('shared-warning',{'plugness.yaml':project,'.plugness/blueprints/a.yaml':shared,'.plugness/blueprints/b.yaml':env('Blueprint','other',{instructions:'Task',tools:['Read'],check:'shared'}),'.plugness/checks/shared.yaml':env('Check','shared',{schema:{type:'object'}})},[{code:'PLG-5004',file:'.plugness/blueprints/a.yaml',line:1,column:shared.indexOf('"required_fields"')+1}]);
const starter=env('Project','sample',{use:['plugness:pack/starter@1'],domains:['main']});
await run('lock-warning',{'plugness.yaml':starter},['starter','shield-basic'].map(()=>({code:'PLG-1201',file:'plugness.yaml',line:1,column:starter.indexOf('"plugness:pack/starter@1"')+1})));
child.stdin.end();await exit;console.log(JSON.stringify({cases:count,coverage,failures:errors,wire_results},null,2));if(errors.length)process.exitCode=1;
}finally{clearTimeout(timer);if(child.exitCode===null)child.kill();if(dirname(realpathSync(temp))!==realpathSync(parent))throw Error('Unsafe cleanup');rmSync(temp,{recursive:true});}






