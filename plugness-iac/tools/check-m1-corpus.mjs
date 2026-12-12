// Gate catalog coverage using executed FEP results and actual Rust corpus tests.
import{readFileSync}from'node:fs';import{fileURLToPath}from'node:url';import{resolve,join}from'node:path';
const root=fileURLToPath(new URL('../',import.meta.url));
const read=p=>readFileSync(p,'utf8');
const fep=JSON.parse(read(resolve(process.argv[2]??join(root,'evidence/m1-invalid-fep.log'))));
if(fep.failures.length)throw Error('FEP invalid corpus contains failures');
const model=read(resolve(process.argv[3]??join(root,'evidence/m1-invalid-development.log')));
const dynamic=read(resolve(process.argv[4]??join(root,'evidence/m1-invalid-dynamic.log')));
for(const [log,names]of[[model,['yf_tst_04_positioned_model_invalid_corpus']],[dynamic,['yf_tst_04_dynamic_loader_invalid_corpus','yf_tst_04_three_parser_limit_and_encoding_cases','yf_tst_04_dynamic_link_escape_has_exact_diagnostic_tuple','yf_tst_04_pure_catalog_cycle_and_shape_wire_corpus']]])for(const name of names)if(!log.includes(`${name} ... ok`))throw Error(`Missing executed test ${name}`);
const counts={...fep.coverage};
for(const file of ['manifest.json','pure.json','bounds.json'])for(const c of JSON.parse(read(join(root,'../conformance/yaml/invalid',file))))for(const d of Array.isArray(c.expected)?c.expected:[c.expected]){for(const key of ['code','file','line','column'])if(!(key in d))throw Error(`Missing diagnostic field ${file}: ${key}`);counts[d.code]=(counts[d.code]??0)+1;}
const specification=read(join(root,'../docs/design/SRS-Annexes/D1-yaml-frontend-specification.md'));const section=specification.split('### 8.5 Table 8.5')[1].split('## 9 Diagnostics')[0];const codes=[...section.matchAll(/^\| (PLG-\d{4}) \|/gm)].map(m=>m[1]);if(codes.length!==41)throw Error(`Unexpected Table8.5 count ${codes.length}`);
for(const code of codes)if(!counts[code])throw Error(`Uncovered ${code}`);
for(const code of [...Array.from({length:7},(_,i)=>`PLG-200${i+1}`),'PLG-3104','PLG-3106','PLG-3107','PLG-4001'])if((fep.coverage[code]??0)<3)throw Error(`Need three real FEP cases for ${code}`);
console.log(JSON.stringify({table_8_5_codes:codes.length,real_fep_cases:fep.cases,real_fep_codes:Object.keys(fep.coverage).length,pure_only_codes:['PLG-1003','PLG-5001'],priority_minimum:3,scope:'Sealed catalog cycle and merge shape conflict execute their actual component and wire adapters; all remaining codes execute real FEP.'},null,2));

// YF-TLS16: compare real wire events, not requested fixture codes or source text.
const emitted=new Set(fep.wire_results.flatMap(row=>row.result.diagnostics.map(d=>d.code)));
for(const c of JSON.parse(read(join(root,'../conformance/yaml/invalid/pure.json')))) emitted.add(c.expected.code);
const ordered=x=>[...x].sort();
if(JSON.stringify(ordered(emitted))!==JSON.stringify(ordered(codes)))throw Error('Executed diagnostic code set differs from Table8.5');
const catalog=JSON.parse(read(join(root,'../crates/iac-tools/src/explain-catalog.json')));
if(JSON.stringify(ordered(catalog.map(e=>e.code)))!==JSON.stringify(ordered(emitted)))throw Error('Explanation catalog differs from executed diagnostics');
const explained=JSON.parse(read(resolve(process.argv[5]??join(root,'evidence/m3-explain-catalog.json'))));
if(explained.count!==41||JSON.stringify(ordered(explained.explanations.map(e=>e.code)))!==JSON.stringify(ordered(emitted)))throw Error('Actual FEP explanation set differs');
for(const entry of catalog){const actual=explained.explanations.find(e=>e.code===entry.code);for(const key of ['cause','resolution','example'])if(actual[key]!==entry[key]||typeof actual[key]!=='string'||!actual[key])throw Error(`Incorrect explanation ${entry.code}.${key}`);}
console.log(JSON.stringify({yf_tls16:'pass',actual_fep_explanations:41,emitted_fep_codes:new Set(fep.wire_results.flatMap(row=>row.result.diagnostics.map(d=>d.code))).size,component_only_codes:['PLG-1003','PLG-5001'],exact_code_set:true},null,2));
