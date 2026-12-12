#!/usr/bin/env python3
"""Actual Linux FEP and CLI checks, using committed independent corpus oracles."""
import argparse, hashlib, json, os, pathlib, re, select, shutil, subprocess, tempfile, time
ROOT=pathlib.Path(__file__).resolve().parent.parent
compact=lambda x:json.dumps(x,ensure_ascii=False,separators=(',',':'))
canonical=lambda x:json.dumps(x,ensure_ascii=False,separators=(',',':'),sort_keys=True)
PROJECT='apiVersion: plugness/v1alpha1\nkind: Project\nmetadata: {name: sample}\nspec: {domains: [default], classes: {worker: {model: model, max_turns: 10}}}\n'
SCENARIOS=['minimal-project','code-worker-basic','readonly-reviewer']
def envelope(kind,name,spec):return compact(dict(apiVersion='plugness/v1alpha1',kind=kind,metadata=dict(name=name),spec=spec))
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--frontend',required=True);parser.add_argument('--core',required=True);args=parser.parse_args()
    target=ROOT/'target';target.mkdir(exist_ok=True)
    fixture=pathlib.Path(tempfile.mkdtemp(prefix='m1-linux-',dir=target))
    local_frontend=fixture/'plugness-frontend-yaml';shutil.copy2(args.frontend,local_frontend);args.frontend=str(local_frontend)
    child=subprocess.Popen([args.frontend],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    sequence=0;count=0;coverage={};failures=[];hashes={};light_performance=[];preset_plans={};wire_results=[]
    def call(method,params):
        nonlocal sequence
        sequence+=1;child.stdin.write((compact(dict(jsonrpc='2.0',id=sequence,method=method,params=params))+'\n').encode());child.stdin.flush()
        if not select.select([child.stdout],[],[],35)[0]:raise RuntimeError('FEP timeout')
        line=child.stdout.readline();value=json.loads(line)
        assert value.get('jsonrpc')=='2.0' and value.get('id')==sequence,value
        if 'error' in value:raise RuntimeError(compact(value['error']))
        return value['result']
    def run(name,files,expected,setup=None):
        nonlocal count
        directory=fixture/('case-'+str(count));directory.mkdir();count+=1
        for path,data in files.items():
            path=directory/path;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data if isinstance(data,bytes) else data.encode())
        if setup:setup(directory)
        for d in expected:coverage[d['code']]=coverage.get(d['code'],0)+1
        try:result=call('compile',dict(root=str(directory)))
        except RuntimeError as error:failures.append(dict(name=name,rpc_error=str(error)));return
        wire_results.append(dict(name=name,result=result))
        fields=['code','file','line','column'];got=[{key:d.get(key) for key in fields} for d in result['diagnostics']]
        sort=lambda values:sorted(values,key=lambda d:tuple('' if d[k] is None else str(d[k]) for k in fields))
        if sort(got)!=sort(expected):failures.append(dict(name=name,expected=sort(expected),actual=sort(got)))
        must_fail=any(d['code'] not in ['PLG-1201','PLG-5004'] for d in expected)
        if must_fail!=(result['ir'] is None):failures.append(dict(name=name,error='Incorrect IR nullability'))
    def d(code,file='plugness.yaml',line=1,column=1):return dict(code=code,file=file,line=line,column=column)
    try:
        requests=[('handshake',dict(protocol=1,irVersions=['plugness.dev/ir/v1alpha1'],core=dict(name='plugness',version='0.1.0'))),('detect',dict(root=str(ROOT/'../conformance/yaml/scenarios/minimal-project')))]
        lib=(ROOT/'../crates/iac-protocol/src/lib.rs').read_text()
        presets=re.findall(r'"([^"]+)"',re.search(r'const PRESETS[^=]*=\s*&?\[([\s\S]*?)\];',lib).group(1));assert len(presets)==7
        requests.extend(('init',dict(preset=preset)) for preset in presets)
        for method,params in requests:
            started=time.perf_counter();result=call(method,params);elapsed=(time.perf_counter()-started)*1000
            assert elapsed<10000,(method,elapsed)
            if method=='handshake':assert result['name']=='yaml'
            if method=='init':preset_plans[params['preset']]=result['files']
            light_performance.append(dict(method=method,preset=params.get('preset'),elapsed_ms=round(elapsed,3)))
        for name in SCENARIOS:
            project=ROOT/'../conformance/yaml/scenarios'/name
            a=call('compile',dict(root=str(project)));b=call('compile',dict(root=str(project)))
            assert a['ir'] is not None and not a['diagnostics'],a
            resources=[{k:r[k] for k in ['kind','name','spec']} for r in a['ir']['resources']]
            expected=json.loads((project/'expected.ir.json').read_text())
            assert resources==expected and a['ir']['resources']==b['ir']['resources'],name
            hashes[name]=hashlib.sha256(canonical(resources).encode()).hexdigest()
        manifest=json.loads((ROOT/'../conformance/yaml/invalid/manifest.json').read_text())
        for case in manifest:
            if case['name']=='envelope':continue
            files={'plugness.yaml':PROJECT}
            for path in case.get('files',[case.get('file')]):files['.plugness/blueprints/'+path]=(ROOT/'../conformance/yaml/invalid'/path).read_bytes()
            run(case['name'],files,[dict(row,file='.plugness/blueprints/'+row['file']) for row in case['expected']])
        syntax=[line.split('\t') for line in (ROOT/'corpus/syntax/manifest.tsv').read_text().strip().splitlines()]
        for code in ['PLG-2001','PLG-2002','PLG-2003','PLG-2004','PLG-2005','PLG-2007']:
            for row in [row for row in syntax if row[2]==code][:3]:run(row[0],{'plugness.yaml':(ROOT/'corpus/syntax'/row[0]).read_bytes()},[d(code,line=int(row[3]),column=int(row[4]))])
        run('missing-envelope',{'plugness.yaml':PROJECT,'.plugness/blueprints/a.yaml':compact(dict(apiVersion='plugness/v1alpha1',kind='Blueprint',spec={}))},[d('PLG-3101','.plugness/blueprints/a.yaml')])
        run('missing-entry',{},[d('PLG-1001')]);run('nonmapping',{'plugness.yaml':'1\n'},[d('PLG-2008')])
        for reference,code in [('plugness:pack/starter','PLG-1101'),('plugness:pack/missing@1','PLG-1102'),('plugness:pack/starter@99','PLG-1103'),('https://example.invalid/p@1','PLG-1401')]:
            text=envelope('Project','sample',dict(use=[reference],domains=['main']));run(code,{'plugness.yaml':text},[d(code,column=text.index(compact(reference))+1)])
        for name,path,code in [('outside-reference','../secret.txt','PLG-1002'),('missing-reference','missing.txt','PLG-1004')]:
            text='apiVersion: plugness/v1alpha1\nkind: Blueprint\nmetadata: {name: a}\nspec: {instructions: file://'+path+', tools: [Read]}\n';run(name,{'plugness.yaml':PROJECT,'.plugness/blueprints/a.yaml':text},[d(code,'.plugness/blueprints/a.yaml',4,22)])
        def escape(directory):
            outside=fixture/'outside';outside.mkdir();(directory/'.plugness').mkdir();os.symlink(outside,directory/'.plugness/policies',target_is_directory=True)
        run('link-escape',{'plugness.yaml':PROJECT},[d('PLG-1006','.plugness/policies')],escape)
        run('oversize',{'plugness.yaml':'x'*1048577},[d('PLG-1005')]);run('extension',{'plugness.yaml':PROJECT,'.plugness/policies/a.yml':'x'},[d('PLG-1007','.plugness/policies/a.yml')])
        run('include',{'plugness.yaml':PROJECT.replace('spec: {','spec: {include: [missing.yaml], ')},[d('PLG-1301',line=4,column=18)])
        for name,text in [('scalar','x'*65537),('key','x'*257+': x'),('depth','['*25+'x'+']'*25)]:run('limit-'+name,{'plugness.yaml':text},[d('PLG-2006',column=25 if name=='depth' else 1)])
        operator=envelope('Blueprint','worker',{'instructions':'Task','tools':['Read'],'class':{'$append':['standard']}})
        run('operator',{'plugness.yaml':PROJECT,'.plugness/blueprints/a.yaml':operator},[d(code,'.plugness/blueprints/a.yaml',column=operator.index('{"$append"')+1) for code in ['PLG-3106','PLG-5002']])
        rules=envelope('Blueprint','worker',dict(instructions='Task',tools=['Read'],rules=[dict(id='a',when='before_tool',apply=dict(guardrails=dict(file_access='read_only'))),dict(id='b',when='before_tool',apply=dict(guardrails=dict(file_access='workcell')))]))
        run('conflict',{'plugness.yaml':PROJECT,'.plugness/blueprints/a.yaml':rules},[d('PLG-5003','.plugness/blueprints/a.yaml',column=rules.rindex('"file_access"')+1)])
        shared=envelope('Blueprint','worker',dict(instructions='Task',tools=['Read'],check='shared',rules=[dict(id='fields',when='on_complete',apply=dict(output=dict(required_fields=['new'])))]))
        run('shared-warning',{'plugness.yaml':PROJECT,'.plugness/blueprints/a.yaml':shared,'.plugness/blueprints/b.yaml':envelope('Blueprint','other',dict(instructions='Task',tools=['Read'],check='shared')),'.plugness/checks/shared.yaml':envelope('Check','shared',dict(schema=dict(type='object')))},[d('PLG-5004','.plugness/blueprints/a.yaml',column=shared.index('"required_fields"')+1)])
        starter=envelope('Project','sample',dict(use=['plugness:pack/starter@1'],domains=['main']))
        run('lock-warning',{'plugness.yaml':starter},[d('PLG-1201',column=starter.index('"plugness:pack/starter@1"')+1) for _ in range(2)])
        bundle=fixture/'bundle';bundle.mkdir();shutil.copy2(args.core,bundle/'plugness');shutil.copy2(args.frontend,bundle/'plugness-frontend-yaml')
        binary_hash=hashlib.sha256(pathlib.Path(args.frontend).read_bytes()).hexdigest()
        (bundle/'frontends.lock').write_text(compact(dict(formatVersion=1,frontends=[dict(name='yaml',version='0.1.0',platform='linux-x64',sha256=binary_hash)]))+'\n')
        cli=[]
        for name in SCENARIOS:
            run_cli=subprocess.run([str(bundle/'plugness'),'--root',str(ROOT/'../conformance/yaml/scenarios'/name),'--json','validate','--frontend','yaml','--reproduce'],capture_output=True,timeout=90,check=False)
            result=json.loads(run_cli.stdout);assert result['data']['reproduced'] is True,result
            assert run_cli.returncode in [0,1,3] and 'PLG-8101' not in compact(result),result
            cli.append(dict(scenario=name,exit_code=run_cli.returncode,reproduced=True,result=result))
        preset_results=[]
        for name,files in preset_plans.items():
            directory=fixture/('preset-'+name);directory.mkdir()
            for file in files:
                path=directory/file['path'];assert path.resolve().is_relative_to(directory.resolve())
                path.parent.mkdir(parents=True,exist_ok=True);path.write_text(file['content'])
            lock_results=[]
            missing=subprocess.run([str(bundle/'plugness'),'--root',str(directory),'--json','pack','lock','--check'],capture_output=True,timeout=90,check=False)
            assert missing.returncode==10,(name,missing.stdout,missing.stderr)
            assert not (directory/'.plugness/packs.lock').exists()
            for tail in [[],['--check']]:
                locked=subprocess.run([str(bundle/'plugness'),'--root',str(directory),'--json','pack','lock']+tail,capture_output=True,timeout=90,check=False)
                assert locked.returncode==0,(name,locked.stdout,locked.stderr)
                lock_results.append(json.loads(locked.stdout))
            compiled=call('compile',dict(root=str(directory)));assert compiled['ir'] is not None and not compiled['diagnostics'],(name,compiled)
            validated=subprocess.run([str(bundle/'plugness'),'--root',str(directory),'--json','validate','--frontend','yaml','--reproduce'],capture_output=True,timeout=90,check=False)
            result=json.loads(validated.stdout);assert result['data']['reproduced'] is True and validated.returncode in [0,1,3],result
            preset_results.append(dict(preset=name,missing_lock_check_exit=missing.returncode,lock=lock_results,diagnostics=compiled['diagnostics'],validation_exit=validated.returncode,validation=result))
        child.stdin.close();assert child.wait(timeout=5)==0;assert not child.stdout.read();assert not child.stderr.read()
        report=dict(platform='linux-x64',scenarios=3,resource_sha256=hashes,invalid_cases=count,coverage=coverage,failures=failures,cli=cli,light_performance=light_performance,presets=preset_results,wire_results=wire_results)
        report['cases']=count
        print(json.dumps(report,ensure_ascii=False,indent=2));assert not failures,failures
    finally:
        if child.poll() is None:child.kill();child.wait()
        assert fixture.resolve().parent==target.resolve();shutil.rmtree(fixture)
if __name__=='__main__':main()
