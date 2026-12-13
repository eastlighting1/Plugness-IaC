"""Package only this repository's Windows binaries and their integrity data."""
from pathlib import Path
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib

NAME = "plugness-iac"
FRONTEND = "yaml"
VERSION = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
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
    shutil.copy("README.md", stage)
    exe = f"plugness-frontend-{FRONTEND}.exe"
    shutil.copy(release / exe, dest)
    if FRONTEND == "onto":
        shutil.copy(release / "plugness-onto.exe", dest)
    entry = dict(name=FRONTEND, version=VERSION, platform="windows-x64",
                 sha256=hashlib.sha256((dest / exe).read_bytes()).hexdigest())
    (dest / f"{FRONTEND}.lock").write_text(json.dumps(dict(formatVersion=1, frontends=[entry])))
    (stage / "pyproject.toml").write_text(f"""[build-system]
requires = ["setuptools>=77", "wheel"]
build-backend = "setuptools.build_meta"
[project]
name = "{NAME}"
version = "{VERSION}"
requires-python = ">=3.11"
description = "Plugness {FRONTEND} frontend for Windows x64"
readme = "README.md"
license = "MIT OR Apache-2.0"
dependencies = ["plugness-core>=0.1.5,<0.2"]
[project.urls]
Repository = "https://github.com/eastlighting1/Plugness-IaC"
[tool.setuptools]
packages = ["plugness"]
include-package-data = false
[tool.setuptools.package-data]
plugness = ["bin/*", "bin/{NAME}/*"]
""")
    subprocess.run([sys.executable, "-m", "pip", "wheel", "--no-deps",
                    "--wheel-dir", str(out), str(stage)], check=True)
