#!/usr/bin/env python3
"""Verify contrast floors that depend on compositing Celestina theme tokens.

A semantic token can be unsafe when it is translucent over wallpaper or album
artwork. This script reads the canonical values from tokens.toml and checks the
hostile black and white backdrop extremes. No duplicated palette snapshot lives
here.
"""

from __future__ import annotations

import math
import pathlib
import sys
import tomllib
from typing import Iterable


TOKENS = pathlib.Path(__file__).resolve().parents[1] / "tokens.toml"
RGBA = tuple[float, float, float, float]


def hex_rgba(value: str) -> RGBA:
    """`#rrggbb` or Qt's `#aarrggbb` as 0..1 channels."""
    digits = value.removeprefix("#")
    if len(digits) == 6:
        digits = "ff" + digits
    if len(digits) != 8:
        raise ValueError(f"not a colour: {value}")
    alpha, red, green, blue = (
        int(digits[index : index + 2], 16) / 255 for index in (0, 2, 4, 6)
    )
    return red, green, blue, alpha


class Tokens:
    """tokens.toml, split into the tables the checks read."""

    def __init__(self, data: dict) -> None:
        self.ref = data["ref"]
        self.scheme = data["scheme"]["dark"]
        # Every other scalar section, flattened to `<section><Key>` as the Rust
        # generator names them (`icon.gradientLift` is `iconGradientLift`).
        self.scalars: dict = {}

        def flatten(prefix: str, table: dict) -> None:
            for key, value in table.items():
                name = f"{prefix}{key[0].upper()}{key[1:]}" if prefix else key
                if isinstance(value, dict) and set(value) != {"color", "alpha"}:
                    flatten(name, value)
                else:
                    self.scalars[name] = value

        for section, table in data.items():
            if section not in ("ref", "scheme") and isinstance(table, dict):
                flatten(section, table)

    @staticmethod
    def colour(value: object) -> RGBA:
        """A token colour: "#rrggbb", "#aarrggbb" or { color, alpha }."""
        if isinstance(value, dict):
            red, green, blue, _ = hex_rgba(value["color"])
            # The generator rounds a table alpha half-up to a byte.
            return red, green, blue, int(value["alpha"] * 255 + 0.5) / 255
        return hex_rgba(value)

    def literal(self, name: str, table: dict | None = None) -> RGBA:
        """A colour token of `table`: by default a role of the dark scheme."""
        source = self.scheme if table is None else table
        if name not in source:
            raise ValueError(f"no colour found for {name}")
        return self.colour(source[name])

    def scalar(self, name: str) -> float:
        value = self.scalars.get(name)
        if not isinstance(value, (int, float)):
            raise ValueError(f"scalar {name} not found")
        return float(value)


def composite(foreground: RGBA, background: RGBA) -> RGBA:
    alpha = foreground[3] + background[3] * (1 - foreground[3])
    if math.isclose(alpha, 0):
        return 0, 0, 0, 0
    channels = tuple(
        (foreground[index] * foreground[3]
         + background[index] * background[3] * (1 - foreground[3]))
        / alpha
        for index in range(3)
    )
    return channels[0], channels[1], channels[2], alpha


def relative_luminance(color: RGBA) -> float:
    def linear(channel: float) -> float:
        return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4

    red, green, blue = (linear(channel) for channel in color[:3])
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(first: RGBA, second: RGBA) -> float:
    high, low = sorted(
        (relative_luminance(first), relative_luminance(second)), reverse=True
    )
    return (high + 0.05) / (low + 0.05)


def to_oklch(color: RGBA) -> tuple[float, float, float]:
    red, green, blue, _ = color
    r, g, b = (srgb_to_linear(c) for c in (red, green, blue))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
    green_red = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    blue_yellow = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    return (
        lightness,
        math.hypot(green_red, blue_yellow),
        math.degrees(math.atan2(blue_yellow, green_red)) % 360,
    )


def oklch_channels(lightness: float, chroma: float, hue: float) -> list[float]:
    radians = math.radians(hue)
    green_red = chroma * math.cos(radians)
    blue_yellow = chroma * math.sin(radians)
    l = (lightness + 0.3963377774 * green_red + 0.2158037573 * blue_yellow) ** 3
    m = (lightness - 0.1055613458 * green_red - 0.0638541728 * blue_yellow) ** 3
    s = (lightness - 0.0894841775 * green_red - 1.2914855480 * blue_yellow) ** 3
    return [
        linear_to_srgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        linear_to_srgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        linear_to_srgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
    ]


