"""Package only this repository's Windows binaries and their integrity data."""
from pathlib import Path
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

NAME = "plugness-iac"
FRONTEND = "yaml"
VERSION = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
manifest = Path("bindings/python/pyproject.toml")
project = tomllib.loads(manifest.read_text("utf8"))["project"]
if (project["name"], project["version"]) != (NAME, VERSION):
    raise SystemExit(f"{NAME} metadata differs from the release")
if os.environ.get("GITHUB_REF_TYPE") == "tag" and os.environ["GITHUB_REF_NAME"] != "v" + VERSION:
    raise SystemExit("Release tag differs from Cargo version")
out = Path("dist").resolve()
out.mkdir(exist_ok=True)
release = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release"
with tempfile.TemporaryDirectory() as tmp:
    stage = Path(tmp)
    dest = stage / "plugness/bin"
    notices = dest / NAME
    notices.mkdir(parents=True)
    for file in ("LICENSE-MIT", "LICENSE-APACHE"):
        shutil.copy(file, notices)
    shutil.copy(".sdk/ci/notices/THIRD-PARTY-NOTICES.json", notices)
    shutil.copy(".sdk/bindings/python/setup.py", stage)
    # Registry pages have no checkout in which to resolve relative guide links.
    base = f"https://github.com/eastlighting1/Plugness-IaC/blob/v{VERSION}/"
    readme = re.sub(r"\]\((?!https?://|#|mailto:)([^)]+)\)",
                    lambda m: "](" + base + m[1] + ")", Path("README.md").read_text("utf8"))
    (out / "README.md").write_bytes(readme.encode("utf8"))
    shutil.copy(out / "README.md", stage)
    exe = f"plugness-frontend-{FRONTEND}.exe"
    shutil.copy(release / exe, dest)
    if FRONTEND == "onto":
        shutil.copy(release / "plugness-onto.exe", dest)
    entry = dict(name=FRONTEND, version=VERSION, platform="windows-x64",
                 sha256=hashlib.sha256((dest / exe).read_bytes()).hexdigest())
    (dest / f"{FRONTEND}.lock").write_text(json.dumps(dict(formatVersion=1, frontends=[entry])))
    shutil.copy(manifest, stage)
    subprocess.run([sys.executable, "-m", "pip", "wheel", "--no-deps",
                    "--wheel-dir", str(out), str(stage)], check=True)
