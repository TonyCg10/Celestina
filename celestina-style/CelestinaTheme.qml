pragma Singleton

import QtQuick

// ─── CelestinaTheme ───────────────────────────────────────────────────────────
// Singleton design-token store for the whole Celestina suite: the single source
// of truth for the look, a One UI 8.5 system adapted to a pointer desktop.
//
// Three tiers (DESIGN.md §6.1):
//   ref.*    primitive ramps (SESL neutrals, the One UI accent). Apps NEVER read
//            ref.* — only schemes map a primitive onto a role. Grep for
//            `CelestinaTheme.ref` in an app is a bug.
//   scheme   semantic roles as DATA — a ColorScheme object, not comment-toggled
//            palette blocks. Every surface role ships its `on*` pair, so the
//            contrast contract is enforced by the type (a scheme that forgets a
//            role will not compile) instead of living as tribal knowledge.
//   sys.*    the flat properties apps consume (`CelestinaTheme.canvas`); each is
//            just a read of the active scheme, so swapping schemes later is one
//            property flip, not a migration.
//   comp*    the few component anatomy metrics that every app must share.
//
// Sealed (DESIGN.md §9.4): dark only. One `schemeDark` ships; the light
// reference values stay recorded in DESIGN.md §2 until a light scheme earns its
// build. Rosé Pine is retired. Scalars (radius, type, motion, spacing) are
// declared straight as sys tokens — a ref ramp of scalars would be ceremony with
// no second consumer.
//
// Values live in tokens.toml (spec 2026-10-14 §5.7): every colour and number
// this file used to spell as a literal is a token there, generated into
// CelestinaDesignTokens.qml (bound below) and into the Rust shell's
// celestina-tokens crate by scripts/gen-tokens.py. This file keeps the public
// API, the relations between tokens, the enums, the functions and the recipes.
// ──────────────────────────────────────────────────────────────────────────────
QtObject {
    id: theme

    // Colour recipes live here rather than in consumers. `withAlpha` creates a
    // semantic wash from a base colour; `multiplyAlpha` preserves the alpha of
    // an existing colour (kept for consumers that scale a translucent token);
    // `mixColors` derives a
    // tint while keeping the base accent as the only hue dial.
    function withAlpha(value, alpha) {
        return Qt.rgba(value.r, value.g, value.b,
                       Math.max(0, Math.min(1, alpha)))
    }

    function multiplyAlpha(value, factor) {
        return withAlpha(value, value.a * factor)
    }

    function mixColors(sourceColor, targetColor, amount) {
        const t = Math.max(0, Math.min(1, amount))
        return Qt.rgba(sourceColor.r + (targetColor.r - sourceColor.r) * t,
                       sourceColor.g + (targetColor.g - sourceColor.g) * t,
                       sourceColor.b + (targetColor.b - sourceColor.b) * t,
                       sourceColor.a + (targetColor.a - sourceColor.a) * t)
    }

    // ── Icon gradient recipe (OKLCH) ───────────────────────────────────────
    // A content icon is painted as a soft two-stop wash of its own tone. The
    // arithmetic runs in OKLCH and not in HSL, and that is the whole reason this
    // block exists: darkening a warm tone in HSL walks it into olive — an amber
    // folder ended up yellow-green at the bottom — because HSL's "lightness"
    // ignores how the eye reads a hue. OKLCH keeps perceived hue while lightness
    // moves, so every tone deepens into itself.
    //
    // The wash is deliberately small: a little lift at the top, a little drop
    // and chroma at the bottom, and a few degrees of turn so it reads as colour
    // rather than as shading. Bigger numbers than these stop looking like a
    // material and start looking like a poster.
    readonly property real iconGradientLift: CelestinaDesignTokens.iconGradientLift  // L, hacia arriba
    readonly property real iconGradientDrop: CelestinaDesignTokens.iconGradientDrop  // L, hacia abajo
    readonly property real iconGradientTurn: CelestinaDesignTokens.iconGradientTurn  // grados de giro, ±
    readonly property real iconGradientChroma: CelestinaDesignTokens.iconGradientChroma  // croma que gana el bajo

    function srgbToLinear(channel) {
        return channel <= 0.04045 ? channel / 12.92
                                  : Math.pow((channel + 0.055) / 1.055, 2.4)
    }

    function linearToSrgb(channel) {
        return channel <= 0.0031308 ? channel * 12.92
                                    : 1.055 * Math.pow(channel, 1 / 2.4) - 0.055
    }

    // Devuelve [L, C, H] — H en grados.
    function toOklch(value) {
        const r = srgbToLinear(value.r)
        const g = srgbToLinear(value.g)
        const b = srgbToLinear(value.b)
        const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
        const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
        const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
        const lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
        const greenRed = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
        const blueYellow = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
        return [lightness, Math.hypot(greenRed, blueYellow),
                (Math.atan2(blueYellow, greenRed) * 180 / Math.PI + 360) % 360]
    }

    // Los tres canales sRGB de un OKLCH, sin acotar: hace falta verlos crudos
    // para saber si el color cabe en la pantalla.
    function oklchChannels(lightness, chroma, hue) {
        const radians = hue * Math.PI / 180
        const greenRed = chroma * Math.cos(radians)
        const blueYellow = chroma * Math.sin(radians)
        const l = Math.pow(lightness + 0.3963377774 * greenRed
                           + 0.2158037573 * blueYellow, 3)
        const m = Math.pow(lightness - 0.1055613458 * greenRed
                           - 0.0638541728 * blueYellow, 3)
        const s = Math.pow(lightness - 0.0894841775 * greenRed
                           - 1.2914855480 * blueYellow, 3)
        return [linearToSrgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
                linearToSrgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
                linearToSrgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)]
    }

    function channelsFitSrgb(channels) {
        for (let index = 0; index < 3; ++index)
            if (channels[index] < -0.002 || channels[index] > 1.002)
                return false
        return true
    }

    function fromOklch(lightness, chroma, hue, alpha) {
        // Un color que no cabe en sRGB no se puede pintar, y recortarlo canal a
        // canal **gira el tono** — el azul de carpeta se iba 9° al iluminarlo,
        // que es la misma clase de fallo que esta receta vino a arreglar. Así
        // que en vez de recortar se baja el croma hasta que entra: se pierde
        // algo de viveza, nunca la identidad del color.
        let channels = oklchChannels(lightness, chroma, hue)
        if (!channelsFitSrgb(channels)) {
            let low = 0
            let high = chroma
            for (let step = 0; step < 12; ++step) {
                const middle = (low + high) / 2
                if (channelsFitSrgb(oklchChannels(lightness, middle, hue)))
                    low = middle
                else
                    high = middle
            }
            channels = oklchChannels(lightness, low, hue)
        }
        const clamp = function(channel) {
            return Math.max(0, Math.min(1, channel))
        }
        return Qt.rgba(clamp(channels[0]), clamp(channels[1]), clamp(channels[2]),
                       alpha)
    }

    function iconGradientTop(value) {
        const lch = toOklch(value)
        return fromOklch(Math.min(1, lch[0] + iconGradientLift),
                         lch[1] * (1 - iconGradientChroma * 0.5),
                         (lch[2] - iconGradientTurn + 360) % 360,
                         value.a)
    }

    function iconGradientBottom(value) {
        const lch = toOklch(value)
        return fromOklch(Math.max(0, lch[0] - iconGradientDrop),
                         lch[1] * (1 + iconGradientChroma),
                         (lch[2] + iconGradientTurn) % 360,
                         value.a)
    }

    // Anatomía de la carpeta, compartida por cualquier consumidor que la pinte:
    // el redondeo, cuánto ocupa la pestaña y cuánto dura su hombro. Son del
    // tema porque definen la silueta de la suite, no una pantalla concreta.
    readonly property real iconFolderCorner: CelestinaDesignTokens.iconFolderCorner
    readonly property real iconFolderTab: CelestinaDesignTokens.iconFolderTab
    readonly property real iconFolderShoulder: CelestinaDesignTokens.iconFolderShoulder
    // La hoja que asoma y la tinta del emblema: casi blanca y cálida, para que
    // no compita con el tono de la carpeta ni se confunda con el texto.
    readonly property color iconSheet: CelestinaDesignTokens.iconSheet

    // La tinta del emblema forma par con el bolsillo sobre el que se pinta, no
    // con la ventana: sobre un tono claro —un ámbar de favoritos, el plata de
    // los archivos— una tinta casi blanca se borra, y el guard de contraste lo
    // caza. Así que por encima de cierta claridad se cambia por una tinta
    // profunda del mismo tono, que es la misma regla de pares que el resto del
    // sistema.
    readonly property real iconEmblemInkThreshold: CelestinaDesignTokens.iconEmblemInkThreshold
    readonly property real iconEmblemInkLightness: CelestinaDesignTokens.iconEmblemInkLightness

    function iconEmblemInk(value) {
        const pocket = toOklch(iconGradientBottom(value))
        if (pocket[0] <= iconEmblemInkThreshold)
            return withAlpha(iconSheet, value.a)
        return fromOklch(iconEmblemInkLightness, pocket[1] * 0.85, pocket[2],
                         value.a)
    }

    // La hoja sigue la misma regla contra el fondo de la carpeta: en un tono
    // claro, un papel casi blanco sobre un fondo casi blanco no es papel, es
    // nada. Ahí se vuelve una lámina profunda del mismo tono.
    function iconSheetTone(value) {
        const backdrop = toOklch(iconBackdropTone(value))
        if (backdrop[0] <= iconEmblemInkThreshold)
            return withAlpha(iconSheet, value.a)
        return fromOklch(iconEmblemInkLightness, backdrop[1] * 0.85, backdrop[2],
                         value.a)
    }

    // El fondo de la carpeta: el mismo tono, asentado. También en OKLCH, para
    // que no se vaya de familia respecto al bolsillo que lleva delante.
    readonly property real iconBackdropDrop: CelestinaDesignTokens.iconBackdropDrop

    function iconBackdropTone(value) {
        const lch = toOklch(value)
        return fromOklch(Math.max(0, lch[0] - iconBackdropDrop),
                         lch[1] * (1 + iconGradientChroma * 0.5),
                         lch[2], value.a)
    }

    // Accent recipe: the mix amounts and opacities the accent roles are
    // derived with. tokens.toml stores each derived role as its resolved
    // colour and names its recipe; a change to `ref.accent` there re-resolves
    // the links, interaction states and translucent selection/disabled roles,
    // and scripts/test-gen-tokens.py fails until every recipe agrees.
    readonly property real accentLinkMix: CelestinaDesignTokens.accentLinkMix
    readonly property real accentHoverMix: CelestinaDesignTokens.accentHoverMix
    readonly property real accentPressedMix: CelestinaDesignTokens.accentPressedMix
    readonly property real accentSelectedOpacity: CelestinaDesignTokens.accentSelectedOpacity
    readonly property real accentMarqueeOpacity: CelestinaDesignTokens.accentMarqueeOpacity
    readonly property real accentBadgeOpacity: CelestinaDesignTokens.accentBadgeOpacity
    readonly property real accentSoftOpacity: CelestinaDesignTokens.accentSoftOpacity
    readonly property real accentSoftBorderOpacity: CelestinaDesignTokens.accentSoftBorderOpacity
    readonly property real accentDisabledInkOpacity: CelestinaDesignTokens.accentDisabledInkOpacity

    // A colour swatch's outline: a faint ring of the text ink, so a swatch as
    // dark as the menu behind it still reads as a disc.
    readonly property real swatchOutlineOpacity: CelestinaDesignTokens.opacitySwatchOutline

    // ══ ref.* — primitive colour ramps ═══════════════════════════════════════
    // Every neutral keeps a subtle cool cast (never pure grey); the accent is the
    // One UI blue. Named by ramp position, not by role — roles live in the scheme.
    component RefPalette: QtObject {
        // Near-black neutral ramp (dark scheme). `dN` are derived intermediate
        // steps the SESL table does not name but the surfaces need.
        readonly property color night: CelestinaDesignTokens.ref.night
        // The window and canvas graphite, its lift for floating surfaces and
        // the one secondary text tone.
        readonly property color graphite: CelestinaDesignTokens.ref.graphite
        readonly property color graphiteLift: CelestinaDesignTokens.ref.graphiteLift
        readonly property color textMid: CelestinaDesignTokens.ref.textMid
        readonly property color d1: CelestinaDesignTokens.ref.d1
        // The retired opaque card black: the scheme's card is a translucent
        // white now and reads no ref.
        readonly property color card: CelestinaDesignTokens.ref.card
        readonly property color d2: CelestinaDesignTokens.ref.d2
        readonly property color elevated: CelestinaDesignTokens.ref.elevated
        readonly property color divider: CelestinaDesignTokens.ref.divider
        readonly property color d4: CelestinaDesignTokens.ref.d4
        readonly property color textHi: CelestinaDesignTokens.ref.textHi
        readonly property color textLo: CelestinaDesignTokens.ref.textLo
        readonly property color textFaint: CelestinaDesignTokens.ref.textFaint
        // One UI accent seed. Every accent state of the scheme is derived from
        // this one value (the recipes are in tokens.toml).
        readonly property color accent: CelestinaDesignTokens.ref.accent
        // Ink painted on the bright accent must be dark enough for body-sized
        // labels and icons. `accentLift` remains the cool white used to derive
        // lighter accent states; it is not an on-accent foreground.
        readonly property color accentInk: CelestinaDesignTokens.ref.accentInk
        readonly property color accentLift: CelestinaDesignTokens.ref.accentLift
        readonly property color danger: CelestinaDesignTokens.ref.danger
        readonly property color success: CelestinaDesignTokens.ref.success
        readonly property color warning: CelestinaDesignTokens.ref.warning
        readonly property color favorite: CelestinaDesignTokens.ref.favorite
        // Code colours. Muted on purpose: an editor is read for minutes at a
        // time, and four saturated hues fighting each other is what makes
        // syntax highlighting tiring. Each clears 4.5:1 on the input fill.
        readonly property color codeComment: CelestinaDesignTokens.ref.codeComment
        readonly property color codeString: CelestinaDesignTokens.ref.codeString
        readonly property color codeNumber: CelestinaDesignTokens.ref.codeNumber
        readonly property color codeKeyword: CelestinaDesignTokens.ref.codeKeyword
    }
    readonly property RefPalette ref: RefPalette {}

    // ══ scheme — semantic roles as data ══════════════════════════════════════
    // `required` on every role means a ColorScheme instance must set them all:
    // the day a light scheme is added, the compiler refuses a scheme that drops a
    // role or its foreground pair. Opaque, stackable surfaces (canvas/card/
    // elevated, accent, the semantics, the danger banner) carry an explicit
    // foreground token; translucent state washes (surface*/hover/selected/fills)
    // do not mint six identical whites — their foreground is `text`/`textMuted`
    // by contract (documented in DESIGN.md).
    //
    // NAMING: the sealed contract (DESIGN §6.9/§9.1) calls these pairs `on*`
    // (`onAccent`, `onCanvas`, …, the Material convention). QML reserves the
    // `on<Capital>` identifier namespace for signal handlers, so a property named
    // `onAccent` is illegal. The pairs therefore ship as `<surface>Ink`
    // (`accentInk` = the contract's `onAccent`, `canvasInk` = `onCanvas`, …):
    // same pairs, same meaning, a spelling QML accepts.
    component ColorScheme: QtObject {
        required property color canvas
        required property color canvasInk
        required property color card
        required property color cardInk
        required property color elevated
        required property color elevatedInk
        required property color text
        required property color textMuted
        required property color textFaint
        // Secondary text on a floating surface (level 3).
        required property color textMutedFloating
        required property color divider
        required property color dividerStrong
        // The 1 px inner stroke of each level: window, card, control at rest,
        // control under the pointer, floating.
        required property color hairlineWindow
        required property color hairlineCard
        required property color hairlineControl
        required property color hairlineControlHover
        required property color hairlineControlStrong
        required property color hairlineControlStrongHover
        required property color hairlineFloating
        required property color accent
        required property color accentInk
        required property color accentLink
        required property color accentHover
        required property color accentPressed
        required property color focusRing
        required property color danger
        required property color dangerInk
        required property color dangerHover
        required property color dangerPressed
        required property color success
        required property color successInk
        required property color warning
        required property color warningInk
        required property color codeComment
        required property color codeString
        required property color codeNumber
        required property color codeKeyword
        required property color scrim
        // Translucent state washes (foreground = text/textMuted by contract).
        required property color surface
        required property color surfaceStrong
        required property color surfaceHover
        required property color surfaceSelected
        required property color contentHover
        required property color pressedWash
        // A piece of the bar under the pointer and under a press.
        required property color pieceHover
        required property color piecePressed
        required property color selectionMarquee
        required property color inputFill
        required property color inputFillFocus
        required property color inputBorder
        required property color controlFill
        required property color controlHover
        // The plate of a pressed control, one step above controlHover.
        required property color controlPressed
        required property color pillFill
        required property color badgeFill
        required property color badgeAccentFill
        required property color accentSoft
        required property color accentSoftBorder
        required property color successSoft
        // Outline of a menu colour swatch (GlassMenuItem).
        required property color swatchOutline
        // A primary action that remains identifiable while disabled.
        required property color accentDisabledFill
        required property color accentDisabledInk
        // Dark media affordances painted over thumbnails.
        required property color mediaScrim
        required property color mediaScrimInk
        required property color mediaSurfaceStart
        required property color mediaSurfaceMid
        required property color mediaSurfaceEnd
        required property color mediaSurfaceInk
        required property color mediaArtworkStart
        required property color mediaArtworkMid
        required property color mediaArtworkEnd
        required property color mediaArtworkInk
        required property color mediaProgress
        required property color mediaProgressTrack
        // Entry-kind glyph tints.
        required property color glyphDirectory
        required property color glyphSymlink
        required property color glyphFile
        required property color glyphNavigation
        required property color glyphDevice
        // Closed user-selectable icon accents. They share luminance and
        // saturation so a custom mark stays in the suite even when its hue is
        // intentionally distinctive.
        required property color glyphAccentBlue
        required property color glyphAccentCyan
        required property color glyphAccentGreen
        required property color glyphAccentViolet
        required property color glyphAccentCoral
        required property color glyphAccentAmber
        // Favourite (the warm exception) + its badge floor.
        required property color favorite
        required property color favoriteBadgeFill
        // Danger banner (fill / outline / text-on-fill).
        required property color dangerFill
        required property color dangerBorder
        required property color dangerFillInk
        // Canvas backdrop gradient (near-black; doctrine keeps the near-black).
        required property color gradientStart
        required property color gradientMid
        required property color gradientEnd
        // Glass: regular floating tint, stronger modal tint, a lighter tint for
        // compositor-owned blur.
        // The opaque panel body every surface fills with: the elevated role at
        // the One UI balance — roughly half tint, half colour summary. It is a
        // scheme role rather than a per-file Qt.rgba so the balance is dialled
        // in one place; three surfaces used to carry their own copy of it.
        required property color panelTint
        required property color glassTint
        required property color glassTintStrong
        required property color compositorGlassTint
        required property color compositorGlassFallback
        required property color glassHighlight
        // Elevation — the drop shadow under floating layers (L2). Soft and light
        // per the depth doctrine; on near-black it reads as a faint dark halo.
        required property color shadow
    }

    readonly property ColorScheme schemeDark: ColorScheme {
        canvas: CelestinaDesignTokens.schemeDark.canvas
        canvasInk: CelestinaDesignTokens.schemeDark.canvasInk
        card: CelestinaDesignTokens.schemeDark.card
        cardInk: CelestinaDesignTokens.schemeDark.cardInk
        elevated: CelestinaDesignTokens.schemeDark.elevated
        elevatedInk: CelestinaDesignTokens.schemeDark.elevatedInk
        text: CelestinaDesignTokens.schemeDark.text
        textMuted: CelestinaDesignTokens.schemeDark.textMuted
        textFaint: CelestinaDesignTokens.schemeDark.textFaint
        textMutedFloating: CelestinaDesignTokens.schemeDark.textMutedFloating
        divider: CelestinaDesignTokens.schemeDark.divider
        dividerStrong: CelestinaDesignTokens.schemeDark.dividerStrong
        hairlineWindow: CelestinaDesignTokens.schemeDark.hairlineWindow
        hairlineCard: CelestinaDesignTokens.schemeDark.hairlineCard
        hairlineControl: CelestinaDesignTokens.schemeDark.hairlineControl
        hairlineControlHover: CelestinaDesignTokens.schemeDark.hairlineControlHover
        hairlineControlStrong: CelestinaDesignTokens.schemeDark.hairlineControlStrong
        hairlineControlStrongHover: CelestinaDesignTokens.schemeDark.hairlineControlStrongHover
        hairlineFloating: CelestinaDesignTokens.schemeDark.hairlineFloating
        accent: CelestinaDesignTokens.schemeDark.accent
        accentInk: CelestinaDesignTokens.schemeDark.accentInk
        accentLink: CelestinaDesignTokens.schemeDark.accentLink
        accentHover: CelestinaDesignTokens.schemeDark.accentHover
        accentPressed: CelestinaDesignTokens.schemeDark.accentPressed
        // Keyboard focus is an active state — the ring is the accent's lit tint.
        focusRing: CelestinaDesignTokens.schemeDark.focusRing
        danger: CelestinaDesignTokens.schemeDark.danger
        dangerInk: CelestinaDesignTokens.schemeDark.dangerInk
        dangerHover: CelestinaDesignTokens.schemeDark.dangerHover
        dangerPressed: CelestinaDesignTokens.schemeDark.dangerPressed
        success: CelestinaDesignTokens.schemeDark.success
        successInk: CelestinaDesignTokens.schemeDark.successInk
        warning: CelestinaDesignTokens.schemeDark.warning
        warningInk: CelestinaDesignTokens.schemeDark.warningInk
        codeComment: CelestinaDesignTokens.schemeDark.codeComment
        codeString: CelestinaDesignTokens.schemeDark.codeString
        codeNumber: CelestinaDesignTokens.schemeDark.codeNumber
        codeKeyword: CelestinaDesignTokens.schemeDark.codeKeyword
        scrim: CelestinaDesignTokens.schemeDark.scrim
        // State layers are translucent; actual work/group surfaces use the
        // opaque card/elevated roles through CelestinaSurface.
        surface: CelestinaDesignTokens.schemeDark.surface
        surfaceStrong: CelestinaDesignTokens.schemeDark.surfaceStrong
        // A pointer lift that is seen on the card: 5 % white was 1.1:1 there,
        // below any eye; 10 % is the step the guard enforces.
        surfaceHover: CelestinaDesignTokens.schemeDark.surfaceHover
        // A row or cell: grey under the pointer and under a press, the same
        // two steps in every list. Never the accent: that is selection.
        contentHover: CelestinaDesignTokens.schemeDark.contentHover
        pressedWash: CelestinaDesignTokens.schemeDark.pressedWash
        pieceHover: CelestinaDesignTokens.schemeDark.pieceHover
        piecePressed: CelestinaDesignTokens.schemeDark.piecePressed
        // Selection reads as a soft accent wash — the One UI "selected" language.
        surfaceSelected: CelestinaDesignTokens.schemeDark.surfaceSelected
        selectionMarquee: CelestinaDesignTokens.schemeDark.selectionMarquee
        inputFill: CelestinaDesignTokens.schemeDark.inputFill
        inputFillFocus: CelestinaDesignTokens.schemeDark.inputFillFocus
        inputBorder: CelestinaDesignTokens.schemeDark.inputBorder
        // The neutral control plate: a tonal button at rest, a switch track,
        // a disabled fill. `controlHover` is the lift the pointer gives it:
        // one visible step above the plate, never the same value; a press
        // drops `controlPressed` below the plate.
        controlFill: CelestinaDesignTokens.schemeDark.controlFill
        controlHover: CelestinaDesignTokens.schemeDark.controlHover
        controlPressed: CelestinaDesignTokens.schemeDark.controlPressed
        // A floating pill is a control plate (level 2) of the bar.
        pillFill: CelestinaDesignTokens.schemeDark.pillFill
        badgeFill: CelestinaDesignTokens.schemeDark.badgeFill
        // Current/selected row wash: accent-tinted (alpha nudged up — blue reads
        // lighter than the old white at the same opacity).
        badgeAccentFill: CelestinaDesignTokens.schemeDark.badgeAccentFill
        accentSoft: CelestinaDesignTokens.schemeDark.accentSoft
        accentSoftBorder: CelestinaDesignTokens.schemeDark.accentSoftBorder
        successSoft: CelestinaDesignTokens.schemeDark.successSoft
        swatchOutline: CelestinaDesignTokens.schemeDark.swatchOutline
        accentDisabledFill: CelestinaDesignTokens.schemeDark.accentDisabledFill
        accentDisabledInk: CelestinaDesignTokens.schemeDark.accentDisabledInk
        // Artwork is untrusted visual input. This floor keeps foreground text
        // readable even when a cover is almost white.
        mediaScrim: CelestinaDesignTokens.schemeDark.mediaScrim
        mediaScrimInk: CelestinaDesignTokens.schemeDark.mediaScrimInk
        mediaSurfaceStart: CelestinaDesignTokens.schemeDark.mediaSurfaceStart
        mediaSurfaceMid: CelestinaDesignTokens.schemeDark.mediaSurfaceMid
        mediaSurfaceEnd: CelestinaDesignTokens.schemeDark.mediaSurfaceEnd
        mediaSurfaceInk: CelestinaDesignTokens.schemeDark.mediaSurfaceInk
        mediaArtworkStart: CelestinaDesignTokens.schemeDark.mediaArtworkStart
        mediaArtworkMid: CelestinaDesignTokens.schemeDark.mediaArtworkMid
        mediaArtworkEnd: CelestinaDesignTokens.schemeDark.mediaArtworkEnd
        mediaArtworkInk: CelestinaDesignTokens.schemeDark.mediaArtworkInk
        mediaProgress: CelestinaDesignTokens.schemeDark.mediaProgress
        mediaProgressTrack: CelestinaDesignTokens.schemeDark.mediaProgressTrack
        // Icon ink stays within one cool family by default: vivid blue marks
        // content folders, silver-blue marks plain files, slate marks
        // navigation/sidebar chrome and cyan marks connected hardware.
        glyphDirectory: CelestinaDesignTokens.schemeDark.glyphDirectory
        glyphFile: CelestinaDesignTokens.schemeDark.glyphFile
        glyphSymlink: CelestinaDesignTokens.schemeDark.glyphSymlink
        glyphNavigation: CelestinaDesignTokens.schemeDark.glyphNavigation
        glyphDevice: CelestinaDesignTokens.schemeDark.glyphDevice
        glyphAccentBlue: CelestinaDesignTokens.schemeDark.glyphAccentBlue
        glyphAccentCyan: CelestinaDesignTokens.schemeDark.glyphAccentCyan
        glyphAccentGreen: CelestinaDesignTokens.schemeDark.glyphAccentGreen
        glyphAccentViolet: CelestinaDesignTokens.schemeDark.glyphAccentViolet
        glyphAccentCoral: CelestinaDesignTokens.schemeDark.glyphAccentCoral
        glyphAccentAmber: CelestinaDesignTokens.schemeDark.glyphAccentAmber
        favorite: CelestinaDesignTokens.schemeDark.favorite
        favoriteBadgeFill: CelestinaDesignTokens.schemeDark.favoriteBadgeFill
        // Danger banner re-tinted around the new danger red.
        dangerFill: CelestinaDesignTokens.schemeDark.dangerFill
        dangerBorder: CelestinaDesignTokens.schemeDark.dangerBorder
        dangerFillInk: CelestinaDesignTokens.schemeDark.dangerFillInk
        gradientStart: CelestinaDesignTokens.schemeDark.gradientStart
        gradientMid: CelestinaDesignTokens.schemeDark.gradientMid
        gradientEnd: CelestinaDesignTokens.schemeDark.gradientEnd
        // The floating material (level 3) as a body colour.
        panelTint: CelestinaDesignTokens.schemeDark.panelTint
        // The floating tint: graphite lifted at 0.80 over the blur. One value;
        // `glassTintStrong` survives as a name for GlassCard's Strong density
        // and paints the same material.
        glassTint: CelestinaDesignTokens.schemeDark.glassTint
        glassTintStrong: CelestinaDesignTokens.schemeDark.glassTintStrong
        // Wallpaper is untrusted visual input. Even with compositor blur the
        // tint must provide a contrast floor; the fallback is denser when the
        // host cannot arm blur at all.
        compositorGlassTint: CelestinaDesignTokens.schemeDark.compositorGlassTint
        compositorGlassFallback: CelestinaDesignTokens.schemeDark.compositorGlassFallback
        glassHighlight: CelestinaDesignTokens.schemeDark.glassHighlight
        shadow: CelestinaDesignTokens.schemeDark.shadow
    }

    // The active scheme — the single switch point. Bindings re-evaluate once if
    // this ever flips to a light scheme (verified cheap).
    readonly property ColorScheme scheme: schemeDark

    // ══ sys.* colours — flat, what apps consume ══════════════════════════════
    // The API shape is unchanged (`CelestinaTheme.canvas`); every value is just a
    // read of the active scheme.
    readonly property color canvas: scheme.canvas
    readonly property color canvasInk: scheme.canvasInk
    readonly property color card: scheme.card
    readonly property color cardInk: scheme.cardInk
    readonly property color elevated: scheme.elevated
    readonly property color elevatedInk: scheme.elevatedInk
    readonly property color text: scheme.text
    readonly property color textMuted: scheme.textMuted
    readonly property color textFaint: scheme.textFaint
    readonly property color textMutedFloating: scheme.textMutedFloating
    readonly property color divider: scheme.divider
    readonly property color dividerStrong: scheme.dividerStrong
    readonly property color hairlineWindow: scheme.hairlineWindow
    readonly property color hairlineCard: scheme.hairlineCard
    readonly property color hairlineControl: scheme.hairlineControl
    readonly property color hairlineControlHover: scheme.hairlineControlHover
    readonly property color hairlineControlStrong: scheme.hairlineControlStrong
    readonly property color hairlineControlStrongHover: scheme.hairlineControlStrongHover
    readonly property color hairlineFloating: scheme.hairlineFloating
    readonly property color accent: scheme.accent
    readonly property color accentInk: scheme.accentInk
    readonly property color accentLink: scheme.accentLink
    readonly property color accentHover: scheme.accentHover
    readonly property color accentPressed: scheme.accentPressed
    readonly property color focusRing: scheme.focusRing
    readonly property color danger: scheme.danger
    readonly property color dangerInk: scheme.dangerInk
    readonly property color dangerHover: scheme.dangerHover
    readonly property color dangerPressed: scheme.dangerPressed
    readonly property color success: scheme.success
    readonly property color successInk: scheme.successInk
    readonly property color warning: scheme.warning
    readonly property color warningInk: scheme.warningInk
    // Syntax colours, consumed by an editor surface over `inputFill`.
    readonly property color codeComment: scheme.codeComment
    readonly property color codeString: scheme.codeString
    readonly property color codeNumber: scheme.codeNumber
    readonly property color codeKeyword: scheme.codeKeyword
    readonly property color scrim: scheme.scrim
    readonly property color surface: scheme.surface
    readonly property color surfaceStrong: scheme.surfaceStrong
    readonly property color surfaceHover: scheme.surfaceHover
    readonly property color contentHover: wallpaperTone.a > 0
        ? Qt.alpha(wallpaperTone, CelestinaDesignTokens.tintRowHover)
        : scheme.contentHover
    readonly property color pressedWash: scheme.pressedWash
    readonly property color pieceHover: scheme.pieceHover
    readonly property color piecePressed: scheme.piecePressed
    readonly property color surfaceSelected: scheme.surfaceSelected
    readonly property color selectionMarquee: scheme.selectionMarquee
    readonly property color inputFill: scheme.inputFill
    readonly property color inputFillFocus: scheme.inputFillFocus
    readonly property color inputBorder: scheme.inputBorder
    readonly property color controlFill: scheme.controlFill
    readonly property color controlHover: wallpaperTone.a > 0
        ? Qt.alpha(wallpaperTone, CelestinaDesignTokens.tintControlHover)
        : scheme.controlHover
    readonly property color controlPressed: scheme.controlPressed
    readonly property color pillFill: scheme.pillFill
    readonly property color badgeFill: scheme.badgeFill
    readonly property color badgeAccentFill: scheme.badgeAccentFill
    readonly property color accentSoft: scheme.accentSoft
    readonly property color accentSoftBorder: scheme.accentSoftBorder
    readonly property color successSoft: scheme.successSoft
    readonly property color swatchOutline: scheme.swatchOutline
    readonly property color accentDisabledFill: scheme.accentDisabledFill
    readonly property color accentDisabledInk: scheme.accentDisabledInk
    readonly property color mediaScrim: scheme.mediaScrim
    readonly property color mediaScrimInk: scheme.mediaScrimInk
    readonly property color mediaSurfaceStart: scheme.mediaSurfaceStart
    readonly property color mediaSurfaceMid: scheme.mediaSurfaceMid
    readonly property color mediaSurfaceEnd: scheme.mediaSurfaceEnd
    readonly property color mediaSurfaceInk: scheme.mediaSurfaceInk
    readonly property color mediaArtworkStart: scheme.mediaArtworkStart
    readonly property color mediaArtworkMid: scheme.mediaArtworkMid
    readonly property color mediaArtworkEnd: scheme.mediaArtworkEnd
    readonly property color mediaArtworkInk: scheme.mediaArtworkInk
    readonly property color mediaProgress: scheme.mediaProgress
    readonly property color mediaProgressTrack: scheme.mediaProgressTrack
    readonly property color glyphDirectory: scheme.glyphDirectory
    readonly property color glyphSymlink: scheme.glyphSymlink
    readonly property color glyphFile: scheme.glyphFile
    readonly property color glyphNavigation: scheme.glyphNavigation
    readonly property color glyphDevice: scheme.glyphDevice
    readonly property color glyphAccentBlue: scheme.glyphAccentBlue
    readonly property color glyphAccentCyan: scheme.glyphAccentCyan
    readonly property color glyphAccentGreen: scheme.glyphAccentGreen
    readonly property color glyphAccentViolet: scheme.glyphAccentViolet
    readonly property color glyphAccentCoral: scheme.glyphAccentCoral
    readonly property color glyphAccentAmber: scheme.glyphAccentAmber
    readonly property color favorite: scheme.favorite
    readonly property color favoriteBadgeFill: scheme.favoriteBadgeFill
    readonly property color dangerFill: scheme.dangerFill
    readonly property color dangerBorder: scheme.dangerBorder
    readonly property color dangerFillInk: scheme.dangerFillInk
    readonly property color gradientStart: scheme.gradientStart
    readonly property color gradientMid: scheme.gradientMid
    readonly property color gradientEnd: scheme.gradientEnd
    readonly property color panelTint: scheme.panelTint
    readonly property color glassTint: scheme.glassTint
    readonly property color glassTintStrong: scheme.glassTintStrong
    readonly property color compositorGlassTint: scheme.compositorGlassTint
    readonly property color compositorGlassFallback: scheme.compositorGlassFallback
    readonly property color glassHighlight: scheme.glassHighlight
    readonly property color shadow: scheme.shadow
    // Compositing constants are scheme invariant; keeping them here prevents
    // visual implementations from spelling ad-hoc colour literals.
    readonly property color clear: CelestinaDesignTokens.compositingClear
    readonly property color opaqueMask: CelestinaDesignTokens.compositingOpaqueMask

    // The rank palette for share visualizations (treemap tiles, usage bars):
    // the entry at rank i paints usagePalette[i % 6]. Order is part of the
    // contract so neighbours never share a hue.
    readonly property var usagePalette: [
        glyphAccentBlue, glyphAccentViolet, glyphAccentCyan,
        glyphAccentGreen, glyphAccentAmber, glyphAccentCoral
    ]

    // How strongly a usage tile (treemap) fills with its rank colour. A tile is
    // a share at a glance, not a selection wash: at the accent's soft 0.14 the
    // six pastels sank into the black card and the map read as one grey field.
    // At 0.48 each hue is plainly itself while the light 11 px caption keeps
    // 4.5:1 on all six (amber, the lightest, measures 4.97:1 on the card).
    // Separate from `accentSoftOpacity`, which other surfaces keep at 0.14.
    readonly property real usageTileOpacity: CelestinaDesignTokens.opacityUsageTile

    // Stable keys are persisted by Siderita; colours remain tokens so a later
    // palette retune updates every customized item without rewriting config.
    readonly property var iconAccentKeys: [
        "blue", "cyan", "green", "violet", "coral", "amber"
    ]

    function iconAccentColor(key) {
        switch (key) {
        case "blue": return glyphAccentBlue
        case "cyan": return glyphAccentCyan
        case "green": return glyphAccentGreen
        case "violet": return glyphAccentViolet
        case "coral": return glyphAccentCoral
        case "amber": return glyphAccentAmber
        default: return clear
        }
    }

    function iconAccentLabel(key) {
        switch (key) {
        case "blue": return "Azul"
        case "cyan": return "Cian"
        case "green": return "Verde"
        case "violet": return "Violeta"
        case "coral": return "Coral"
        case "amber": return "Ámbar"
        default: return "Automático"
        }
    }

    // ── Typography ───────────────────────────────────────────────────────────
    // Geist and Geist Mono ship inside the module (celestina-style/fonts, OFL) so
    // the suite renders in its own typeface instead of whatever fontconfig
    // resolves. Geist is the interface face; Geist Mono is for code only.
    // Both are compiled into each app's qrc; where they are not (the shell's
    // output chooser imports the plain module at runtime), sansFamily degrades to
    // an empty family and Qt picks the application default — the same honest
    // fallback posture as fallbackIcon() — and monoFamily to "monospace".
    readonly property string fontBase: Qt.resolvedUrl(".").toString().startsWith("file:")
                                       ? Qt.resolvedUrl("fonts/")
                                       : "qrc:/qt/qml/CelestinaStyle/fonts/"
    readonly property FontLoader sansLoader: FontLoader {
        source: theme.fontBase + "Geist-Variable.ttf"
    }
    readonly property FontLoader monoLoader: FontLoader {
        source: theme.fontBase + "GeistMono-Variable.ttf"
    }
    readonly property string sansFamily: sansLoader.status === FontLoader.Ready
                                         ? sansLoader.name
                                         : ""
    readonly property string monoFamily: monoLoader.status === FontLoader.Ready
                                         ? monoLoader.name
                                         : "monospace"
    // OpenType tabular figures — equal-width digits for panel numerics that must
    // not jitter as values change (sizes, transfer counts). Bind into
    // Text.font.features on the numeric labels that need it.
    readonly property var fontFeaturesTabular: ({ "tnum": 1 })

    // The wallpaper's tone, a host input like `reducedMotion`; `clear` is
    // no tone. It tints a row and a tonal control under the pointer
    // (`contentHover`, `controlHover`) and no other fill: pressed fills stay
    // grey because buttons and rows share `pressedWash`.
    property color wallpaperTone: clear

    // Type roles (One UI: large, comfortable, semibold titles over heavy bolds).
    // Starting px; tuned per surface with screenshots in the visual phases.
    //
    // Text scale: host-controlled accessibility input, like `reducedMotion`.
    // Each application binds it once from the shared appearance file
    // (`~/.config/celestina/appearance.toml`, `celestina-settings`): 0.9, 1.0,
    // 1.15 or 1.3. It multiplies these nine type roles only; layout tokens,
    // `rowHeight` and radii never scale (DESIGN §5.4).
    property real textScale: 1.0
    // The unscaled bases; consumers read the scaled roles below.
    readonly property int fontMiniBase: CelestinaDesignTokens.typeMini
    readonly property int fontCaptionBase: CelestinaDesignTokens.typeCaption
    readonly property int fontRowSecondaryBase: CelestinaDesignTokens.typeRowSecondary
    readonly property int fontBodyBase: CelestinaDesignTokens.typeBody
    readonly property int fontRowTitleBase: CelestinaDesignTokens.typeRowTitle
    readonly property int fontTitleBase: CelestinaDesignTokens.typeTitle
    readonly property int fontHeaderCollapsedBase: CelestinaDesignTokens.typeHeaderCollapsed
    readonly property int fontHeaderExpandedBase: CelestinaDesignTokens.typeHeaderExpanded
    readonly property int fontDisplayBase: CelestinaDesignTokens.typeDisplay
    readonly property int fontMini: Math.round(fontMiniBase * textScale)
    readonly property int fontCaption: Math.round(fontCaptionBase * textScale)
    readonly property int fontRowSecondary: Math.round(fontRowSecondaryBase * textScale)       // list-row subtitle
    readonly property int fontBody: Math.round(fontBodyBase * textScale)                       // dialog/body text
    readonly property int fontRowTitle: Math.round(fontRowTitleBase * textScale)               // list-row title, dialog headings
    readonly property int fontTitle: Math.round(fontTitleBase * textScale)                     // dialog title (ready; S4 dialogs)
    readonly property int fontHeaderCollapsed: Math.round(fontHeaderCollapsedBase * textScale) // collapsed big header
    readonly property int fontHeaderExpanded: Math.round(fontHeaderExpandedBase * textScale)   // expanded big header (ready; CP4/S4)
    readonly property int fontDisplay: Math.round(fontDisplayBase * textScale)                 // display (ready)
    readonly property real sectionLetterSpacing: CelestinaDesignTokens.typeSectionLetterSpacing

    readonly property int weightRegular: Font.Normal    // 400 — body
    readonly property int weightMedium: Font.Medium     // 500 — kept until components settle to 400/600 (S4)
    readonly property int weightDemiBold: Font.DemiBold // 600 — titles

    // The window corner the compositor draws — Celestina's own
    // `geometry-corner-radius`, which is what a window in this session is
    // rounded by. It is not a radius to copy onto anything: it is the outer
    // curve that `concentricRadius` measures inwards from.
    readonly property int radiusWindow: CelestinaDesignTokens.radiusWindow
    readonly property int radiusPill: CelestinaDesignTokens.radiusPill  // full capsule

    // ── Radius scale ───────────────────────────────────────────────────────────
    // The desktop ladder (spec 2026-09-30 §3.2). Nested corners are concentric
    // by construction: a radiusLg card inset spaceCardInset holds radiusMd rows
    // (12 + 8 = 20); a radiusMd row or tile inset spaceXs holds radiusSm
    // thumbnails (8 + 4 = 12). `cornerInset` is the least a glyph or text may
    // sit from a corner without the arc clipping it.
    readonly property int radiusNone: CelestinaDesignTokens.radiusNone  // edge-to-edge surfaces with no exposed corner
    readonly property int radiusXs: CelestinaDesignTokens.radiusXs  // selection marquee / tiny indicators
    readonly property int radiusSm: CelestinaDesignTokens.radiusSm  // chips, thumbnails, small indicators
    readonly property int radiusMd: CelestinaDesignTokens.radiusMd  // rows, tiles, content surfaces
    readonly property int radiusButton: CelestinaDesignTokens.radiusButton  // text buttons (dialogs only)
    readonly property int radiusLg: CelestinaDesignTokens.radiusLg  // grouped cards, sidebars, dialogs, menus
    readonly property int radiusInput: radiusMd  // multi-line input areas; a single-line field is a pill (CelestinaTextField)

    // The gap every first-level box keeps from the window edge: the sidebar,
    // the item-info box and the content box alike. One number, because boxes
    // that share an edge have to share the distance to it — the content box
    // used to sit 8 px further in and 12 px higher, which is why it lined up
    // with nothing.
    readonly property int windowMargin: CelestinaDesignTokens.sizeWindowMargin

    // The radius a box takes when it sits inside the window.
    //
    // Concentricity only applies while the window's corner still reaches the
    // box: two rounded rectangles look parallel when the inner radius is the
    // outer one minus the gap, and that is what a box tucked against the edge
    // needs. Once the gap is as wide as the window's own corner, the curves no
    // longer relate at all — the box is out in the open — and the honest answer
    // is the radius its role gives it, which is also what its siblings use.
    //
    // Getting this wrong is visible: a content box at 14 px from the edge was
    // given 14 − 8, so it sat among panels rounded to 26 looking like a
    // different design.
    function nestedRadius(inset, own) {
        return inset >= radiusWindow ? own : Math.max(radiusXs, radiusWindow - inset)
    }

    // The horizontal reach of a circular corner at the height where a
    // cap-height glyph starts: r(1 - 1/sqrt 2) ≈ 0.29 r, rounded up. Text or
    // a glyph closer than this to a corner is clipped by the arc. The radius
    // guard (scripts/radius_contract.py) computes the same value.
    function cornerInset(radius) {
        return Math.ceil(radius * 0.3)
    }

    // ── Spacing scale (4-based) ──────────────────────────────────────────────
    readonly property int spaceXs: CelestinaDesignTokens.spacingXs
    readonly property int spaceSm: CelestinaDesignTokens.spacingSm
    readonly property int spaceMd: CelestinaDesignTokens.spacingMd
    readonly property int spaceLg: CelestinaDesignTokens.spacingLg
    readonly property int spaceXl: CelestinaDesignTokens.spacingXl
    readonly property int space2xl: CelestinaDesignTokens.spacingXxl
    readonly property int space3xl: CelestinaDesignTokens.spacingXxxl
    // Between sibling cards, and from a card's edge to its rows or tiles.
    readonly property int spaceCardGap: CelestinaDesignTokens.spacingCardGap
    readonly property int spaceCardInset: CelestinaDesignTokens.spacingCardInset

    // ── Control metrics ──────────────────────────────────────────────────────
    readonly property int controlHeightXs: CelestinaDesignTokens.sizeControlHeightXs
    readonly property int controlHeightSm: CelestinaDesignTokens.sizeControlHeightSm
    readonly property int controlHeight: CelestinaDesignTokens.sizeControlHeight
    readonly property int controlHeightLg: CelestinaDesignTokens.sizeControlHeightLg
    readonly property int controlHeightXl: CelestinaDesignTokens.sizeControlHeightXl
    readonly property int rowHeight: CelestinaDesignTokens.spacingRowHeight
    readonly property int rowHeightLg: CelestinaDesignTokens.sizeRowHeightLg
    readonly property int glyphTile: CelestinaDesignTokens.sizeGlyphTile
    readonly property int glyphTileLg: CelestinaDesignTokens.sizeGlyphTileLg
    readonly property int iconSm: CelestinaDesignTokens.iconSm
    readonly property int iconMd: CelestinaDesignTokens.iconMd
    readonly property int iconLg: CelestinaDesignTokens.iconLg  // navigation glyphs: sidebar rows, segments
    // The fixed top bar every application wears, and the segmented control
    // that sits in its leading slot with spaceSm of air above and below.
    readonly property int topBarHeight: CelestinaDesignTokens.spacingTopBarHeight
    readonly property int compSegmentHeight: CelestinaDesignTokens.controlSegmentHeight
    readonly property int borderHairline: CelestinaDesignTokens.borderHairline
    readonly property int borderFocus: CelestinaDesignTokens.borderFocus
    readonly property real disabledOpacity: CelestinaDesignTokens.opacityDisabled
    readonly property real disabledContentOpacity: CelestinaDesignTokens.opacityDisabledContent
    // A disabled shape (a slider's fill and handle): the secondary tone at the
    // disabled opacity, so it does not read as a live neutral control.
    readonly property color disabledShape: withAlpha(textFaint, disabledOpacity)
    readonly property real unavailableContentOpacity: CelestinaDesignTokens.opacityUnavailableContent
    readonly property real missingContentOpacity: CelestinaDesignTokens.opacityMissingContent
    readonly property real draggedContentOpacity: CelestinaDesignTokens.opacityDraggedContent
    readonly property real mutedContentOpacity: CelestinaDesignTokens.opacityMutedContent
    readonly property real decorationOpacitySoft: CelestinaDesignTokens.opacityDecorationSoft
    readonly property real decorationOpacityStrong: CelestinaDesignTokens.opacityDecorationStrong

    // ── Motion ─────────────────────────────────────────────────────────────────
    // Host-controlled accessibility input. Consumers must bind this once from
    // their settings/platform adapter; every new animation provides a static
    // or fade-only route when it is true.
    property bool reducedMotion: false
    // Duration ladder (DESIGN §6.7): dialogs/quick 100, normal 200, expressive
    // 350, hard ceiling 500. The bezier tokens are the One UI curves, ready for
    // S2's motion retune (recoil, opacity→linear, bezier adoption); S1 keeps the
    // existing enum easing so the motion delta stays at "small".
    readonly property int motionFast: CelestinaDesignTokens.motionFast
    readonly property int motionNormal: CelestinaDesignTokens.motionNormal
    readonly property int motionSlow: CelestinaDesignTokens.motionSlow
    readonly property int motionCeiling: CelestinaDesignTokens.motionCeiling
    // Press recoil (DESIGN §2): the control sinks to this scale on press in
    // `motionFast` and settles back in `motionSlow`. A consumer applies it to a
    // control's fill and content, never to the hit box, so the pointer's
    // target does not shrink under the finger that is on it.
    readonly property real pressRecoilScale: CelestinaDesignTokens.motionPressScale
    // A row or cell is wide and sits among its siblings; the full button
    // recoil would make it lurch. Its plate sinks by less.
    readonly property real rowRecoilScale: CelestinaDesignTokens.motionRowRecoilScale
    // The universal departure. Every surface leaves the same way — shrinking
    // into the screen while it fades, on this one clock with `easeStandard`
    // and this one depth — whether it is a menu closing, a display's card
    // receding or the toast block retiring. The value mirrors the host's
    // closing beat in softclose.h (which deliberately has no engine in
    // reach); change them together. Before these tokens each family had its
    // own exit — the menus at 100 ms to 0.92 under a second 150 ms window
    // fade, the quiet surfaces at 200 ms to 0.88 — and the author read the
    // drift as every close looking subtly unlike the others.
    readonly property int motionExit: CelestinaDesignTokens.motionExit
    readonly property real exitShrink: CelestinaDesignTokens.motionExitShrink
    // How long a drag must rest on a folder before it springs open. Long enough
    // that crossing one on the way somewhere else never opens it, short enough
    // that deliberately waiting does not feel broken.
    readonly property int springDelay: CelestinaDesignTokens.motionSpringDelay

    // The official One UI curve (fast start, long settle) and its two sine
    // variants, as bezier control points for `easing.bezierCurve`. Ready for S2;
    // consume with `easing.type: Easing.Bezier; easing.bezierCurve: easeOneUi`.
    readonly property var easeOneUi: CelestinaDesignTokens.motionCurveStandard
    readonly property var easeSineInOut80: CelestinaDesignTokens.motionCurveSineInOut80
    readonly property var easeSineInOut90: CelestinaDesignTokens.motionCurveSineInOut90

    // Enum easing vocabulary in use today (retuned to the bezier curves in S2).
    // easeEmphasized is the One UI "settle" (mild overshoot) on popup reveals.
    readonly property int easeStandard: Easing.OutCubic
    readonly property int easeDecelerate: Easing.OutQuint
    readonly property int easeEmphasized: Easing.OutBack
    readonly property int easeExit: Easing.InCubic
    readonly property real overshoot: CelestinaDesignTokens.motionOvershoot

    // ── Glass parameters (scalars) ─────────────────────────────────────────────
    // The Haze recipe (spec 2026-09-30 §3.1): a 20 dp blur is a Gaussian of
    // σ ≈ 12 px, the capture is sampled at full resolution so the downsample no
    // longer widens it, and there is no desaturation. `glassBlurMax` is
    // calibrated against the σ = 12 reference the gallery renders with
    // scripts/glass-reference.py; the value below is the one recorded in the
    // 2026-09-30 evidence.
    readonly property real glassBlur: CelestinaDesignTokens.glassBlur
    readonly property int glassBlurMax: CelestinaDesignTokens.glassBlurMax
    readonly property real glassBlurMultiplier: CelestinaDesignTokens.glassBlurMultiplier
    readonly property real glassSaturation: CelestinaDesignTokens.glassSaturation
    readonly property real glassSampleScale: CelestinaDesignTokens.glassSampleScale

    // Ambient light: a blurred copy of the content lighting the space around
    // it. Both values pull it back from the picture it sits behind — at full
    // strength the light competes with the thing it is meant to frame, and the
    // desaturation keeps a vivid photograph from washing the room in one hue.
    readonly property real ambientBrightness: CelestinaDesignTokens.ambientBrightness
    readonly property real ambientSaturation: CelestinaDesignTokens.ambientSaturation
    readonly property int glassSampleMargin:
            Math.ceil(glassBlurMax * (1 + glassBlurMultiplier))
    // Haze's grain alpha: 0, no surface shows grain (DESIGN §5.3).
    readonly property real glassNoiseOpacity: CelestinaDesignTokens.hazeGrain
    // The canvas pane's grain alpha: 0 as well.
    readonly property real glassCanvasNoiseOpacity: CelestinaDesignTokens.glassCanvasNoiseOpacity
    // What Haze paints when it cannot blur: the opaque background colour.
    readonly property color glassFallback: canvas
    // Opt-in semantic strengths for compositor-backed shell surfaces. Samsung
    // does not publish numeric One UI 8.5 glass opacities; the content value is
    // measured from the supplied reference crop (roughly 0.63 neutral dim),
    // while the veil remains only an organizing trace. GlassSurface applies
    // each value to tint and noise as one material.
    readonly property real glassContentSurfaceStrength: CelestinaDesignTokens.hazeContentStrength
    readonly property real glassContextualVeilStrength: CelestinaDesignTokens.hazeVeilStrength

    // ── Elevation (scalars) ──────────────────────────────────────────────────
    // The L2 drop shadow (RectangularShadow) under floating layers. Soft, large
    // blur, low opacity, little offset — "must not suggest 3D depth" (§2). The
    // colour is `shadow` in the scheme; on near-black the shadow is a faint halo.
    readonly property int shadowBlur: CelestinaDesignTokens.shadowBlur
    readonly property int shadowSpread: CelestinaDesignTokens.shadowSpread
    readonly property int shadowOffsetY: CelestinaDesignTokens.shadowOffsetY
    // The L2 shadow is TWO layers, the way macOS draws its control centre:
    // a tight contact shadow that seats the card, and a wide ambient wash
    // so faint it only reads as depth — never as a dark frame, whatever the
    // wallpaper's luminance. One heavy layer could not do both: strong
    // enough to seat the card on white it framed everything in smoke.
    // Measured off the author's own macOS screenshots (control centre open
    // vs closed, same scene): the "shadow" macOS radiates is NOT a drop
    // shadow at all — the sky far from the panel darkens exactly as much
    // as the pixels beside it. It is a FULL-SCREEN scrim of ~20 % black
    // (`backdropDim` below, drawn by the surface field), and the cards
    // themselves cast almost nothing. These two layers are that almost
    // nothing: a contact line and a whisper of ambient.
    readonly property int shadowContactBlur: CelestinaDesignTokens.shadowContactBlur
    readonly property int shadowContactOffsetY: CelestinaDesignTokens.shadowContactOffsetY
    readonly property color shadowContact: CelestinaDesignTokens.shadowContact
    readonly property int shadowAmbientBlur: CelestinaDesignTokens.shadowAmbientBlur
    readonly property int shadowAmbientOffsetY: CelestinaDesignTokens.shadowAmbientOffsetY
    readonly property int shadowAmbientSpread: CelestinaDesignTokens.shadowAmbientSpread
    readonly property color shadowAmbient: CelestinaDesignTokens.shadowAmbient
    // The scrim an open contextual surface lays over the whole output,
    // bar included.
    readonly property color backdropDim: CelestinaDesignTokens.backdropDim

    // ── Component knobs (comp.*) ───────────────────────────────────────────────
    // Stable component anatomy belongs here; page placement and responsive
    // geometry stay with each screen. This is the QML equivalent of shared
    // component variables, without turning every coordinate into a token.
    readonly property int compButtonPaddingHorizontal: CelestinaDesignTokens.controlButtonPaddingHorizontal
    readonly property int compTextFieldPaddingHorizontal: CelestinaDesignTokens.controlTextFieldPaddingHorizontal
    readonly property int compSwitchTrackWidth: CelestinaDesignTokens.controlSwitchTrackWidth
    readonly property int compSwitchTrackHeight: CelestinaDesignTokens.controlSwitchTrackHeight
    readonly property int compSwitchThumbSize: CelestinaDesignTokens.controlSwitchThumbSize
    readonly property int compSwitchThumbInset: CelestinaDesignTokens.controlSwitchThumbInset
    readonly property int compCheckboxIndicatorSize: CelestinaDesignTokens.controlCheckboxIndicatorSize
    readonly property int compLinearTrackHeight: CelestinaDesignTokens.controlLinearTrackHeight
    readonly property int compSliderHandleSize: CelestinaDesignTokens.controlSliderHandleSize
    readonly property int compStatusIndicatorSize: CelestinaDesignTokens.controlStatusIndicatorSize
    readonly property int compDragIndicatorHeight: CelestinaDesignTokens.controlDragIndicatorHeight
    readonly property int compSelectionIndicatorWidth: CelestinaDesignTokens.controlSelectionIndicatorWidth
    readonly property int compSelectionIndicatorHeight: CelestinaDesignTokens.controlSelectionIndicatorHeight
    readonly property int compMenuWidth: CelestinaDesignTokens.controlMenuWidth
    readonly property int compMenuPadding: CelestinaDesignTokens.controlMenuPadding
    readonly property int compMenuMargins: CelestinaDesignTokens.controlMenuMargins
    // A menu row's colour swatch: the disc, and the slash an automatic
    // (no colour chosen) swatch draws across it.
    readonly property int compMenuSwatchSize: CelestinaDesignTokens.controlMenuSwatchSize
    readonly property int compMenuSwatchSlash: CelestinaDesignTokens.controlMenuSwatchSlash
    // Edge-attached glass scales only its vertical travel from the stable menu
    // width. The owner span, body landing and elastic tension depend on real
    // shell placement geometry and deliberately remain with that host.
    readonly property real compEdgeAttachmentGapRatio: CelestinaDesignTokens.controlEdgeAttachmentGapRatio
    readonly property int compEdgeAttachmentGapMin: CelestinaDesignTokens.controlEdgeAttachmentGapMin
    readonly property int compEdgeAttachmentGapMax: CelestinaDesignTokens.controlEdgeAttachmentGapMax
    // Shared inset/gap for chrome floating inside a rounded content surface.
    // Keeping these semantic avoids each screen rebuilding the same 12/8 map.
    readonly property int compFloatingInset: spaceMd
    readonly property int compFloatingGap: spaceSm
    // A discrete mouse-wheel notch advances two standard rows. Touchpads keep
    // their native pixel delta and do not consume this metric.
    readonly property int compWheelStep: rowHeight * 2
    // How quickly wheel scrolling (CelestinaWheelScroll) closes on its
    // destination: every frame covers 1 - exp(-frame / wheelFollowMs) of the
    // remaining distance, so a notch moves on the next frame, is 90 % there in
    // about 60 ms and has no tail, and a burst of notches adds up exactly.
    readonly property int wheelFollowMs: CelestinaDesignTokens.motionWheelFollow

    // Compatibility entry point for controls that expose `icon.source`.
    // Resolution itself belongs to the closed Lucide catalogue.
    function fallbackIcon(name) {
        return CelestinaIcons.source(name, "file")
    }
}