def from_oklch(lightness: float, chroma: float, hue: float, alpha: float) -> RGBA:
    """Use the theme's gamut mapping: reduce chroma, never clip channels.

    Clipping rotates the hue; this recipe specifically prevents amber from
    turning olive when darkened.
    """
    channels = oklch_channels(lightness, chroma, hue)
    if not all(-0.002 <= c <= 1.002 for c in channels):
        low, high = 0.0, chroma
        for _ in range(12):
            middle = (low + high) / 2
            if all(-0.002 <= c <= 1.002 for c in oklch_channels(lightness, middle, hue)):
                low = middle
            else:
                high = middle
        channels = oklch_channels(lightness, low, hue)
    red, green, blue = (min(1.0, max(0.0, c)) for c in channels)
    return red, green, blue, alpha


def icon_wash(color: RGBA, lift: float, drop: float, turn: float, chroma: float):
    lightness, saturation, hue = to_oklch(color)
    top = from_oklch(min(1.0, lightness + lift), saturation * (1 - chroma / 2),
                     (hue - turn) % 360, color[3])
    bottom = from_oklch(max(0.0, lightness - drop), saturation * (1 + chroma),
                        (hue + turn) % 360, color[3])
    return top, bottom


def srgb_to_linear(channel: float) -> float:
    return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4


def linear_to_srgb(channel: float) -> float:
    return channel * 12.92 if channel <= 0.0031308 else 1.055 * (channel ** (1 / 2.4)) - 0.055


def shortfall(label: str, foreground: RGBA, background: RGBA, minimum: float) -> str | None:
    """The failure line for a pair below `minimum`, or None when it holds."""
    ratio = contrast(foreground, background)
    if ratio + 1e-9 < minimum:
        return f"{label}: {ratio:.2f}:1; minimum {minimum:.1f}:1"
    return None


def extremes() -> Iterable[tuple[str, RGBA]]:
    yield "black", (0, 0, 0, 1)
    yield "white", (1, 1, 1, 1)


def surface_stack(
    backdrop: RGBA, *, window: RGBA, card: RGBA, control: RGBA, floating: RGBA
) -> dict[str, RGBA]:
    """The painted colour of each surface level over one hostile backdrop.

    The declared stack: the window over the backdrop, a card over the window,
    a control over the card; a floating surface sits over the backdrop itself.
    """
    painted_window = composite(window, backdrop)
    painted_card = composite(card, painted_window)
    return {
        "window": painted_window,
        "card": painted_card,
        "control": composite(control, painted_card),
        "floating": composite(floating, backdrop),
    }


def mixed(first: RGBA, second: RGBA, amount: float) -> RGBA:
    """`first` `amount` of the way to `second`, in whole bytes as the theme mixes."""
    return tuple(
        round((a + (b - a) * amount) * 255) / 255 for a, b in zip(first[:3], second[:3])
    ) + (1.0,)


def stepped(start: RGBA, end: RGBA, ok) -> RGBA | None:
    """The first 2 % step from `start` toward `end` that `ok` accepts."""
    steps = (mixed(start, end, 0.02 * step) for step in range(51))
    return next((colour for colour in steps if ok(colour)), None)


def swatch_failures(tokens: Tokens) -> list[str]:
    """The roles `celestina-paint` derives from each accent the person can pick."""
    failures: list[str] = []
    white, black = (1.0, 1.0, 1.0, 1.0), (0.0, 0.0, 0.0, 1.0)
    dark_ink, text = tokens.literal("accentInk"), tokens.literal("text")
    fallback = composite(tokens.literal("compositorGlassFallback"), white)
    wash_alpha = tokens.scalar("accentBadgeOpacity")
    for name in ("Blue", "Violet", "Green", "Amber", "Pink", "White"):
        accent = tokens.colour(tokens.scalars[f"materialColorsSwatch{name}"])
        ink = dark_ink
        if contrast(ink, accent) < 4.5 and contrast(white, accent) > contrast(ink, accent):
            ink = white

        def require(label: str, foreground: RGBA, background: RGBA, minimum: float) -> None:
            failure = shortfall(f"swatch/{name.lower()}/{label}", foreground, background, minimum)
            if failure is not None:
                failures.append(failure)

        for backdrop_name, backdrop in extremes():
            card = surface_stack(
                backdrop,
                window=tokens.literal("compositorGlassFallback"),
                card=tokens.literal("card"),
                control=tokens.literal("controlFill"),
                floating=tokens.literal("glassTint"),
            )["card"]
            wash = composite((*accent[:3], wash_alpha), card)
            require(f"wash/{backdrop_name}/text", text, wash, 4.5)

        away, toward = (white, black)
        if relative_luminance(ink) >= relative_luminance(accent):
            away, toward = black, white
        end = away if contrast(accent, away) >= 1.15 else toward
        hover = stepped(accent, end, lambda c: contrast(c, accent) >= 1.15) or end
        require("hover/rest", hover, accent, 1.15)
        require("hover/ink", ink, hover, 4.5)

        lit = mixed(accent, tokens.colour(tokens.ref["accentLift"]), tokens.scalar("accentLinkMix"))
        focus = stepped(lit, white, lambda c: contrast(c, fallback) >= 3.0) or white
        require("focus", focus, fallback, 3.0)

        knob = next((c for c in (text, white) if contrast(c, accent) >= 3.0), dark_ink)
        require("knob", knob, accent, 3.0)
    return failures


