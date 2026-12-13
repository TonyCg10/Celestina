#!/usr/bin/env python3
"""Tests for scripts/code_map.py and scripts/check-code-headers.py."""

from __future__ import annotations

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))

import code_map  # noqa: E402  (the scripts directory is not a package)

GUARD = SCRIPTS / "check-code-headers.py"


def git(root: Path, *args: str) -> str:
    return subprocess.run(
        ["git", "-C", str(root), *args],
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env={**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"},
    ).stdout


class Files(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def write(self, relative: str, text: str, mode: int | None = None) -> Path:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        if mode is not None:
            path.chmod(mode)
        return path

    def init_repo(self) -> None:
        git(self.root, "init", "--quiet", "--initial-branch=main")
        git(self.root, "config", "user.name", "Fixture")
        git(self.root, "config", "user.email", "fixture@example.invalid")

    def commit(self, message: str) -> str:
        git(self.root, "add", "--all")
        git(self.root, "commit", "--quiet", "--no-verify", "-m", message)
        return git(self.root, "rev-parse", "HEAD").strip()


class Headers(Files):
    def test_rust_header_after_inner_attribute(self) -> None:
        path = self.write(
            "a.rs",
            "#![forbid(unsafe_code)]\n\n//! The output chooser. It answers the portal.\n//! More.\n\nfn x() {}\n",
        )
        self.assertEqual(code_map.header(path), "The output chooser.")

    def test_python_docstring_and_hash_block(self) -> None:
        docstring = self.write("a.py", '#!/usr/bin/env python3\n"""Land one unit.\n\nMore."""\nimport os\n')
        self.assertEqual(code_map.header(docstring), "Land one unit.")
        hashes = self.write("b.py", "#!/usr/bin/env python3\n# Seal an inventory by hand\n# for archives.\nimport os\n")
        self.assertEqual(code_map.header(hashes), "Seal an inventory by hand for archives.")

    def test_shell_header_after_shebang_and_set(self) -> None:
        path = self.write("a.sh", "#!/bin/sh\nset -eu\n\n# Celestina smoke: the driver.\n\nmain() { :; }\n")
        self.assertEqual(code_map.header(path), "Celestina smoke: the driver.")

    def test_shell_without_comment_has_no_header(self) -> None:
        path = self.write("a.sh", "#!/bin/sh\nset -eu\necho hi\n# late comment\n")
        self.assertIsNone(code_map.header(path))

    def test_qml_header_after_imports(self) -> None:
        path = self.write(
            "A.qml",
            "import QtQuick\nimport QtTest 1.3\n\n// Renaming in place in the folder list (SID-H1-S).\n//\n// More.\nItem {\n}\n",
        )
        self.assertEqual(code_map.header(path), "Renaming in place in the folder list (SID-H1-S).")

    def test_qml_comment_inside_root_is_not_a_header(self) -> None:
        path = self.write("A.qml", "import QtQuick\n\nItem {\n    // a property\n    width: 2\n}\n")
        self.assertIsNone(code_map.header(path))

    def test_cpp_block_comment(self) -> None:
        path = self.write(
            "a.h",
            "#pragma once\n/*\n * The bridge to Qt's model. Owned by Rust.\n */\n#include <QObject>\n",
        )
        self.assertEqual(code_map.header(path), "The bridge to Qt's model.")

    def test_kotlin_header_after_package(self) -> None:
        path = self.write("A.kt", "package org.celestina\n\nimport x.Y\n\n// The phone's pairing screen.\nclass A\n")
        self.assertEqual(code_map.header(path), "The phone's pairing screen.")

    def test_spdx_is_not_a_header(self) -> None:
        path = self.write(
            "a.rs",
            "// SPDX-License-Identifier: GPL-3.0-or-later\n// Copyright 2024 Someone\n\nfn x() {}\n",
        )
        self.assertIsNone(code_map.header(path))
        after = self.write(
            "b.rs",
            "// SPDX-License-Identifier: GPL-3.0-or-later\n\n//! Layout of windows.\n",
        )
        self.assertEqual(code_map.header(after), "Layout of windows.")

    def test_first_sentence_and_cut_at_160(self) -> None:
        path = self.write("a.rs", "//! " + "word " * 60 + "\n")
        text = code_map.header(path)
        assert text is not None
        self.assertLessEqual(len(text), 160)
        self.assertTrue(text.endswith("…"))
        dotted = self.write("b.rs", "//! Version 1.2 of the e.g. parser. Then more.\n")
        self.assertEqual(code_map.header(dotted), "Version 1.2 of the e.g. parser.")

    def test_rust_header_after_plain_comments(self) -> None:
        marker = self.write(
            "a.rs", "// language-contract: product-copy\n//! Every word a person reads.\nuse x;\n"
        )
        self.assertEqual(code_map.header(marker), "Every word a person reads.")
        provenance = self.write(
            "b.rs",
            "// Copied from celestina-qt at abc123.\n// Adapted for the shell.\n\n//! Night light.\n",
        )
        self.assertEqual(code_map.header(provenance), "Night light.")
        attribute = self.write(
            "c.rs", "#![cfg_attr(\n    not(test),\n    deny(warnings)\n)]\n//! Driver.\n"
        )
        self.assertEqual(code_map.header(attribute), "Driver.")
        licensed = self.write("d.rs", "/* Copyright 2024 X\n * All rights reserved.\n */\n/*! Block doc. */\n")
        self.assertEqual(code_map.header(licensed), "Block doc.")

    def test_language_markers_and_trailing_comments_are_skipped(self) -> None:
        doc_marker = self.write(
            "a.rs", "//! language-contract: product-copy\n//! The appearance section.\n"
        )
        self.assertEqual(code_map.header(doc_marker), "The appearance section.")
        qml_marker = self.write(
            "A.qml", "// language-contract: allow-non-english (fixture)\n// The list section.\nItem {}\n"
        )
        self.assertEqual(code_map.header(qml_marker), "The list section.")
        attribute = self.write("b.rs", "#![forbid(unsafe_code)] // no unsafe here\n//! Doc.\n")
        self.assertEqual(code_map.header(attribute), "Doc.")
        tagged = self.write("c.py", "# SPDX-License-Identifier: MIT\n# The real header.\n")
        self.assertEqual(code_map.header(tagged), "The real header.")
        licence_word = self.write("d.rs", "//! License checks for the importer. More.\n")
        self.assertEqual(code_map.header(licence_word), "License checks for the importer.")

    def test_rule_characters_inside_text_are_kept(self) -> None:
        for text, expected in (
            ("# __main__ entry point.\n", "__main__ entry point."),
            ("# --flag does this.\n", "--flag does this."),
            ("# **bold** thing.\n", "**bold** thing."),
        ):
            with self.subTest(text=text):
                self.assertEqual(code_map.header(self.write("a.py", text)), expected)

    def test_preamble_comments_are_not_headers(self) -> None:
        coding = self.write("a.py", "# -*- coding: utf-8 -*-\n# The real header.\nimport os\n")
        self.assertEqual(code_map.header(coding), "The real header.")
        shellcheck = self.write("a.sh", "#!/bin/sh\n# shellcheck disable=SC2086\n# Real shell header.\n")
        self.assertEqual(code_map.header(shellcheck), "Real shell header.")

    def test_licenses_and_banners(self) -> None:
        gradle = self.write(
            "gradlew", "#!/bin/sh\n#\n# Licensed under the Apache License, Version 2.0\n#\nexec java\n", 0o755
        )
        self.assertIsNone(code_map.header(gradle))
        block = self.write("a.cpp", "/*\n * Copyright 2024 Someone\n */\n// The real one. More.\n")
        self.assertEqual(code_map.header(block), "The real one.")
        theme = self.write(
            "Theme.qml",
            "pragma Singleton\nimport QtQuick\n// ─── CelestinaTheme ─────────\n// The token store. More\nQtObject {}\n",
        )
        self.assertEqual(code_map.header(theme), "The token store.")
        titled = self.write("Dialog.qml", "import QtQuick\n    // ── Paste conflict dialog ──────\nItem {}\n")
        self.assertEqual(code_map.header(titled), "Paste conflict dialog")

    def test_c_commentary_after_include_is_not_a_header(self) -> None:
        path = self.write("a.cpp", '#include "a.h"\n#include <QObject>\n\n// Threading.\nint x;\n')
        self.assertIsNone(code_map.header(path))

    def test_byte_order_mark_doc_bang_in_qml_and_abbreviations(self) -> None:
        bom = self.root / "bom.rs"
        bom.write_bytes("\ufeff//! With a mark.\n".encode("utf-8"))
        self.assertEqual(code_map.header(bom), "With a mark.")
        bang = self.write("A.qml", "//! A QML header.\nItem {}\n")
        self.assertEqual(code_map.header(bang), "A QML header.")
        abbreviated = self.write("e.rs", "//! See e.g. Foo and i.e. Bar for the U.S. Army. Next.\n")
        self.assertEqual(code_map.header(abbreviated), "See e.g. Foo and i.e. Bar for the U.S. Army.")

    def test_symbols_per_language(self) -> None:
        cases = {
            "a.rs": (
                "pub struct Layout;\npub(crate) fn hidden() {}\npub async fn go() {}\n"
                "    pub fn nested() {}\npub enum Kind {}\n",
                ["struct Layout", "fn go", "enum Kind"],
            ),
            "a.py": ("def run():\n    pass\ndef _private():\n    pass\nclass Tool:\n    pass\n", ["def run", "class Tool"]),
            "A.qml": ("import QtQuick\nRectangle {\n    signal picked(string name)\n    property int x: 1\n}\n", ["Rectangle", "signal picked"]),
            "a.sh": ("#!/bin/sh\nusage() {\n  :\n}\n_helper() { :; }\n", ["usage()", "_helper()"]),
            "a.cpp": ("class Bridge : public QObject {\n};\nstruct Row {};\n", ["class Bridge", "struct Row"]),
            "A.kt": ("internal data class Pair(val a: Int)\nobject Store\nfun main() {}\n", ["class Pair", "object Store", "fun main"]),
        }
        for name, (text, expected) in cases.items():
            with self.subTest(name=name):
                self.assertEqual(code_map.symbols(self.write(name, text)), expected)

    def test_symbols_are_capped(self) -> None:
        path = self.write("a.rs", "".join(f"pub fn f{index}() {{}}\n" for index in range(12)))
        found = code_map.symbols(path)
        self.assertEqual(len(found), code_map.SYMBOL_LIMIT + 1)
        self.assertEqual(found[-1], "…")

    def test_is_source(self) -> None:
        self.assertTrue(code_map.is_source(self.write("a.rs", "")))
        self.assertFalse(code_map.is_source(self.write("a.md", "")))
        self.assertTrue(code_map.is_source(self.write("bin/tool", "#!/usr/bin/env python3\n", 0o755)))
        self.assertFalse(code_map.is_source(self.write("bin/data", "#!/usr/bin/env python3\n", 0o644)))


class Map(Files):
    def test_skipped_directories_and_config_globs(self) -> None:
        self.write("src/a.rs", "//! A.\n")
        self.write("target/debug/b.rs", "//! B.\n")
        self.write(".cargo-target-x/c.rs", "//! C.\n")
        self.write("src/snapshots/d.rs", "//! D.\n")
        self.write("notes.md", "# notes\n")
        self.write(".code-map.toml", 'skip = ["**/snapshots/**"]\n')
        config = code_map.load_config(self.root)
        files = code_map.source_files(self.root, [self.root], config)
        self.assertEqual([path.relative_to(self.root).as_posix() for path in files], ["src/a.rs"])

    def test_render_marks_files_changed_since_fork_base(self) -> None:
        self.init_repo()
        self.write("src/a.rs", "//! Upstream file.\n")
        self.write("src/b.rs", "pub struct B;\n")
        base = self.commit("upstream")
        self.write("src/b.rs", "pub struct B;\npub fn fork() {}\n")
        self.commit("fork")
        changed = code_map.changed_since(self.root, base)
        self.assertEqual(changed, {"src/b.rs"})
        files = code_map.source_files(self.root, [self.root / "src"], code_map.Config())
        text = code_map.render(self.root, files, changed, base, with_symbols=False)
        self.assertIn(f"# code map: 2 files; * = changed since {base}", text)
        self.assertIn("src/\n", text)
        self.assertRegex(text, r"\n    a\.rs +Upstream file\.\n")
        self.assertRegex(text, r"\n  \* b\.rs +\[no header\] struct B, fn fork\n")

    def test_non_ascii_and_untracked_files_are_marked(self) -> None:
        self.init_repo()
        self.write("π-ratio.rs", "//! Bird.\n")
        base = self.commit("upstream")
        self.write("π-ratio.rs", "//! Bird, changed.\n")
        self.write("new.rs", "//! New.\n")
        self.assertEqual(code_map.changed_since(self.root, base), {"π-ratio.rs", "new.rs"})

    def test_unknown_fork_base_is_one_error_line(self) -> None:
        self.init_repo()
        self.write("a.rs", "//! A.\n")
        self.commit("one")
        self.write(".code-map.toml", 'fork_base = "nope"\n')
        result = subprocess.run(
            [sys.executable, str(SCRIPTS / "code_map.py")],
            cwd=self.root,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 1)
        self.assertEqual(len(result.stderr.strip().splitlines()), 1, result.stderr)
        self.assertIn("nope", result.stderr)

    def test_main_maps_another_repository_than_its_own(self) -> None:
        self.init_repo()
        self.write("src/main.rs", "//! The entry point.\n")
        self.write("lib/x.py", '"""Helpers."""\n')
        self.write(".code-map.toml", 'roots = ["src"]\n')
        self.commit("one")
        whole = subprocess.run(
            [sys.executable, str(SCRIPTS / "code_map.py")], cwd=self.root, capture_output=True, text=True
        )
        self.assertEqual(whole.returncode, 0, whole.stderr)
        self.assertIn("main.rs", whole.stdout)
        self.assertNotIn("x.py", whole.stdout)
        named = subprocess.run(
            [sys.executable, str(SCRIPTS / "code_map.py"), "lib", "--symbols"],
            cwd=self.root,
            capture_output=True,
            text=True,
        )
        self.assertEqual(named.returncode, 0, named.stderr)
        self.assertIn("x.py", named.stdout)
        self.assertNotIn("main.rs", named.stdout)

    def test_a_path_outside_git_is_a_usage_error(self) -> None:
        self.write("a.rs", "//! A.\n")
        result = subprocess.run(
            [sys.executable, str(SCRIPTS / "code_map.py"), str(self.root)],
            cwd=self.root,
            capture_output=True,
            text=True,
            env={**os.environ, "GIT_CEILING_DIRECTORIES": str(self.root.parent)},
        )
        self.assertEqual(result.returncode, 2)


class Guard(Files):
    def guard(self) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(GUARD), "--root", str(self.root)],
            capture_output=True,
            text=True,
        )

    def test_guard_refuses_an_added_source_without_header(self) -> None:
        self.init_repo()
        self.write("README.md", "# r\n")
        self.commit("one")
        self.write("src/new.rs", "fn main() {}\n")
        git(self.root, "add", "--all")
        result = self.guard()
        self.assertEqual(result.returncode, 1)
        self.assertIn("code header: src/new.rs", result.stderr)

    def test_guard_accepts_added_with_header_renamed_and_modified_without(self) -> None:
        self.init_repo()
        self.write("src/old.rs", "fn old() {}\n")
        self.write("src/kept.rs", "fn kept() {}\n")
        self.commit("one")
        git(self.root, "mv", "src/old.rs", "src/moved.rs")
        self.write("src/kept.rs", "fn kept() {}\nfn more() {}\n")
        self.write("src/new.rs", "//! A new module.\n")
        git(self.root, "add", "--all")
        result = self.guard()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_guard_rust_marker_before_doc_and_symlinks(self) -> None:
        self.init_repo()
        self.write("lib/Real.qml", "// The shared control.\nItem {}\n")
        self.commit("one")
        self.write("src/copy.rs", "// language-contract: product-copy\n//! The copy.\n")
        (self.root / "app").mkdir()
        (self.root / "app/Real.qml").symlink_to("../lib/Real.qml")
        git(self.root, "add", "--all")
        result = self.guard()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_guard_survives_a_name_that_is_not_utf8(self) -> None:
        self.init_repo()
        self.write("README.md", "# r\n")
        self.commit("one")
        (self.root / os.fsdecode(b"bad\xff.rs")).write_text("fn x() {}\n", encoding="utf-8")
        git(self.root, "add", "--all")
        result = self.guard()
        self.assertIn(result.returncode, (0, 1))
        self.assertNotIn("Traceback", result.stderr)

    def test_guard_skips_config_globs_and_non_sources(self) -> None:
        self.init_repo()
        self.write(".code-map.toml", 'skip = ["tests/fixtures/**"]\n')
        self.commit("one")
        self.write("tests/fixtures/sample.rs", "fn x() {}\n")
        self.write("docs/a.md", "text\n")
        git(self.root, "add", "--all")
        result = self.guard()
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
