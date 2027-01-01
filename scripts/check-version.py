#!/usr/bin/env python3
"""Check that all GTK Look release versions agree."""

import argparse
import json
from pathlib import Path
import re
import tomllib

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--tag")
args = parser.parse_args()
version = (root / "VERSION").read_text().strip()
if not re.fullmatch(r"\d+\.\d+\.\d+", version):
    raise SystemExit(f"Invalid release version: {version}")
if tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"] != version:
    raise SystemExit("Cargo.toml and VERSION differ")
packages = tomllib.loads((root / "Cargo.lock").read_text())["package"]
if [p["version"] for p in packages if p["name"] == "gtk-look" and "source" not in p] != [version]:
    raise SystemExit("Cargo.lock and VERSION differ")
manifest = json.loads((root / ".release-please-manifest.json").read_text())
if manifest != {".": version}:
    config = json.loads((root / "release-please-config.json").read_text())
    if args.tag or manifest or config["packages"]["."]["initial-version"] != version:
        raise SystemExit("Release Please manifest and VERSION differ")
spec = (root / "packaging/gtk-look.spec").read_text()
if re.findall(r"^Version:[ \t]*(\S+)[ \t]*$", spec, re.MULTILINE) != [version]:
    raise SystemExit("packaging/gtk-look.spec and VERSION differ")
if args.tag and args.tag != f"v{version}":
    raise SystemExit(f"Tag {args.tag} does not match v{version}")
print(f"Release versions agree: {version}")
