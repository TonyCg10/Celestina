import QtQuick
import QtQuick.Controls
import CelestinaStyle

// ─── Gallery ──────────────────────────────────────────────────────────────────
// The style's living review surface (DESIGN §7): every token, control and glass
// surface on one scrollable screen, so a change is seen whole and a regression
// shows here before it reaches an app. Dev-only — run it with the plain QML
// runtime, never shipped:
//
//   celestina-style/gallery/run.sh          (offscreen PNG or a real window)
//
// Glass and shadow need a real GPU session; the rest renders offscreen.
// ──────────────────────────────────────────────────────────────────────────────
Window {
    id: win
    width: 940
    height: 1180
    visible: true
    color: CelestinaTheme.canvas
    title: "CelestinaStyle — Gallery"

    // The gallery loads Geist by file path; a compiled app gets it from its qrc.
    FontLoader {
        id: geist
        source: Qt.resolvedUrl("../fonts/Geist-Variable.ttf")
    }
    readonly property string sans: geist.status === FontLoader.Ready ? geist.name : CelestinaTheme.sansFamily

    CelestinaBackdrop {
        anchors.fill: parent
    }

    component Section: Column {
        property string heading: ""
        width: sheet.width
        spacing: CelestinaTheme.spaceMd
        CelestinaSectionLabel {
            text: parent.heading
            font.family: win.sans
        }
    }

    Flickable {
        id: flick
        anchors.fill: parent
        contentWidth: width
        contentHeight: sheet.implicitHeight + 80
        clip: true

        Column {
            id: sheet
            x: 32
            y: 32
            width: win.width - 64
            spacing: 34

            Text {
                text: "CelestinaStyle"
                color: CelestinaTheme.text
                font.family: win.sans
                font.pixelSize: CelestinaTheme.fontDisplay
                font.weight: CelestinaTheme.weightDemiBold
            }

            // ── Surface → ink pairs ────────────────────────────────────────
            Section {
                heading: "SURFACE → INK"
                Grid {
                    columns: 4
                    spacing: 12
                    Repeater {
                        model: [
                            { s: CelestinaTheme.canvas,     i: CelestinaTheme.canvasInk,     n: "canvas" },
                            { s: CelestinaTheme.card,       i: CelestinaTheme.cardInk,       n: "card" },
                            { s: CelestinaTheme.elevated,   i: CelestinaTheme.elevatedInk,   n: "elevated" },
                            { s: CelestinaTheme.accent,     i: CelestinaTheme.accentInk,     n: "accent" },
                            { s: CelestinaTheme.danger,     i: CelestinaTheme.dangerInk,     n: "danger" },
                            { s: CelestinaTheme.success,    i: CelestinaTheme.successInk,    n: "success" },
                            { s: CelestinaTheme.warning,    i: CelestinaTheme.warningInk,    n: "warning" },
                            { s: CelestinaTheme.dangerFill, i: CelestinaTheme.dangerFillInk, n: "dangerFill" }
                        ]
                        Rectangle {
                            width: 200; height: 66
                            radius: CelestinaTheme.radiusSm
                            color: modelData.s
                            border.width: CelestinaTheme.borderHairline; border.color: CelestinaTheme.divider
                            Column {
                                anchors.centerIn: parent; spacing: 1
                                Text { text: "Aa 0123"; color: modelData.i; font.family: win.sans; font.pixelSize: CelestinaTheme.iconSm; font.weight: CelestinaTheme.weightDemiBold; anchors.horizontalCenter: parent.horizontalCenter }
                                Text { text: modelData.n; color: modelData.i; font.family: win.sans; font.pixelSize: CelestinaTheme.fontMini; anchors.horizontalCenter: parent.horizontalCenter }
                            }
                        }
                    }
                }
            }

            Section {
                heading: "SEMANTIC SURFACES — LEVEL 1 CARD, LEVEL 2 PLATE"
                Row {
                    spacing: 12
                    Repeater {
                        model: [
                            { role: CelestinaSurface.Panel, name: "Panel" },
                            { role: CelestinaSurface.Grouped, name: "Grouped" },
                            { role: CelestinaSurface.Content, name: "Content" },
                            { role: CelestinaSurface.Tonal, name: "Tonal" },
                            { role: CelestinaSurface.Elevated, name: "Elevated" },
                            { role: CelestinaSurface.Selected, name: "Selected" }
                        ]
                        CelestinaSurface {
                            id: surfaceSpec
                            width: 130
                            height: 72
                            role: modelData.role
                            Text {
                                anchors.centerIn: parent
                                text: modelData.name
                                color: surfaceSpec.ink
                                font.family: win.sans
                                font.pixelSize: CelestinaTheme.fontBody
                            }
                        }
                    }
                }
            }

            // ── Typography ─────────────────────────────────────────────────
            Section {
                heading: "TYPE ROLES"
                Column {
                    spacing: 6
                    Text { text: "display 34"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontDisplay; font.weight: CelestinaTheme.weightDemiBold }
                    Text { text: "headerExpanded 30"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontHeaderExpanded; font.weight: CelestinaTheme.weightDemiBold }
                    Text { text: "headerCollapsed 20 · title 17"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontHeaderCollapsed; font.weight: CelestinaTheme.weightDemiBold }
                    Text { text: "rowTitle 15 medium — Documentos"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontRowTitle; font.weight: CelestinaTheme.weightMedium }
                    Text { text: "body 13 — the quick brown fox jumps over the lazy dog"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontBody }
                    Text { text: "rowSecondary 12 · caption 11 · mini 10 — 0123456789"; color: CelestinaTheme.textMuted; font.family: win.sans; font.pixelSize: CelestinaTheme.fontRowSecondary; font.features: CelestinaTheme.fontFeaturesTabular }
                }
            }

            // ── Buttons ────────────────────────────────────────────────────
            Section {
                heading: "BUTTONS"
                Row {
                    spacing: 14
                    CelestinaButton { text: "Cancelar" }
                    CelestinaButton { text: "Guardar"; role: CelestinaButton.Primary }
                    CelestinaButton { text: "Vaciar papelera"; role: CelestinaButton.Destructive }
                    CelestinaButton { text: "Sólo texto"; role: CelestinaButton.Ghost }
                    CelestinaButton { text: "Desactivado"; enabled: false }
                    CelestinaIconButton {
                        iconName: "settings"
                        fallbackIcon: "settings"
                        helpText: "Ajustes"
                    }
                    CelestinaIconButton {
                        density: CelestinaButton.Regular
                        role: CelestinaButton.Primary
                        iconName: ""
                        fallbackIcon: "media-play"
                        helpText: "Icono cuadrado"
                    }
                    CelestinaButton {
                        text: "Abrir modal"
                        onClicked: modalSpecimen.shown = true
                    }
                }
                // Icon-first actions: a checkable glyph reads as Selected while
                // it is on, a capsule groups a few glyphs into one control-shaped
                // surface, and every one of them sinks on press.
                Row {
                    spacing: 14
                    CelestinaIconButton {
                        checkable: true
                        checked: true
                        iconName: "eye"
                        helpText: "Conmutador activo"
                    }
                    CelestinaIconButton {
                        checkable: true
                        role: CelestinaButton.Ghost
                        iconName: "eye-off"
                        helpText: "Conmutador en reposo"
                    }
                    CelestinaCapsule {
                        CelestinaIconButton { role: CelestinaButton.Ghost; iconName: "view-sort-ascending"; helpText: "Ascendente" }
                        CelestinaIconButton { role: CelestinaButton.Ghost; iconName: "view-sort-descending"; helpText: "Descendente" }
                    }
                    CelestinaCapsule {
                        CelestinaIconButton { role: CelestinaButton.Ghost; iconName: "view-grid"; checkable: true; checked: true; helpText: qsTr("Cuadrícula") }
                        CelestinaIconButton { role: CelestinaButton.Ghost; iconName: "view-list"; checkable: true; helpText: "Lista" }
                        CelestinaIconButton { role: CelestinaButton.Ghost; iconName: "view-details"; checkable: true; helpText: "Detalles" }
                    }
                    CelestinaIconButton {
                        role: CelestinaButton.Destructive
                        iconName: "user-trash"
                        helpText: "Vaciar"
                    }
                }
                // The one row plate every list in the suite paints, in its two
                // families: control rows lift grey and sink; content rows run
                // the accent's own ramp from hover through press to selected.
                Row {
                    spacing: 24
                    Repeater {
                        model: [
                            { title: "Control (sidebar, tabs)", fam: CelestinaRowHighlight.Control },
                            { title: "Content (files, cards)", fam: CelestinaRowHighlight.Content }
                        ]
                        delegate: Column {
                            id: familyColumn
                            required property var modelData
                            width: 260
                            spacing: 2
                            Text {
                                text: familyColumn.modelData.title
                                color: CelestinaTheme.textMuted
                                font.family: win.sans
                                font.pixelSize: CelestinaTheme.fontCaption
                            }
                            Repeater {
                                model: [
                                    { label: "Fila en reposo", h: false, p: false, s: false },
                                    { label: "Fila bajo el puntero", h: true, p: false, s: false },
                                    { label: "Fila pulsada", h: true, p: true, s: false },
                                    { label: "Fila seleccionada", h: false, p: false, s: true }
                                ]
                                delegate: Item {
                                    required property var modelData
                                    width: 260
                                    height: CelestinaTheme.controlHeightSm
                                    CelestinaRowHighlight {
                                        anchors.fill: parent
                                        family: familyColumn.modelData.fam
                                        hovered: parent.modelData.h
                                        pressed: parent.modelData.p
                                        selected: parent.modelData.s
                                    }
                                    Text {
                                        anchors.left: parent.left
                                        anchors.leftMargin: CelestinaTheme.spaceMd
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: parent.modelData.label
                                        color: CelestinaTheme.text
                                        font.family: win.sans
                                        font.pixelSize: CelestinaTheme.fontBody
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // ── Text field ─────────────────────────────────────────────────
            Section {
                heading: "TEXT FIELD"
                Row {
                    spacing: 14
                    CelestinaTextField { width: 220; placeholderText: "Nombre…" }
                    CelestinaTextField { width: 220; text: "documento.txt" }
                }
            }

            // ── Switches ───────────────────────────────────────────────────
            Section {
                heading: "SWITCH"
                Row {
                    spacing: 24
                    CelestinaSwitch { checked: true }
                    CelestinaSwitch { checked: false }
                    CelestinaSwitch { checked: true; enabled: false }
                }
            }

            // ── ListSection ────────────────────────────────────────────────
            ListSection {
                width: sheet.width
                title: "LIST SECTION — THE SIGNATURE"
                Repeater {
                    model: [["Portapapeles", true], ["Notificaciones", true], ["Compartir batería", false]]
                    Item {
                        required property var modelData
                        width: parent.width; height: 48
                        Text { anchors.verticalCenter: parent.verticalCenter; x: 16; text: modelData[0]; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.fontRowTitle }
                        CelestinaSwitch { anchors.verticalCenter: parent.verticalCenter; anchors.right: parent.right; anchors.rightMargin: 14; checked: modelData[1] }
                    }
                }
            }

            // ── Top bar and segments ───────────────────────────────────────
            Section {
                heading: "TOP BAR AND SEGMENTS — THE DESKTOP FRAME"
                Column {
                    width: sheet.width
                    spacing: CelestinaTheme.spaceMd

                    CelestinaTopBar {
                        width: parent.width
                        title: "Procesador"
                        subtitle: "AMD Ryzen 7 9800X3D 8-Core Processor"
                        leadingData: [
                            CelestinaSegmentedControl {
                                helpText: "Secciones"
                                currentIndex: 0
                                model: [
                                    { key: "performance", icon: "gauge", label: "Rendimiento" },
                                    { key: "processes", icon: "view-list", label: "Procesos" },
                                    { key: "sensors", icon: "cpu", label: "Sensores" }
                                ]
                                onActivated: function(index) { currentIndex = index }
                            }
                        ]
                        trailingData: [
                            CelestinaIconButton { iconName: "search"; helpText: "Buscar"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd },
                            CelestinaIconButton { iconName: "view-grid"; helpText: "Vista"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd },
                            CelestinaIconButton { iconName: "view-refresh"; helpText: "Actualizar"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd }
                        ]
                    }

                    CelestinaTopBar {
                        width: parent.width
                        title: "Descargas"
                        leadingData: [
                            CelestinaIconButton { iconName: "go-previous"; helpText: "Volver"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd }
                        ]
                        trailingData: [
                            CelestinaIconButton { iconName: "search"; helpText: "Buscar"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd }
                        ]
                    }

                    CelestinaTopBar {
                        width: parent.width
                        title: qsTr("Un título tan largo que la barra lo tiene que recortar por la derecha para que las acciones sigan cabiendo")
                        subtitle: qsTr("sin navegación a la izquierda")
                        trailingData: [
                            CelestinaIconButton { iconName: "x"; helpText: "Cerrar"; role: CelestinaButton.Ghost; iconSize: CelestinaTheme.iconMd }
                        ]
                    }

                    CelestinaSegmentedControl {
                        helpText: "Vistas"
                        iconOnly: true
                        model: [
                            { key: "grid", icon: "view-grid", label: qsTr("Cuadrícula") },
                            { key: "list", icon: "view-list", label: "Lista" },
                            { key: "details", icon: "view-details", label: "Detalles" }
                        ]
                        onActivated: function(index) { currentIndex = index }
                    }
                }
            }

            // ── Content icons ──────────────────────────────────────────────
            Section {
                heading: "CONTENT ICONS — LA CARPETA DE LA SUITE"
                Row {
                    spacing: 22
                    Repeater {
                        model: [
                            { t: CelestinaTheme.glyphDirectory,    e: "" },
                            { t: CelestinaTheme.glyphAccentCyan,   e: "arrow-down" },
                            { t: CelestinaTheme.glyphAccentGreen,  e: "file-text" },
                            { t: CelestinaTheme.glyphAccentCoral,  e: "image" },
                            { t: CelestinaTheme.glyphAccentViolet, e: "music" },
                            { t: CelestinaTheme.favorite,          e: "star" }
                        ]
                        CelestinaFolderIcon {
                            width: 64
                            height: 64
                            tone: modelData.t
                            emblem: modelData.e.length > 0
                                    ? CelestinaIcons.source(modelData.e, "file") : ""
                        }
                    }
                }
                Row {
                    spacing: 22
                    Repeater {
                        model: [
                            { n: "text-x-generic",  t: CelestinaTheme.glyphFile },
                            { n: "image-x-generic", t: CelestinaTheme.glyphAccentCoral },
                            { n: "file-code",       t: CelestinaTheme.glyphAccentGreen },
                            { n: "audio-x-generic", t: CelestinaTheme.glyphAccentViolet },
                            { n: "video-x-generic", t: CelestinaTheme.glyphAccentBlue },
                            { n: "file-archive",    t: CelestinaTheme.glyphAccentAmber },
                            { n: "hard-drive",      t: CelestinaTheme.glyphDevice }
                        ]
                        CelestinaFileIcon {
                            width: 64
                            height: 64
                            name: modelData.n
                            tone: modelData.t
                        }
                    }
                }
                Row {
                    spacing: 18
                    Repeater {
                        model: [48, 32, 24, 20, 16]
                        Item {
                            required property int modelData
                            width: 48
                            height: 48
                            CelestinaFolderIcon {
                                anchors.centerIn: parent
                                width: modelData
                                height: modelData
                                tone: CelestinaTheme.glyphAccentCyan
                                emblem: CelestinaIcons.source("arrow-down", "file")
                                // Por debajo de 24 la hoja es una mancha.
                                sheetVisible: modelData >= 24
                            }
                        }
                    }
                }
            }

            // ── Icons ──────────────────────────────────────────────────────
            Section {
                heading: "UI GLYPHS (Lucide)"
                Grid {
                    columns: 8
                    spacing: 10
                    Repeater {
                        model: ["go-previous","go-next","go-up","go-home","view-refresh","view-sort-ascending","view-sort-descending","folder","file","symlink","user-trash","media-eject","phone","battery-charging","star","star-outline","settings","music","key","media-skip-back","media-play","media-pause","media-skip-forward"]
                        Rectangle {
                            width: 64; height: 64; radius: CelestinaTheme.radiusSm; color: CelestinaTheme.card
                            CelestinaIcon {
                                anchors.centerIn: parent; width: 28; height: 28
                                name: modelData
                                fallbackName: "file"
                                tone: CelestinaIcon.Primary
                            }
                        }
                    }
                }
            }

            // ── Glass (needs a real GPU session) ───────────────────────────
            Section {
                heading: "GLASS — THE FLOATING MATERIAL (real session only)"
                Item {
                    width: sheet.width; height: 180
                    // The same three colours the reference backdrop carries.
                    Rectangle {
                        id: glassBackdrop
                        anchors.fill: parent
                        radius: CelestinaTheme.radiusLg
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: CelestinaTheme.accent }
                            GradientStop { position: 0.5; color: CelestinaTheme.success }
                            GradientStop { position: 1; color: CelestinaTheme.warning }
                        }
                    }
                    Row {
                        anchors.centerIn: parent
                        spacing: CelestinaTheme.space2xl

                        GlassSurface {
                            width: 300; height: 130
                            backdropSource: glassBackdrop
                            liveCapture: true
                            elevation: 2
                            cornerRadius: CelestinaTheme.radiusLg
                            Text { anchors.centerIn: parent; text: "Live GlassSurface"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.iconSm; font.weight: CelestinaTheme.weightDemiBold }
                        }

                        // scripts/glass-reference.py: Pillow, σ = 12.05, no
                        // grain, graphite lift at 0.80. The blur width is
                        // calibrated by the profile-std criterion (met at
                        // 20/24/28); the residual offset is tint, not blur — do
                        // not chase it with glassBlurMax (evidence 2026-09-30).
                        Item {
                            width: 300; height: 130
                            Rectangle {
                                anchors.fill: parent
                                radius: CelestinaTheme.radiusLg
                                color: CelestinaTheme.glassFallback
                                clip: true
                                layer.enabled: true
                                Image {
                                    anchors.fill: parent
                                    source: Qt.resolvedUrl("reference/haze.png")
                                    fillMode: Image.Stretch
                                }
                            }
                            Text { anchors.centerIn: parent; text: "σ = 12 reference"; color: CelestinaTheme.text; font.family: win.sans; font.pixelSize: CelestinaTheme.iconSm; font.weight: CelestinaTheme.weightDemiBold }
                        }
                    }
                }
            }
        }
    }

    CelestinaModalLayer {
        id: modalSpecimen
        anchors.fill: parent
        z: 100
        onDismissRequested: shown = false

        GlassCard {
            anchors.centerIn: parent
            width: 360
            height: 180
            backdropSource: flick

            MouseArea { anchors.fill: parent }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 38
                text: "Capa modal compartida"
                color: CelestinaTheme.text
                font.family: win.sans
                font.pixelSize: CelestinaTheme.fontTitle
                font.weight: CelestinaTheme.weightDemiBold
            }

            CelestinaButton {
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 30
                text: "Cerrar"
                role: CelestinaButton.Primary
                onClicked: modalSpecimen.shown = false
            }
        }
    }
}
