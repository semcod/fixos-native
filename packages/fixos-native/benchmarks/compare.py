"""Compare identical read-only workloads; build with cargo build --release first."""

import argparse
import json
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--fixos-root", type=Path, required=True)
parser.add_argument("--binary", type=Path, required=True)
parser.add_argument("--projects", type=int, default=100)
parser.add_argument("--files-per-project", type=int, default=500)
parser.add_argument("--rounds", type=int, default=5)
args = parser.parse_args()
if min(args.projects, args.files_per_project, args.rounds) < 1:
    parser.error("counts must be positive")
sys.path.insert(0, str(args.fixos_root.resolve()))
from fixos.diagnostics.native_scan import measure_tree
from fixos.diagnostics.project_scanner import discover_project_roots

os.environ["FIXOS_NATIVE_BIN"] = str(args.binary.resolve())
os.environ["FIXOS_NATIVE_DISCOVERY"] = "1"  # compare opt-in discovery too


def run(fn, backend):
    os.environ["FIXOS_NATIVE"] = backend
    times = []
    result = fn()
    for _ in range(args.rounds):
        start = time.perf_counter()
        result = fn()
        times.append(time.perf_counter() - start)
    return result, statistics.median(times)


with tempfile.TemporaryDirectory(prefix="fixos-native-benchmark-") as directory:
    base = Path(directory)
    for n in range(args.projects):
        root = base / f"org{n % 10}" / f"project{n}"
        lib = root / ".venv/lib"
        lib.mkdir(parents=True)
        (root / "pyproject.toml").write_text("")
        (root / ".venv/pyvenv.cfg").write_text("home = /usr/bin")
        for k in range(args.files_per_project):
            (lib / f"file{k}.py").write_bytes(b"x" * 128)
    output = {
        "platform": platform.platform(),
        "python": platform.python_version(),
        "rust": subprocess.check_output(["rustc", "--version"], text=True).strip(),
        "projects": args.projects,
        "files_per_project": args.files_per_project,
        "rounds": args.rounds,
        "cache": "warm, median; process startup included",
        "results": {},
    }
    for name, fn in [
        ("measure", lambda: measure_tree(base)),
        ("discover", lambda: sorted(map(str, discover_project_roots(base)))),
    ]:
        py, py_seconds = run(fn, "off")
        native, native_seconds = run(fn, "auto")
        assert py == native, (name, py, native)
        output["results"][name] = {
            "python_seconds": py_seconds,
            "rust_seconds": native_seconds,
            "speedup": py_seconds / native_seconds,
            "parity": True,
        }
    print(json.dumps(output, indent=2))