def check(tokens: Tokens) -> list[str]:
    """Every contrast floor of `tokens`; the failure lines, empty when all hold."""
    failures: list[str] = []
    literal, scalar = tokens.literal, tokens.scalar

    def require(label: str, foreground: RGBA, background: RGBA, minimum: float) -> None:
        failure = shortfall(label, foreground, background, minimum)
        if failure is not None:
            failures.append(failure)

    # The roles as the theme paints them. The derived ones (accentLink,
    # focusRing, accentHover, accentPressed, glyphDirectory) are resolved
    # colours in tokens.toml; test-gen-tokens.py ties each to its recipe.
    accent = literal("accent")
    accent_ink = literal("accentInk")
    night = literal("canvas")
    text_hi = literal("text")
    text_lo = literal("textMuted")
    text_faint = literal("textFaint")
    card = literal("card")
    elevated = literal("elevated")
    danger = literal("danger")
    warning = literal("warning")
    accent_link = literal("accentLink")
    focus_ring = literal("focusRing")

    panel_inks = {
        "text": text_hi,
        "secondary text": text_lo,
        "link/accent": accent_link,
        "danger": danger,
        "warning": warning,
    }
    for backdrop_name, backdrop in extremes():
        surface = composite(literal("compositorGlassFallback"), backdrop)
        require(f"compositorGlassFallback/{backdrop_name}/outer focus",
                focus_ring, surface, 3.0)
        for ink_name, ink in panel_inks.items():
            require(f"compositorGlassFallback/{backdrop_name}/{ink_name}",
                    ink, surface, 4.5)

    # The liquid has no tint: the knee caps its brightest pixel at the ceiling,
    # so text is judged on a grey of that luma (a black backdrop stays black).
    # A plate is the liquid at its brightest dimmed once more. The clamps are
    # the worst case Cuprita may set, and must hold too.
    ceiling = scalar("materialKneeCeiling")
    plate_brightness = scalar("materialPlateBrightness")
    liquid_brightness = scalar("materialLiquidBrightness")
    clamp_ceiling = scalar("materialClampKneeCeiling")
    clamp_plate = scalar("materialClampPlateBrightness")
    if ceiling > clamp_ceiling + 1e-9:
        failures.append(f"material.knee.ceiling {ceiling} is above its clamp {clamp_ceiling}")
    if plate_brightness > clamp_plate + 1e-9:
        failures.append(
            f"material.plate.brightness {plate_brightness} is above its clamp {clamp_plate}"
        )

    def grey(level: float) -> RGBA:
        return level, level, level, 1.0

    liquid_cases = {"default": ceiling, "clamp": clamp_ceiling}
    plate_cases = {
        "default": plate_brightness * liquid_brightness,
        "clamp": clamp_plate * liquid_brightness,
    }
    for case, level in liquid_cases.items():
        for ink_name, ink in {"text": text_hi, "secondary text": text_lo,
                              "faint text": text_faint,
                              "floating secondary text": literal("textMutedFloating")}.items():
            require(f"liquid/{case}/{ink_name}", ink, grey(level), 4.5)
    for case, level in plate_cases.items():
        for ink_name, ink in {"text": text_hi, "secondary text": text_lo,
                              "faint text": text_faint}.items():
            require(f"plate/{case}/{ink_name}", ink, grey(level), 4.5)

    # The declared surface stack, over each extreme, for the opaque fallback
    # the app paints when the compositor blur is missing (blur_available ==
    # false): the fallback window over the backdrop, a card over the window, a
    # control plate over the card, and the floating surface (glassTint) over
    # the backdrop itself. Card, control, glyph and hairline checks read their
    # painted colour from here.
    stacks = {
        backdrop_name: surface_stack(
            backdrop,
            window=literal("compositorGlassFallback"),
            card=card,
            control=literal("controlFill"),
            floating=literal("glassTint"),
        )
        for backdrop_name, backdrop in extremes()
    }

    # In-scene glass (the Haze recipe: canvas at 0.70 over the blur) sits over
    # the suite's own near-black canvas in every application, and over a
    # photograph only in Fluorita's floating dock. Primary text must therefore
    # read over both extremes; secondary text and the focus ring are required
    # only over black, because no in-scene glass carries them over a light image.
    for backdrop_name, levels in stacks.items():
        require(f"glassTint/{backdrop_name}/text", text_hi, levels["floating"], 4.5)
        require(f"glassTint/{backdrop_name}/floating secondary text",
                literal("textMutedFloating"), levels["floating"], 4.5)
    glass_on_black = stacks["black"]["floating"]
    require("glassTint/black/secondary text", text_lo, glass_on_black, 4.5)
    require("glassTint/black/outer focus", focus_ring, glass_on_black, 3.0)

    for backdrop_name, levels in stacks.items():
        for ink_name, ink in {"text": text_hi, "secondary text": text_lo}.items():
            require(f"card/{backdrop_name}/{ink_name}", ink, levels["card"], 4.5)
            require(f"control/{backdrop_name}/{ink_name}", ink, levels["control"], 4.5)

    # The opaque surfaces and the card as painted over each extreme.
    surfaces = {
        "canvas": night,
        **{f"card/{name}": levels["card"] for name, levels in stacks.items()},
        "elevated": elevated,
    }

    media_scrim = literal("mediaScrim")
    progress = literal("mediaProgress")
    progress_track = literal("mediaProgressTrack")
    for artwork_name, artwork in extremes():
        media_surface = composite(media_scrim, artwork)
        require(f"media/{artwork_name}/text", text_hi, media_surface, 4.5)
        require(f"media/{artwork_name}/outer focus",
                focus_ring, media_surface, 3.0)
        rendered_track = composite(progress_track, media_surface)
        rendered_progress = composite(progress, media_surface)
        require(
            f"media/{artwork_name}/progress", rendered_progress, rendered_track, 3.0
        )

    primary_states = {
        "normal": accent,
        "hover": literal("accentHover"),
        "pressed": literal("accentPressed"),
    }
    for state, fill in primary_states.items():
        require(f"primary button/{state}", accent_ink, fill, 4.5)

    for surface_name, surface in surfaces.items():
        require(f"outer focus/{surface_name}", focus_ring, surface, 3.0)

    for state in ("normal", "hover", "pressed"):
        for backdrop_name, levels in stacks.items():
            require(f"focus/destructive button/{state}/outer/{backdrop_name}",
                    focus_ring, levels["card"], 3.0)

    require(
        "selected text/field",
        accent_ink,
        primary_states["pressed"],
        4.5,
    )

    # Glyph tones against their surfaces: an icon is not text, so its floor is
    # the 3:1 ratio for non-text graphics.
    glyph_tones = {
        "folder": literal("glyphDirectory"),
        "file": literal("glyphFile"),
        "link": literal("glyphSymlink"),
        "navigation": literal("glyphNavigation"),
        "device": literal("glyphDevice"),
        "favorite": literal("favorite"),
    }
    for tone_name, tone in glyph_tones.items():
        for surface_name, surface in surfaces.items():
            require(f"glyph {tone_name}/{surface_name}", tone, surface, 3.0)

    # Content icon washes paint the two endpoints and the folder backdrop, not
    # the token itself, so each must meet the 3:1 non-text floor against the
    # actual surfaces.
    wash_lift = scalar("iconGradientLift")
    wash_drop = scalar("iconGradientDrop")
    wash_turn = scalar("iconGradientTurn")
    wash_chroma = scalar("iconGradientChroma")
    backdrop_drop = scalar("iconBackdropDrop")
    for tone_name, tone in glyph_tones.items():
        top, bottom = icon_wash(tone, wash_lift, wash_drop, wash_turn, wash_chroma)
        lightness, saturation, hue = to_oklch(tone)
        backdrop = from_oklch(max(0.0, lightness - backdrop_drop),
                              saturation * (1 + wash_chroma / 2), hue, tone[3])
        for surface_name, surface in surfaces.items():
            require(f"icon {tone_name}/{surface_name}/high wash",
                    top, surface, 3.0)
            require(f"icon {tone_name}/{surface_name}/low wash",
                    bottom, surface, 3.0)
            require(f"icon {tone_name}/{surface_name}/folder backdrop",
                    backdrop, surface, 3.0)

    # The sheet and emblem are painted on the icon rather than the window, so
    # their pairs are the pocket and folder backdrop. Emblem ink is not fixed:
    # a light tone selects a deeper ink, which is reproduced here.
    sheet = literal("iconSheet", tokens.scalars)
    ink_threshold = scalar("iconEmblemInkThreshold")
    ink_lightness = scalar("iconEmblemInkLightness")
    for tone_name, tone in glyph_tones.items():
        _, bottom = icon_wash(tone, wash_lift, wash_drop, wash_turn, wash_chroma)
        pocket_l, pocket_c, pocket_h = to_oklch(bottom)
        ink = (
            sheet
            if pocket_l <= ink_threshold
            else from_oklch(ink_lightness, pocket_c * 0.85, pocket_h, 1.0)
        )
        require(f"emblem/{tone_name}", ink, bottom, 3.0)

        lightness, saturation, hue = to_oklch(tone)
        backdrop = from_oklch(max(0.0, lightness - backdrop_drop),
                              saturation * (1 + wash_chroma / 2), hue, tone[3])
        backdrop_l, backdrop_c, backdrop_h = to_oklch(backdrop)
        paper = (
            sheet
            if backdrop_l <= ink_threshold
            else from_oklch(ink_lightness, backdrop_c * 0.85, backdrop_h, 1.0)
        )
        require(f"sheet/{tone_name}", paper, backdrop, 3.0)

    require("destructive button/pressed", night, danger, 4.5)
    danger_states = {
        "normal": danger,
        "hover": literal("dangerHover"),
        "pressed": literal("dangerPressed"),
    }
    for state, fill in danger_states.items():
        require(f"danger button/{state}", literal("dangerInk"), fill, 4.5)

    # The strong control hairline is the whole boundary of a check capsule when
    # off, a slider's channel and a field, so the edge itself must read against
    # the card at the 3:1 non-text floor, over a control plate and over a field.
    strong_hairline = literal("hairlineControlStrong")
    input_fill = literal("inputFill")
    for backdrop_name, levels in stacks.items():
        painted_card = levels["card"]
        plates = {
            "control": levels["control"],
            "field": composite(input_fill, painted_card),
        }
        for plate_name, plate in plates.items():
            require(f"strong hairline/{backdrop_name}/{plate_name}",
                    composite(strong_hairline, plate), painted_card, 3.0)
    # The neutral control ladder has to be seen: the plate a tonal button rests
    # on lifts above the card, the hover lifts above the plate, and a ghost's
    # hover lifts above the card. A plate darker than the card, or a hover equal
    # to its rest, is the 2026-10-06 defect where `controlFill` became a dark
    # tint and buttons stopped answering the pointer. A ghost row (a list row
    # on a card) answers the pointer with `contentHover`, the ghost button with
    # `surfaceHover`; each must lift above the card it sits on.
    control_hover = literal("controlHover")
    surface_hover = literal("surfaceHover")
    content_hover = literal("contentHover")
    for backdrop_name, levels in stacks.items():
        painted_card = levels["card"]
        plate = levels["control"]
        lifted = composite(control_hover, painted_card)
        on = f"/{backdrop_name}"
        require(f"faint metadata/card{on}", text_faint, painted_card, 4.5)
        if relative_luminance(plate) <= relative_luminance(painted_card):
            failures.append(
                f"control plate/card{on}: controlFill must be lighter than card"
            )
        if relative_luminance(lifted) <= relative_luminance(plate):
            failures.append(
                f"control hover/plate{on}: controlHover must be lighter than controlFill"
            )
        require(f"control plate/card{on}", plate, painted_card, 1.2)
        require(f"control hover/plate{on}", lifted, plate, 1.2)
        require(f"ghost hover/card{on}",
                composite(surface_hover, painted_card), painted_card, 1.2)
        require(f"ghost row hover/card{on}",
                composite(content_hover, painted_card), painted_card, 1.2)
    return failures + swatch_failures(tokens)


def main() -> int:
    try:
        failures = check(Tokens(tomllib.loads(TOKENS.read_text(encoding="utf-8"))))
    except (OSError, ValueError, KeyError, tomllib.TOMLDecodeError) as error:
        print(f"contrast: ERROR: {error}", file=sys.stderr)
        return 2
    if failures:
        for failure in failures:
            print(f"contrast: ERROR: {failure}", file=sys.stderr)
        return 1
    print("Contrast contract: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
