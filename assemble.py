"""Materialize pinned build dependencies in a private, ignored SDK workspace."""
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parent
SOURCES = {
    "Plugness": "9084760d5a0705b51010a19c32f8e3605307364f",
}


def fetch(src, name, rev):
    """Fetch one revision. One stalled connection must not fail the job."""
    for attempt in range(1, 5):
        try:
            subprocess.run(["git", "-C", src, "fetch", "--depth=1",
                            f"https://github.com/eastlighting1/{name}.git", rev],
                           check=True, timeout=120)
            return
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired) as error:
            if attempt == 4:
                raise
            print(f"{name}: attempt {attempt} failed ({type(error).__name__}); trying again", flush=True)
            time.sleep(10 * attempt)


with tempfile.TemporaryDirectory(dir=ROOT, ignore_cleanup_errors=True) as tmp:
    stage = Path(tmp) / "sdk"
    for name, rev in SOURCES.items():
        if "--local" in sys.argv:
            src = ROOT.parent / name.lower()
        else:
            src = Path(tmp) / name
            subprocess.run(["git", "init", "-q", src], check=True)
            fetch(src, name, rev)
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
