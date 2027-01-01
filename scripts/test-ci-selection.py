#!/usr/bin/env python3
"""Check that documentation and release shortcuts do not skip software builds."""

import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).with_name("release-only.py").resolve()
spec = importlib.util.spec_from_file_location("selection", SCRIPT)
selection = importlib.util.module_from_spec(spec)
spec.loader.exec_module(selection)


class SelectionTests(unittest.TestCase):
    def test_docs_only_rejects_source_workflows_and_empty_changes(self):
        for paths, expected in [
            (["README.md", "docs/nested/example.toml"], True),
            (["README.md", "src/main.rs"], False),
            (["README.md", ".github/workflows/ci.yml"], False),
            (["README.md", "packaging/gtk-look.spec"], False),
            ([], False),
        ]:
            with self.subTest(paths=paths), patch.object(
                selection, "changed_paths", return_value=paths
            ):
                self.assertEqual(selection.docs_only("base", "head"), expected)

    def test_pr_mode_compares_the_merge_base_and_detects_code_renames(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            def git(*args):
                return subprocess.check_output(
                    [
                        "git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                        "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null",
                        *args,
                    ],
                    cwd=root,
                    text=True,
                    stderr=subprocess.DEVNULL,
                ).strip()

            def classify(base, head, *options):
                return subprocess.check_output(
                    [sys.executable, str(SCRIPT), base, head, *options], cwd=root, text=True
                ).strip()

            def commit(name, path):
                git("add", "--", path)
                git("commit", "-qm", name)
                return git("rev-parse", "HEAD")

            git("init", "-q", "-b", "main", "--object-format=sha1")
            (root / "code.txt").write_text("implementation\n")
            base = commit("base", "code.txt")
            (root / "code.txt").write_text("new implementation\n")
            main = commit("unrelated change on main", "code.txt")
            git("switch", "-qc", "docs", base)
            (root / "README.md").write_text("# Documentation\n")
            head = commit("docs", "README.md")

            self.assertEqual(classify(main, head, "--pr"), "true")
            self.assertEqual(classify(main, head), "false")

            git("mv", "code.txt", "example.md")
            git("commit", "-qm", "rename source to markdown")
            self.assertEqual(classify(main, git("rev-parse", "HEAD"), "--pr"), "false")

    def test_spec_release_version_is_the_only_normalized_value(self):
        path = "packaging/gtk-look.spec"
        before = "Version:        0.6.0\nRequires:       gtk4\n"
        values = {
            "base": before,
            "version": before.replace("0.6.0", "0.7.0"),
            "requires": before.replace("gtk4", "glib2"),
            "macro": before.replace("0.6.0", "0.7.0%{?vendor}"),
        }
        with (
            patch.object(selection, "changed_paths", return_value=[path]),
            patch.object(selection, "read", side_effect=lambda ref, _path: values[ref]),
        ):
            self.assertTrue(selection.release_only("base", "version"))
            self.assertFalse(selection.release_only("base", "requires"))
            self.assertFalse(selection.release_only("base", "macro"))

    def test_gate_requires_the_expected_result_from_every_applicable_job(self):
        workflow = (SCRIPT.parents[1] / ".github/workflows/ci.yml").read_text()
        gate = workflow.split("      - name: Require all applicable checks\n", 1)[1]
        shell = "\n".join(line[10:] for line in gate.split("        run: |\n", 1)[1].splitlines())
        build = {
            "CLASSIFY": "success",
            "DOCS_ONLY": "false",
            "BUILD_REQUIRED": "true",
            "BUILD": "success",
        }

        def passes(values):
            return subprocess.run(
                ["bash", "-ec", shell], env={**os.environ, **values}, check=False
            ).returncode == 0

        self.assertTrue(passes(build))
        for docs_only in ["true", "false"]:
            skip = {**build, "DOCS_ONLY": docs_only, "BUILD_REQUIRED": "false", "BUILD": "skipped"}
            self.assertTrue(passes(skip))
            self.assertFalse(passes({**skip, "BUILD": "success"}))
            self.assertFalse(passes({**skip, "CLASSIFY": "failure"}))
        self.assertFalse(passes({**build, "DOCS_ONLY": "true"}))
        self.assertFalse(passes({**build, "BUILD_REQUIRED": ""}))
        for result in ["failure", "cancelled", "skipped", ""]:
            self.assertFalse(passes({**build, "BUILD": result}))


if __name__ == "__main__":
    unittest.main()
