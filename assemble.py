"""Materialize pinned build dependencies in a private, ignored SDK workspace."""
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent
SOURCES = {
    "Plugness": "9084760d5a0705b51010a19c32f8e3605307364f",
}
with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
    stage = Path(tmp) / "sdk"
    for name, rev in SOURCES.items():
        if "--local" in sys.argv:
            src = ROOT.parent / name.lower()
        else:
            src = Path(tmp) / name
            subprocess.run(["git", "init", "-q", src], check=True)
            subprocess.run(["git", "-C", src, "fetch", "--depth=1",
                            f"https://github.com/eastlighting1/{name}.git", rev], check=True)
        archive = Path(tmp) / "source.zip"
        paths = (["Cargo.toml", "crates", "vendor", "spec/ir", "spec/api", "hosts", "ci/notices", "bindings/python", "examples/direct-ir"]
                 if name == "Plugness" else ["crates", "plugness-iac"])
        subprocess.run(["git", "-C", src, "archive", "--format=zip", "-o", archive,
                        rev, *paths], check=True)
        with zipfile.ZipFile(archive) as source:
            source.extractall(stage)
    target = ROOT / ".sdk"
    if target.exists():
        if not (target / ".generated").is_file():
            raise RuntimeError("Refusing to replace unmanaged SDK")
        target.rename(Path(tmp) / "previous")
    (stage / ".generated").touch()
    stage.rename(target)
