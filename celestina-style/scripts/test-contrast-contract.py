#!/usr/bin/env python3
"""Tests for check-contrast-contract.py, the guard of composited contrast floors.

The colours are literals, not reads of tokens.toml: these tests pin the
compositing and the declared surface stack, and must hold whatever values the
tokens carry.

Run: python3 celestina-style/scripts/test-contrast-contract.py
"""

from __future__ import annotations

import importlib.util
import pathlib
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location(
    "check_contrast_contract", HERE / "check-contrast-contract.py"
)
assert SPEC is not None and SPEC.loader is not None
guard = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guard)

BLACK = (0.0, 0.0, 0.0, 1.0)
WHITE = (1.0, 1.0, 1.0, 1.0)
GRAPHITE = guard.hex_rgba("#101115")
CARD = guard.hex_rgba("#11ffffff")
CONTROL = guard.hex_rgba("#21ffffff")
FLOATING = guard.hex_rgba("#cc1c1e25")
WINDOW_090 = guard.hex_rgba("#e6101115")
WINDOW_072 = guard.hex_rgba("#b8101115")
TEXT_MID = guard.hex_rgba("#bfc5ce")
TEXT_LO = guard.hex_rgba("#9ba3af")


# The strong control hairline and the danger button the author approved on
# 2026-12-10.
STRONG = "#52ffffff"
DANGER_ROLES = {
    "danger": "#ff746d",
    "dangerInk": "#050608",
    "dangerHover": "#ff8781",
    "dangerPressed": "#dc655f",
}


def failures_with(**roles: str) -> list[str]:
    """check() over tokens.toml with these dark-scheme roles replaced."""
    tokens = guard.Tokens(tomllib.loads(guard.TOKENS.read_text(encoding="utf-8")))
    for name, value in roles.items():
        assert name in tokens.scheme, f"no scheme role {name}"
        tokens.scheme[name] = value
    return guard.check(tokens)


def labelled(failures: list[str], prefix: str) -> list[str]:
    return [line.split(":")[0] for line in failures if line.startswith(prefix)]


def stack(backdrop, window=WINDOW_090):
    return guard.surface_stack(
        backdrop, window=window, card=CARD, control=CONTROL, floating=FLOATING
    )


class ContrastContractTest(unittest.TestCase):
    def assertColour(self, actual, expected: str) -> None:
        wanted = guard.hex_rgba(expected)
        for channel in range(3):
            self.assertLessEqual(
                abs(actual[channel] * 255 - wanted[channel] * 255), 1.0,
                f"channel {channel} of {actual} against {expected}",
            )

    def test_hex_spellings_parse_to_rgba(self) -> None:
        self.assertEqual(guard.hex_rgba("#ffffff"), (1.0, 1.0, 1.0, 1.0))
        self.assertEqual(guard.hex_rgba("#00ff0000"), (1.0, 0.0, 0.0, 0.0))

    def test_card_over_canvas_composites_to_the_painted_grey(self) -> None:
        self.assertColour(guard.composite(CARD, GRAPHITE), "#202125")

    def test_the_stack_layers_card_on_window_and_control_on_card(self) -> None:
        levels = stack(WHITE)
        window = guard.composite(WINDOW_090, WHITE)
        card = guard.composite(CARD, window)
        self.assertEqual(levels["window"], window)
        self.assertEqual(levels["card"], card)
        self.assertEqual(levels["control"], guard.composite(CONTROL, card))
        self.assertEqual(levels["floating"], guard.composite(FLOATING, WHITE))
        for level in levels.values():
            self.assertAlmostEqual(level[3], 1.0)

    def test_an_opaque_card_hides_the_window(self) -> None:
        opaque = guard.hex_rgba("#0b0c10")
        for backdrop in (BLACK, WHITE):
            levels = guard.surface_stack(
                backdrop, window=WINDOW_072, card=opaque, control=CONTROL,
                floating=FLOATING,
            )
            self.assertEqual(levels["card"], opaque)

    def test_secondary_text_on_a_card_needs_the_window_at_090(self) -> None:
        on_090 = stack(WHITE, WINDOW_090)["card"]
        on_072 = stack(WHITE, WINDOW_072)["card"]
        self.assertGreaterEqual(guard.contrast(TEXT_MID, on_090), 4.5)
        self.assertLess(guard.contrast(TEXT_MID, on_072), 4.5)

    def test_floating_secondary_text_needs_the_lighter_tone(self) -> None:
        floating = stack(WHITE)["floating"]
        self.assertGreaterEqual(guard.contrast(TEXT_MID, floating), 4.5)
        self.assertLess(guard.contrast(TEXT_LO, floating), 4.5)

    def test_shortfall_names_the_pair_below_its_floor(self) -> None:
        self.assertIsNone(guard.shortfall("pass", WHITE, BLACK, 4.5))
        self.assertEqual(
            guard.shortfall("fail", TEXT_LO, WHITE, 4.5),
            f"fail: {guard.contrast(TEXT_LO, WHITE):.2f}:1; minimum 4.5:1",
        )

    def test_the_strong_hairline_holds_on_a_control_and_on_a_field(self) -> None:
        failures = failures_with(hairlineControlStrong=STRONG)
        self.assertEqual(labelled(failures, "strong hairline/"), [])

    def test_the_resting_control_hairline_is_too_faint_to_be_the_edge(self) -> None:
        failures = failures_with(hairlineControlStrong="#1fffffff")
        self.assertEqual(
            labelled(failures, "strong hairline/"),
            [
                "strong hairline/black/control",
                "strong hairline/black/field",
                "strong hairline/white/control",
                "strong hairline/white/field",
            ],
        )

    def test_danger_ink_reads_on_every_state_of_the_danger_fill(self) -> None:
        failures = failures_with(**DANGER_ROLES)
        self.assertEqual(labelled(failures, "danger button/"), [])

    def test_a_darkened_pressed_danger_fill_fails_its_floor(self) -> None:
        failures = failures_with(dangerPressed="#6b2f2c")
        self.assertEqual(
            labelled(failures, "danger button/"), ["danger button/pressed"]
        )

    def test_every_swatch_holds_its_derived_roles(self) -> None:
        self.assertEqual(labelled(failures_with(), "swatch/"), [])

    def test_text_too_dim_for_a_selected_wash_fails_the_swatch(self) -> None:
        failures = failures_with(text="#5a5d66")
        self.assertIn("swatch/blue/wash/black/text",
                      labelled(failures, "swatch/blue/"))


if __name__ == "__main__":
    unittest.main()
