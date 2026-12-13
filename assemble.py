"""Restore the matching source workspace in a clean checkout, without overwriting files."""
from pathlib import Path
import subprocess, tempfile, shutil
root=Path(__file__).resolve().parent
for name in ["plugness","plugness-onto"]:
    with tempfile.TemporaryDirectory() as tmp:
        src=Path(tmp)/name
        subprocess.run(['git','clone','--depth','1','--branch','v0.1.3','https://github.com/eastlighting1/'+name+'.git',str(src)],check=True)
        for f in src.rglob('*'):
            rel=f.relative_to(src)
            if rel.parts[0]=='.git' or str(rel) in ('assemble.py','README.md','README.ko.md','.gitignore') or not f.is_file(): continue
            dest=root/rel
            if dest.exists():
                if dest.read_bytes()!=f.read_bytes(): raise RuntimeError(str(rel))
                continue
            dest.parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(f,dest)
