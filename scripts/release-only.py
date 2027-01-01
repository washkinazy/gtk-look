#!/usr/bin/env python3
"""Recognize documentation changes and version-only release PRs."""

import argparse
import json
import re
import subprocess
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
            if package["name"] == "gtk-look" and "source" not in package:
                del package["version"]
        return data
    if path == "packaging/gtk-look.spec":
        return re.sub(
            r"^(Version:[ 	]*)[0-9]+\.[0-9]+\.[0-9]+(?=[ 	]*$)",
            r"\g<1><version>",
            text,
            flags=re.MULTILINE,
        )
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


def docs_only(base, head):
    paths = changed_paths(base, head)
    return bool(paths) and all(
        path.endswith(".md") or path.startswith("docs/") for path in paths
    )


def release_only(base, head):
    allowed = {
        "VERSION",
        "CHANGELOG.md",
        "Cargo.toml",
        "Cargo.lock",
        "packaging/gtk-look.spec",
        ".release-please-manifest.json",
    }
    try:
        paths = changed_paths(base, head)
        return bool(paths) and set(paths) <= allowed and all(
            normalized(path, read(base, path)) == normalized(path, read(head, path))
            for path in paths
        )
    except (KeyError, TypeError, ValueError, subprocess.CalledProcessError):
        return False


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    parser.add_argument("head")
    parser.add_argument("--pr", action="store_true", help="Compare against the merge base")
    parser.add_argument(
        "--release-only", action="store_true", help="Check version-only changes"
    )
    args = parser.parse_args()
    try:
        base = (
            subprocess.check_output(
                ["git", "merge-base", args.base, args.head], text=True
            ).strip()
            if args.pr
            else args.base
        )
        result = (release_only if args.release_only else docs_only)(base, args.head)
    except (ValueError, subprocess.CalledProcessError):
        result = False
    print("true" if result else "false")
