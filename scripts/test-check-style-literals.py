#!/usr/bin/env python3
"""Fixtures for `check-style-literals.py` (COH-1-J1), on temporary git repositories."""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("check_style_literals", HERE / "check-style-literals.py")
assert _spec and _spec.loader
guard = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = guard
_spec.loader.exec_module(guard)


def kinds(source: str) -> list[str]:
    return [finding.kind for finding in guard.scan_source("src/lib.rs", source)[0]]


class Rules(unittest.TestCase):
    def test_a_literal_metric_is_refused_and_zero_and_names_are_not(self) -> None:
        for name in ("padding", "padding_x", "gap", "margin", "radius", "size", "width",
                     "height", "min_width", "max_width"):
            self.assertEqual(kinds(f"fn f(v: V) {{ v.{name}(8.0); }}"), [f"literal:{name}"])
        self.assertEqual(kinds("fn f(v: V) { v.gap(0.0).gap(0).width(W).size(t.spacing.md, self.0); }"), [])
        self.assertEqual(kinds("fn width(a: [f32; 2]) {} fn f() { v.width(a[1]); v.height(STEP * f32::from(i + 1)); v.opacity(0.5); }"), [])
        self.assertEqual(kinds('fn f() { v.width(w("8.0", \'8\')); /* v.gap(4.0) */ } // v.gap(4.0)'), [])

    def test_a_ratio_passes_and_a_term_or_argument_does_not(self) -> None:
        self.assertEqual(kinds("fn f() { v.radius(h / 2.0).width(2.0 * x).gap(t.md * 1.5); }"), [])
        for call in ("v.width(24.0)", "v.width(w - 24.0)", "v.width(24.0 + w)", "v.width(2.0 * x + 24.0)"):
            self.assertEqual(kinds(f"fn f() {{ {call}; }}"), ["literal:width"], call)

    def test_a_hairline_passes_and_other_small_numbers_do_not(self) -> None:
        self.assertEqual(kinds("fn f() { v.height(1.0).size(1.0, w).width(1.0_f32); }"), [])
        self.assertEqual(kinds("fn f() { v.height(1.5);\n v.gap(2.0); }"), ["literal:height", "literal:gap"])

    def test_the_pill_radius_passes_and_other_token_radii_do_not(self) -> None:
        self.assertEqual(kinds("use celestina_tokens::radius; fn f() { v.radius(radius::PILL); }"), [])
        self.assertEqual(
            kinds("use celestina_tokens::{radius, spacing}; fn f() { radius::MD; spacing::CARD_INSET; }"),
            ["token:radius", "token:spacing"],
        )

    def test_a_taffy_length_is_refused(self) -> None:
        for call in ("LengthPercentage::length", "LengthPercentageAuto::length", "Dimension::length", "length"):
            self.assertEqual(kinds(f"fn f() {{ let x = {call}(4.0); }}"), ["literal:length"])
        self.assertEqual(kinds("fn f() { let x = Dimension::length(w); let n = s.length(2); }"), [])

    def test_a_literal_colour_is_refused(self) -> None:
        self.assertEqual(kinds("fn f() { let c = Rgba { r: 0, g: 0, b: 0, a: 1.0 }; }"), ["colour:Rgba"])
        self.assertEqual(kinds('fn f() { Color::hex(x); let s = "#1a2B3c"; }'), ["colour:Color::", "colour:hex"])
        self.assertEqual(
            kinds('use a::Color; struct Rgba { r: u8 } impl Rgba { fn f() -> a::Rgba { Self } } '
                  'fn g(c: Color) { let s = "#12345"; let t = "issue #1234567"; }'),
            [],
        )

    def test_a_token_constant_is_refused_however_it_is_imported(self) -> None:
        for source in (
            "fn f() { celestina_tokens::spacing::LG; }",
            "use celestina_tokens::generated::{radius, icon}; fn f() { radius::LG; }",
            "use celestina_tokens::spacing::LG as GAP; fn f() { GAP; }",
            "use celestina_tokens::control; fn f() { control::HEIGHT; }",
            "use celestina_tokens::material as token; fn f() { token::layout::INSET; }",
            "use celestina_tokens::spacing::*;",
        ):
            self.assertEqual(len(kinds(source)), 1, source)
        self.assertEqual(
            kinds("use celestina_tokens::{control, icon}; fn f(t: T) { control::ICON_BUTTON_SIZE; "
                  "icon::MD; t.spacing.md; spacing::of(); }"),
            [],
        )

    def test_an_allow_needs_a_reason(self) -> None:
        self.assertEqual(kinds("fn f() {\n    // style: allow hairline\n    v.height(4.0);\n}"), [])
        self.assertEqual(kinds("fn f() { v.height(4.0); } // style: allow hairline"), [])
        self.assertEqual(kinds("fn f() {\n    // style: allow hairline\n    v.height(\n        4.0,\n    );\n}"), [])
        self.assertEqual(
            kinds("fn f() {\n    // style: allow\n    v.height(4.0);\n}"),
            ["allow-without-reason", "literal:height"],
        )
        self.assertEqual(kinds("// style: allow hairline\n\nfn f() { v.height(4.0); }"), ["literal:height"])

    def test_multi_line_calls_are_seen(self) -> None:
        found = guard.scan_source("src/lib.rs", "fn f() {\n    v.padding(\n        4.0,\n        t.md,\n    );\n}")[0]
        self.assertEqual([(f.line, f.kind) for f in found], [(3, "literal:padding")])


