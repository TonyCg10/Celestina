import QtQuick
import QtQuick.Window
import QtTest
import CelestinaStyle

TestCase {
    id: testCase

    name: "GlassSurface"
    when: testWindow.visible

    Window {
        id: testWindow

        width: 360
        height: 240
        visible: true

        Rectangle {
            id: backdrop

            anchors.fill: parent
            color: CelestinaTheme.canvas
        }

        GlassSurface {
            id: capturedGlass

            width: 120
            height: 80
            backdropSource: backdrop
        }

        GlassSurface {
            id: externalGlass

            x: 140
            width: 120
            height: 80
            backdropMode: GlassSurface.ExternalBackdrop
            externalBackdropReady: true
            materialTint: CelestinaTheme.glassHighlight
            materialOpacity: CelestinaTheme.decorationOpacitySoft / 2
        }

        GlassSurface {
            id: contentGlass

            y: 100
            width: 120
            height: 80
            backdropMode: GlassSurface.ExternalBackdrop
            externalBackdropReady: true
            captureEnabled: false
            materialRole: GlassSurface.ContentSurface
        }

        GlassSurface {
            id: contextualGlass

            x: 140
            y: 100
            width: 120
            height: 80
            backdropMode: GlassSurface.ExternalBackdrop
            externalBackdropReady: true
            captureEnabled: false
            materialRole: GlassSurface.ContextualVeil
        }

        GlassSurface {
            id: silhouetteGlass

            x: 280
            width: 72
            height: 80
            backdropMode: GlassSurface.ExternalBackdrop
            externalBackdropReady: true
            captureEnabled: false
            elevation: 0
            silhouettePath: "M 24 0 L 48 0 C 48 12 60 14 60 24 "
                            + "L 60 68 Q 60 80 48 80 L 24 80 "
                            + "Q 12 80 12 68 L 12 24 C 12 14 24 12 24 0 Z"
            silhouetteEdgePath: "M 48 0 C 48 12 60 14 60 24 "
                                + "L 60 68 Q 60 80 48 80 L 24 80 "
                                + "Q 12 80 12 68 L 12 24 C 12 14 24 12 24 0"
        }
    }

    function init() {
        capturedGlass.captureEnabled = true
        capturedGlass.density = GlassSurface.Regular
        externalGlass.externalBackdropReady = true
        contentGlass.externalBackdropReady = true
        contextualGlass.externalBackdropReady = true
        silhouetteGlass.materialRole = GlassSurface.StandardMaterial
    }

    function test_in_scene_mode_owns_the_capture() {
        compare(capturedGlass.backdropMode, GlassSurface.InSceneCapture)
        verify(capturedGlass.captureActive)
        verify(capturedGlass.active)

        capturedGlass.captureEnabled = false
        verify(!capturedGlass.captureActive)
        verify(!capturedGlass.active)
    }

    function test_external_mode_never_starts_a_qml_capture() {
        compare(externalGlass.backdropSource, null)
        compare(externalGlass.backdropMode, GlassSurface.ExternalBackdrop)
        verify(externalGlass.active)
        verify(!externalGlass.captureActive)
        compare(externalGlass.materialTint, CelestinaTheme.glassHighlight)
        compare(externalGlass.materialOpacity,
                CelestinaTheme.decorationOpacitySoft / 2)
    }

    function test_external_mode_has_an_explicit_fallback_state() {
        externalGlass.externalBackdropReady = false
        verify(!externalGlass.active)
        verify(!externalGlass.captureActive)
    }

    function findByObjectName(item, name) {
        if (item.objectName === name)
            return item

        for (let index = 0; index < item.children.length; ++index) {
            const found = findByObjectName(item.children[index], name)
            if (found)
                return found
        }
        return null
    }

    function test_semantic_roles_keep_their_strength_without_edge_layers() {
        compare(externalGlass.materialRole, GlassSurface.StandardMaterial)
        compare(externalGlass.materialStrength, 1)

        compare(contentGlass.materialRole, GlassSurface.ContentSurface)
        compare(contentGlass.materialTint, CelestinaTheme.canvas)
        compare(contentGlass.materialStrength,
                CelestinaTheme.glassContentSurfaceStrength)

        compare(contextualGlass.materialRole, GlassSurface.ContextualVeil)
        compare(contextualGlass.materialTint, CelestinaTheme.glassHighlight)
        compare(contextualGlass.materialStrength,
                CelestinaTheme.glassContextualVeilStrength)
        verify(contextualGlass.materialStrength < contentGlass.materialStrength)

        compare(contentGlass.captureActive, false)
        compare(contextualGlass.captureActive, false)
        compare(contentGlass.elevation, 0)
        compare(contextualGlass.elevation, 0)
        verify(!findByObjectName(contentGlass, "celestina-glass-shadow").visible)
        verify(!findByObjectName(contextualGlass, "celestina-glass-shadow").visible)

        const contentTint = findByObjectName(
            contentGlass, "celestina-glass-material-tint")
        const contextualTint = findByObjectName(
            contextualGlass, "celestina-glass-material-tint")
        verify(contentTint)
        verify(contextualTint)
        compare(contentTint.opacity,
                CelestinaTheme.glassContentSurfaceStrength)
        compare(contextualTint.opacity,
                CelestinaTheme.glassContextualVeilStrength)

        // Haze has no outline and no lit edge; neither does any role now.
        for (const surface of [externalGlass, contentGlass, contextualGlass]) {
            compare(findByObjectName(surface, "celestina-glass-outline"), null)
            compare(findByObjectName(surface, "celestina-glass-lit-edge"), null)
        }
    }

    function test_no_surface_paints_grain() {
        compare(CelestinaTheme.glassNoiseOpacity, 0)
        for (const surface of [capturedGlass, externalGlass, contentGlass,
                               contextualGlass, silhouetteGlass]) {
            compare(findByObjectName(surface, "celestina-glass-noise"), null)
            compare(findByObjectName(surface, "celestina-glass-noise-mask"), null)
        }
    }

    // A floating surface is level 3: a 1 px stroke inside the shape, in the
    // floating hairline role, over the tint and under the content.
    function test_floating_surface_wears_the_floating_hairline() {
        const hairline = findByObjectName(capturedGlass, "celestina-glass-hairline")
        const tint = findByObjectName(capturedGlass, "celestina-glass-material-tint")
        verify(hairline && tint)
        verify(hairline.visible)
        compare(hairline.border.width, 1)
        compare(hairline.border.width, CelestinaTheme.borderHairline)
        verify(Qt.colorEqual(hairline.border.color, CelestinaTheme.hairlineFloating))
        verify(Qt.colorEqual(hairline.color, CelestinaTheme.clear))
        compare(hairline.radius, capturedGlass.cornerRadius)
        compare(hairline.parent, tint.parent)
        const siblings = tint.parent.children
        let tintIndex = -1
        let hairlineIndex = -1
        for (let index = 0; index < siblings.length; ++index) {
            if (siblings[index] === tint) tintIndex = index
            if (siblings[index] === hairline) hairlineIndex = index
        }
        verify(tintIndex >= 0 && hairlineIndex > tintIndex,
               "the hairline lies over the tint")
    }

    function test_another_levels_material_and_a_silhouette_wear_no_hairline() {
        verify(!findByObjectName(
                   contentGlass, "celestina-glass-hairline").visible)
        verify(!findByObjectName(
                   contextualGlass, "celestina-glass-hairline").visible)
        verify(!findByObjectName(
                   silhouetteGlass, "celestina-glass-hairline").visible)
    }

    function test_fallback_is_the_opaque_canvas() {
        capturedGlass.captureEnabled = false
        verify(!capturedGlass.active)
        const tint = findByObjectName(capturedGlass, "celestina-glass-material-tint")
        compare(tint.color, CelestinaTheme.glassFallback)
        compare(tint.opacity, 1)
        compare(CelestinaTheme.glassFallback, CelestinaTheme.canvas)
    }

    function test_strong_density_paints_the_same_material() {
        compare(CelestinaTheme.glassTintStrong, CelestinaTheme.glassTint)
        capturedGlass.density = GlassSurface.Strong
        compare(capturedGlass.materialTint, CelestinaTheme.glassTint)
    }

    function test_silhouette_is_opt_in_and_keeps_the_semantic_material() {
        compare(capturedGlass.silhouettePath, "")
        verify(!capturedGlass.usesSilhouette)
        verify(silhouetteGlass.usesSilhouette)
        compare(silhouetteGlass.effectiveSilhouetteEdgePath,
                silhouetteGlass.silhouetteEdgePath)
        verify(findByObjectName(
                   silhouetteGlass,
                   "celestina-glass-silhouette-base").visible)
        const silhouetteTint = findByObjectName(
            silhouetteGlass, "celestina-glass-silhouette-material-tint")
        verify(silhouetteTint.visible)
        compare(silhouetteTint.opacity, silhouetteGlass.materialStrength)
        compare(findByObjectName(
                    silhouetteGlass, "celestina-glass-silhouette-outline"), null)
        compare(findByObjectName(
                    silhouetteGlass, "celestina-glass-silhouette-lit-edge"), null)
        verify(!findByObjectName(
                   silhouetteGlass,
                   "celestina-glass-shadow").visible)

        silhouetteGlass.materialRole = GlassSurface.ContextualVeil
        verify(silhouetteTint.visible)
        compare(silhouetteTint.opacity,
                CelestinaTheme.glassContextualVeilStrength)
    }
}
