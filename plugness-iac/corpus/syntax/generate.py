"""Normative syntax matrix. Expectations derive from source positions, not parser output."""
from pathlib import Path
import hashlib

ROOT = Path(__file__).resolve().parent
rows = []
seen = set()

def add(group, label, source, requirement, code='', marker=None):
    data = source.encode('utf-8')
    digest = hashlib.sha256(data).hexdigest()
    if digest in seen:
        return
    seen.add(digest)
    path = f'{group}/{label}.yaml'
    (ROOT / group).mkdir(exist_ok=True)
    (ROOT / path).write_bytes(data)
    line = column = 0
    if code:
        index = source.index(marker)
        prefix = source[:index]
        line = prefix.count('\n') + 1
        column = len(prefix.rsplit('\n', 1)[-1]) + 1
    rows.append((path, requirement, code or '-', str(line), str(column)))

scalars = [
    '~','null','Null','NULL','true','True','TRUE','false','False','FALSE',
    '0','-0','+0','42','-42','+42','012','0o52','0x2A','9007199254740991',
    '-9007199254740991','2.00','0.5','.5','5.','1e3','1E-3','+1.0e+2',
    '.inf','.Inf','.INF','-.inf','+.Inf','.nan','.NaN','.NAN',
    'yes','no','on','off','y','n','2026-12-01','1_000','0b101','nullish',
    "'true'",'"null"',"'it''s quoted'",'"two words"','"\\n"','"\\x41"',
    '"\\u00E9"','"\\U0001F600"','"\\a\\b\\t\\n\\v\\f\\r\\e"',
    '"\\ \\"\\/\\\\\\N\\_\\L\\P"','한글','café',
]
for i, scalar in enumerate(scalars):
    for context, text in [('root', scalar+'\n'), ('mapping', f'value: {scalar}\n'),
                          ('nested-flow', f'[{{value: {scalar}}}, tail]\n')]:
        add('accepted', f'scalar-{i:02}-{context}', text, 'YF-SYN-09')
for indicator in ['|','>','|-','|+','>-','>+','|2','>2','|2-','|+2','>2-','>+2']:
    for name, body in [('lines','  first\n  second\n'),('blank','  first\n\n  last\n\n'),('indented','  first\n    deeper\n  last\n')]:
        add('accepted', f'block-{indicator.replace("|","literal").replace(">","folded").replace("+","keep").replace("-","strip")}-{name}', 'key: '+indicator+'\n'+body, 'YF-SYN-03')
for i,text in enumerate([
    '{}\n','[]\n','a:\n','-\n','---\na: 1\n...\n---\n- b\n',
    '%YAML 1.2\n---\n[a, b]\n','[a: b, c: d]\n','[{a: b}, [c, d]]\n',
    'one:\n- a\n- b\ntwo: c\n','? scalar\n: value\n',
    '# before\nkey: value # after\n\n# end\n','a: [one, two,]\n',
    'a: {one: 1, two: 2,}\n','"a:b": "#not-comment"\n',
    '\ufeffa: é\n','α: β\r\nγ: δ\r\n','a: b\rc: d\r',
    'true: a\nnull: b\n1: c\n~: d\n',
]): add('accepted',f'construct-{i:02}',text,'YF-SYN-03')

# Cross lexical prohibited constructs with real collection/document contexts.
contexts = [
    ('map', lambda x: f'a: {x}\n'),
    ('nested-map',lambda x:f'outer:\n  key: {x}\n'),
    ('sequence',lambda x:f'- {x}\n'),
    ('flow-seq',lambda x:f'[a, {x}, z]\n'),
    ('flow-map',lambda x:f'{{a: {x}, b: 2}}\n'),
    ('multidoc',lambda x:f'---\nok: 1\n...\n---\na: {x}\n'),
]
for i, token in enumerate(['&x 1','&anchor [a, b]','&anchor {a: b}','*x','*reference','*missing']):
    for context,wrap in contexts:
        add('rejected', f'alias-{i}-{context}',wrap(token),'YF-SYN-04','PLG-2002',token[0])
