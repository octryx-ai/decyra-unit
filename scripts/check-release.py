"""Check a standalone source export and its executable before distribution."""

import os
import re
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[1]
binary = Path(sys.argv[1]).resolve(strict=True)
paths = [os.fsencode(p) for p in (Path.home(), root) if len(str(p)) > 1]
local = re.compile(rb"/(?:Users|home|Volumes|private/tmp)/|[A-Z]:\\\\Users\\\\", re.I)
extra = os.environ.get("RELEASE_BLOCKLIST")
if extra:
    paths.extend(line.strip() for line in Path(extra).read_bytes().splitlines() if line.strip())


def check(file):
    data = file.read_bytes().lower()
    if local.search(data) or any(p.lower() in data for p in paths):
        raise SystemExit(f"Local path or restricted marker in {file.name}")


graph = subprocess.check_output(
    ["cargo", "tree", "--locked", "--workspace", "--all-features", "--edges", "all", "--prefix", "none"],
    cwd=root,
)
if re.search(rb"^rhai(?:[-_ ]|$)", graph, re.M):
    raise SystemExit("Unexpected script engine dependency")
check(binary)
for entry in root.iterdir():
    if entry.name in {".git", "target"}:
        continue
    for file in [entry, *entry.rglob("*")]:
        if file.is_symlink() or file.name.startswith(("._", ".env")) or file.suffix.lower() in {
            ".key", ".pem", ".dcu", ".log", ".p12", ".jsonl", ".vsix", ".rhai"
        }:
            raise SystemExit("Unexpected file in release sources")
        if file.is_file():
            check(file)
flags = ["--redact", "--no-banner", "--ignore-gitleaks-allow"]
subprocess.run(["gitleaks", "dir", *flags, str(root)], check=True)
strings = re.findall(rb"[ -~]{6,}", binary.read_bytes())
subprocess.run(["gitleaks", "stdin", *flags], input=b"\n".join(strings), check=True)
