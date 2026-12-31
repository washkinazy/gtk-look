#!/usr/bin/env python3
"""Recognize documentation changes and version-only release PRs."""

import json
import subprocess
import sys
import tomllib


def read(ref, path):
    return subprocess.check_output(["git", "show", f"{ref}:{path}"], text=True)


def normalized(path, text):
    if path == "Cargo.toml":
        data = tomllib.loads(text)
        del data["package"]["version"]
        return data
    if path == "Cargo.lock":
        data = tomllib.loads(text)
        for package in data["package"]:
            if package["name"] == "swatch" and "source" not in package:
                del package["version"]
        return data
    if path == ".release-please-manifest.json":
        data = json.loads(text)
        data.pop(".", None)
        return data
    return None


def changed_paths(base, head):
    paths = subprocess.check_output(
        ["git", "diff", "--no-renames", "--name-only", "-z", base, head], text=True
    )
    return paths.rstrip("\0").split("\0") if paths else []


def release_only(base, head):
    allowed = {"VERSION", "CHANGELOG.md", "Cargo.toml", "Cargo.lock", ".release-please-manifest.json"}
    paths = changed_paths(base, head)
    return bool(paths) and set(paths) <= allowed and all(
        normalized(path, read(base, path)) == normalized(path, read(head, path))
        for path in paths
    )


if __name__ == "__main__":
    paths = changed_paths(sys.argv[1], sys.argv[2])
    print("true" if paths and all(path.endswith(".md") for path in paths) else "false")
