import{writeFileSync}from'node:fs';import{fileURLToPath}from'node:url';import{join}from'node:path';
const root=fileURLToPath(new URL('.',import.meta.url)),cases=[];
function add(name,kind,spec,code,marker,mode='value',nameval='item',version='plugness/v1alpha1'){
 const text=JSON.stringify({apiVersion:version,kind,metadata:{name:nameval},spec});const needle=mode==='key'?JSON.stringify(marker)+':':marker;const column=text.indexOf(needle)+1;if(column<1)throw Error(name);const file=name+'.yaml';writeFileSync(join(root,file),text+'\n');cases.push({name,stage:'model',file,expected:[{code,file,line:1,column}]});
}
const b={instructions:'Task',tools:['Read']};
for(const key of ['toools','classs','checkk'])add('unknown-'+key,'Blueprint',{...b,[key]:'x'},'PLG-3104',key,'key');
for(const [key,value]of[['instructions',19],['tools','Read'],['class',false]])add('type-'+key,'Blueprint',{...b,[key]:value},'PLG-3106',JSON.stringify(value));
add('empty-instructions','Blueprint',{...b,instructions:''},'PLG-3107','""');add('template-grammar','Brief',{template:'{{else}}'},'PLG-3107','"{{else}}"');add('invalid-template-name','Brief',{template:'{{x.y}}'},'PLG-3107','"{{x.y}}"');
for(const [key,value]of[['policy',['missing-policy']],['budget','missing-budget'],['shield',['missing-shield']]])add('missing-'+key,'Blueprint',{...b,[key]:value},'PLG-4001',JSON.stringify(Array.isArray(value)?value[0]:value));
add('invalid-version','Blueprint',b,'PLG-3102','"plugness/v9"','value','item','plugness/v9');add('invalid-kind','Blueprnt',b,'PLG-3103','"Blueprnt"');add('invalid-name','Blueprint',b,'PLG-3108','"Bad_Name"','value','Bad_Name');add('enum','Blueprint',{...b,fence:{fs:'read-only'}},'PLG-3111','"read-only"');add('conditional','Blueprint',{...b,fence:{fs:'workcell',paths:['src']}},'PLG-3114','"paths"');add('crossfield','Check',{},'PLG-3115','{}');add('missing-instructions','Blueprint',{tools:['Read']},'PLG-3105','{"tools"');add('domain','Blueprint',{...b,domains:['missing']},'PLG-4004','"missing"');
const file='envelope.yaml';writeFileSync(join(root,file),'1\n');cases.push({name:'envelope',stage:'model',file,expected:[{code:'PLG-3101',file,line:1,column:1}]});
writeFileSync(join(root,'manifest.json'),JSON.stringify(cases,null,2)+'\n');

const envelope=(kind,name,spec)=>JSON.stringify({apiVersion:'plugness/v1alpha1',kind,metadata:{name},spec});
const duplicate=envelope('Blueprint','same',b);
writeFileSync(join(root,'duplicate-document.yaml'),duplicate+'\n---\n'+duplicate+'\n');cases.push({name:'duplicate-document',stage:'model',file:'duplicate-document.yaml',expected:[{code:'PLG-3109',file:'duplicate-document.yaml',line:3,column:duplicate.indexOf('"same"')+1}]});
writeFileSync(join(root,'duplicate-file-a.yaml'),duplicate+'\n');writeFileSync(join(root,'duplicate-file-b.yaml'),duplicate+'\n');cases.push({name:'duplicate-files',stage:'model',files:['duplicate-file-a.yaml','duplicate-file-b.yaml'],expected:[{code:'PLG-4002',file:'duplicate-file-b.yaml',line:1,column:duplicate.indexOf('"same"')+1}]});
const wrong=envelope('Blueprint','caller',{...b,check:'policy-target'});const target=envelope('Policy','policy-target',{rules:[{id:'allow-read',tool:'Read',decide:'allow'}]});writeFileSync(join(root,'wrong-kind.yaml'),wrong+'\n---\n'+target+'\n');cases.push({name:'wrong-kind',stage:'model',file:'wrong-kind.yaml',expected:[{code:'PLG-4003',file:'wrong-kind.yaml',line:1,column:wrong.indexOf('"policy-target"')+1}]});
writeFileSync(join(root,'manifest.json'),JSON.stringify(cases,null,2)+'\n');