class Tree(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)

    def tearDown(self) -> None:
        self.temp.cleanup()

    def write(self, path: str, text: str) -> None:
        full = self.root / path
        full.parent.mkdir(parents=True, exist_ok=True)
        full.write_text(text, encoding="utf-8")

    def crate(self, directory: str, name: str, dependency: str = "celestina-ui") -> None:
        self.write(f"{directory}/Cargo.toml",
                   f'[package]\nname = "{name}"\n[dependencies]\n{dependency} = {{ path = "x" }}\n')

    def paths(self) -> list[str]:
        return [finding.path for finding in guard.scan_tree(self.root)]

    def test_only_ui_crates_are_read(self) -> None:
        bad = "fn f() { v.gap(4.0); }\n"
        for directory, name, dependency in (
            ("app", "app", "celestina-ui"),
            ("core", "core", "serde"),
            ("celestina-paint", "celestina-paint", "celestina-wayland"),
            ("celestina-tokens", "celestina-tokens", "celestina-ui"),
        ):
            self.crate(directory, name, dependency)
            self.write(f"{directory}/src/lib.rs", bad)
        self.assertEqual(self.paths(), ["app/src/lib.rs"])

    def test_tests_are_skipped(self) -> None:
        bad = "fn f() { v.gap(4.0); }\n"
        self.crate("app", "app")
        for path in ("src/tests.rs", "src/a_tests.rs", "tests/t.rs", "examples/e.rs",
                     "src/testing.rs", "src/fixtures/deep.rs", "src/other.rs"):
            self.write(f"app/{path}", bad)
        self.write("app/src/lib.rs",
                   '#[cfg(any(test, feature = "test-support"))]\npub mod testing;\n'
                   "#[cfg(test)]\nmod fixtures;\n"
                   '#[cfg(test)]\n#[path = "other.rs"]\nmod renamed;\n'
                   "#[cfg(test)]\nmod inline {\n    fn f() { v.gap(4.0); }\n}\n"
                   "struct S {\n    #[cfg(test)]\n    seam: u8,\n}\n"
                   "#[cfg(not(test))]\nfn real() { v.gap(4.0); }\n")
        self.assertEqual(self.paths(), ["app/src/lib.rs"])


if __name__ == "__main__":
    unittest.main()