for i,token in enumerate(['!x value','!!str 1','!<tag:example.com,2026:x> value','! value','!!int 1','!local [a,b]']):
    for context,wrap in contexts:
        add('rejected',f'tag-{i}-{context}',wrap(token),'YF-SYN-05','PLG-2003','!')
for i,key in enumerate(['<<','"<<"',"'<<'",'"\\x3c\\x3c"','"\\u003c\\u003c"']):
    for context,wrap in [
        ('block',lambda k:f'{k}: 1\n'),('nested',lambda k:f'outer:\n  {k}: [a]\n'),
        ('flow',lambda k:f'{{a: 1, {k}: 2}}\n'),('seq-map',lambda k:f'- {k}: value\n'),
        ('multi',lambda k:f'---\na: b\n---\n{k}: {{x: y}}\n'),
    ]: add('rejected',f'merge-{i}-{context}',wrap(key),'YF-SYN-06','PLG-2004',key)
for i,(first,second) in enumerate([('a','"a"'),('"a"',"'a'"),('true','"true"'),('null',"'null'"),('1','"1"'),('é','"\\u00e9"'),('"\\x61"','a'),("'it''s'",'"it\'s"')]):
    for context,wrap in [
        ('block',lambda a,b:f'{a}: 1\n{b}: 2\n'),
        ('nested',lambda a,b:f'outer:\n  {a}: 1\n  {b}: 2\n'),
        ('flow',lambda a,b:f'{{{a}: 1, {b}: 2}}\n'),
        ('seq',lambda a,b:f'- {{{a}: 1, {b}: 2}}\n'),
    ]:
        source=wrap(first,second)
        # Locate second key independently, excluding the first key spelling.
        index=source.rindex(second+':')
        marker='SECOND_KEY_POSITION'
        add('rejected',f'duplicate-{i}-{context}',source[:index]+marker+source[index:],'YF-SYN-07','PLG-2001',marker)
        path=ROOT/rows[-1][0]
        path.write_bytes(source.encode())
for point in list(range(0x202a,0x202f))+list(range(0x2066,0x206a)):
    ch=chr(point)
    for where,text in [('comment',f'a: 1 # bad{ch}\n'),('scalar',f'a: text{ch}\n'),('key',f'key{ch}: 1\n')]:
        add('rejected',f'bidi-{point:04x}-{where}',text,'YF-SYN-17','PLG-2005',ch)
for point in [0,1,2,3,7,8,11,12,14,31,127,133]:
    ch=chr(point)
    add('rejected',f'control-{point:02x}',f'a: text{ch}\n','YF-SYN-01','PLG-2007',ch)
for label,source,code,marker,req in [
    ('empty-key-double','"": 1\n','PLG-2005','""','YF-SYN-08'),
    ('empty-key-single',"'': 1\n",'PLG-2005',"''",'YF-SYN-08'),
    ('complex-key-sequence','? [a]\n: b\n','PLG-2005','[','YF-SYN-08'),
    ('complex-key-map','? {a: b}\n: c\n','PLG-2005','{','YF-SYN-08'),
    ('complex-flow-key','{[a]: b}\n','PLG-2005','[','YF-SYN-08'),
    ('yaml-11','%YAML 1.1\n---\na: b\n','PLG-2005','%','YF-SYN-02'),
    ('yaml-13','%YAML 1.3\n---\na: b\n','PLG-2005','%','YF-SYN-02'),
    ('tag-directive','%TAG !e! tag:example.org,2026:\n---\na: b\n','PLG-2003','%','YF-SYN-05'),
    ('long-key',('k'*257)+': value\n','PLG-2006','k','YF-SYN-08'),
]: add('rejected',label,source,req,code,marker)

(ROOT/'manifest.tsv').write_text('\n'.join('\t'.join(row) for row in rows)+'\n',encoding='utf-8')
print('accepted',sum(r[0].startswith('accepted/') for r in rows),'rejected',sum(r[0].startswith('rejected/') for r in rows))
