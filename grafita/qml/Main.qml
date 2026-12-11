import QtQuick
import QtQuick.Controls
import org.celestina.grafita 1.0

// Grafita's window: one document per tab, no project and no file tree.
//
// Tabs arrived because opening a second file meant a second *window*, which is
// what the author actually hit. Each tab owns its own `GrafitaSession` — the
// same shape Siderita gives each of its tabs a controller — so a document's
// history, dirty state and worker belong to that tab and nothing is shared but
// the window around them.
ApplicationWindow {
    id: window

    // The document named on the command line, already reduced to a local path.
    // Empty means Grafita was launched without one.
    required property string initialPath

    width: 900
    height: 640
    minimumWidth: 480
    minimumHeight: 320
    visible: true
    // Transparent: the compositor blurs what lies behind the window and
    // CelestinaBackdrop paints the Haze canvas over it (DESIGN §5.2 L0).
    color: CelestinaTheme.clear
    // The module registers a file singleton by URL only once an importer names it,
    // and importers resolve names in alphabetical order. CelestinaTheme binds
    // CelestinaDesignTokens without importing the module, so naming it here (it sorts before
    // CelestinaTheme) registers it before the theme compiles.
    readonly property bool designTokensRegistered: CelestinaDesignTokens !== undefined
    title: activeSession ? activeSession.windowTitle : "Grafita"

    // ── Tabs ─────────────────────────────────────────────────────────────
    property int currentTab: 0
    // Bumped whenever a tab is added or removed, so bindings that reach through
    // `itemAt()` re-resolve once the delegate exists.
    property int tabsRevision: 0

    readonly property var activeSession: {
        tabsRevision
        const holder = tabRepeater.itemAt(currentTab)
        return holder ? holder.tabSession : null
    }
    readonly property var activeView: {
        tabsRevision
        const holder = tabRepeater.itemAt(currentTab)
        return holder ? holder.tabView : null
    }

    // The suite's look (reduced motion, text scale, wallpaper tone), followed on
    // the adapter's worker and bound into the theme once for this window.
    GrafitaAppearance {
        id: appearanceAdapter
    }

    CelestinaAppearance {
        reducedMotion: appearanceAdapter.appearanceReducedMotion
        textScale: appearanceAdapter.appearanceTextScale
        wallpaperTone: appearanceAdapter.appearanceWallpaperTone || CelestinaTheme.clear
    }

    ListModel { id: tabsModel }

    /// Opens `path` in a new tab, or focuses the tab that already has it —
    /// asking twice for the same document should not give you it twice. A
    /// session publishes its path in the same form an open request carries,
    /// so a name that is not UTF-8 compares as its `file://` URI on both sides.
    function openTab(path) {
        const wanted = path === undefined || path === null ? "" : path
        if (wanted.length > 0) {
            for (let index = 0; index < tabsModel.count; ++index) {
                const holder = tabRepeater.itemAt(index)
                if (holder && holder.tabSession && holder.tabSession.path === wanted) {
                    window.currentTab = index
                    window.requestActivate()
                    return
                }
            }
        }
        tabsModel.append({ initialPath: wanted })
        window.currentTab = tabsModel.count - 1
    }

    /// Closes a tab through its document, so unsaved work still stops it. The
    /// tab goes away when the session says its document did.
    function requestCloseTab(index) {
        const holder = tabRepeater.itemAt(index)
        if (!holder || !holder.tabSession)
            return
        window.currentTab = index
        holder.tabSession.requestClose()
    }

    function dropTab(index) {
        if (index < 0 || index >= tabsModel.count)
            return
        tabsModel.remove(index)
        if (tabsModel.count === 0) {
            // The last document closing leaves an empty tab rather than an
            // empty window with no way back in: the empty state has the button.
            tabsModel.append({ initialPath: "" })
            window.currentTab = 0
            return
        }
        window.currentTab = Math.min(index, tabsModel.count - 1)
    }

    function cycleTab(delta) {
        if (tabsModel.count <= 1)
            return
        window.currentTab =
            (window.currentTab + delta + tabsModel.count) % tabsModel.count
    }

    function sessionAt(index) {
        const holder = tabRepeater.itemAt(index)
        return holder ? holder.tabSession : null
    }

    /// Moves a dragged tab from `from` to `to`, keeping the *active* tab
    /// pointed at correctly even when some other tab is the one that moved.
    ///
    /// `currentTab` is an index, but ListModel.move() reuses delegate
    /// instances rather than recreating them, so the fix is to remember which
    /// delegate object was current, move, and then find where that same
    /// object ended up.
    function reorderTab(from, to) {
        if (from === to || from < 0 || to < 0
                || from >= tabsModel.count || to >= tabsModel.count)
            return
        const currentHolder = tabRepeater.itemAt(window.currentTab)
        tabsModel.move(from, to, 1)
        for (let index = 0; index < tabsModel.count; ++index) {
            if (tabRepeater.itemAt(index) === currentHolder) {
                window.currentTab = index
                break
            }
        }
    }

    // ── Quitting ─────────────────────────────────────────────────────────
    // Once every document has said the window may go, the next close is the one
    // `Qt.quit()` itself asks for and must be accepted. Refusing it too would
    // make the guard fight the exit it just authorised — the two would spin
    // forever, which is exactly what happened before this flag existed.
    property bool quitAuthorised: false
    // Which tab the quit sweep is asking. Quitting has to walk every dirty
    // document, not just the visible one, or closing the window would discard
    // work the user never saw asked about.
    property int quitCursor: -1

    function requestQuit() {
        window.quitCursor = 0
        window.continueQuit()
    }

    function continueQuit() {
        while (window.quitCursor < tabsModel.count) {
            const pending = window.sessionAt(window.quitCursor)
            if (pending && pending.active) {
                window.currentTab = window.quitCursor
                pending.requestQuit()
                return
            }
            window.quitCursor += 1
        }
        window.quitAuthorised = true
        Qt.quit()
    }

    function cancelQuit() {
        window.quitCursor = -1
    }

    onClosing: function(close) {
        if (window.quitAuthorised) {
            close.accepted = true
            return
        }
        close.accepted = false
        window.requestQuit()
    }

    // How the user reads, remembered across launches. One per window rather
    // than one per tab: the text size belongs to the reader, not to whichever
    // document happens to be in front.
    GrafitaPreferences {
        id: readingPreferences
    }

    // Ctrl + and Ctrl − are written out rather than taken from
    // `StandardKey.ZoomIn`, which is Ctrl++ alone: on the layouts Grafita is
    // used on, `+` is a shifted key, so the standard binding would demand a
    // three-finger chord for the one shortcut people press repeatedly. The
    // unshifted `=` and `-` that share those keycaps are bound to the same
    // action, which is what every other editor does.
    Shortcut {
        sequences: ["Ctrl++", "Ctrl+=", "Ctrl+Shift+="]
        onActivated: readingPreferences.enlargeText()
    }
    Shortcut {
        sequences: ["Ctrl+-", "Ctrl+_"]
        onActivated: readingPreferences.shrinkText()
    }
    // Wrapping has no StandardKey, so both of its real conventions are bound.
    // Alt+Z is the one most editors use, but a compositor that takes Alt as its
    // own modifier swallows it before any application sees it — which is the
    // case on the author's session. F10 is Kate's binding for the same command
    // and survives that, so neither habit is the wrong one here.
    Shortcut {
        sequences: ["Alt+Z", "F10"]
        onActivated: readingPreferences.toggleWrap()
    }

    // Guarded exactly as the footer's button is. A second press over the same
    // document state would queue a write against the identity the first one is
    // about to replace, and the file's own save would come back as somebody
    // else's change.
    Shortcut {
        sequences: [StandardKey.Save]
        onActivated: if (activeSession && activeSession.dirty && !activeSession.busy)
                         activeSession.save()
    }
    Shortcut {
        sequences: [StandardKey.Undo]
        onActivated: if (activeSession) activeSession.undo()
    }
    Shortcut {
        sequences: [StandardKey.Redo]
        onActivated: if (activeSession) activeSession.redo()
    }
    Shortcut {
        sequences: [StandardKey.Find]
        onActivated: if (activeView) activeView.openFind()
    }
    Shortcut {
        sequences: [StandardKey.FindNext]
        onActivated: if (activeSession) activeSession.findNext()
    }
    Shortcut {
        sequences: [StandardKey.FindPrevious]
        onActivated: if (activeSession) activeSession.findPrevious()
    }
    Shortcut {
        sequences: [StandardKey.Replace]
        onActivated: if (activeView) activeView.openFind(true)
    }
    Shortcut {
        sequences: [StandardKey.AddTab]
        onActivated: window.openTab("")
    }
    Shortcut {
        sequences: [StandardKey.Close]
        onActivated: window.requestCloseTab(window.currentTab)
    }
    Shortcut {
        sequences: [StandardKey.NextChild]
        onActivated: window.cycleTab(1)
    }
    Shortcut {
        sequences: [StandardKey.PreviousChild]
        onActivated: window.cycleTab(-1)
    }
    Shortcut {
        sequences: [StandardKey.Quit]
        onActivated: window.requestQuit()
    }

    // Under everything the window holds: the tab strip, the documents and
    // the dialogs all paint over the Haze canvas.
    CelestinaBackdrop {
        anchors.fill: parent
    }

    TabStrip {
        id: tabStrip
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        tabs: tabsModel
        current: window.currentTab
        revision: window.tabsRevision
        titleFor: function(index) {
            const tab = window.sessionAt(index)
            return tab && tab.name.length > 0 ? tab.name : "Sin título"
        }
        dirtyFor: function(index) {
            const tab = window.sessionAt(index)
            return tab ? tab.dirty : false
        }
        onSelected: function(index) { window.currentTab = index }
        onCloseRequested: function(index) { window.requestCloseTab(index) }
        onNewRequested: window.openTab("")
        onReorderRequested: function(from, to) { window.reorderTab(from, to) }
    }

    Item {
        id: tabArea
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: tabStrip.bottom
        anchors.bottom: parent.bottom

        Repeater {
            id: tabRepeater
            model: tabsModel
            onCountChanged: window.tabsRevision += 1

            delegate: Item {
                id: holder
                required property string initialPath
                required property int index

                property alias tabSession: documentSession
                property alias tabView: view

                anchors.fill: parent
                visible: holder.index === window.currentTab
                enabled: visible

                GrafitaSession {
                    id: documentSession

                    onDocumentReset: function(text, caret) {
                        view.adopt(text, caret)
                    }
                    onSelectRange: function(start, end) {
                        view.select(start, end)
                    }
                    // Nowhere to save to yet: ask, then come back through
                    // `saveAs`. Asked here rather than up front, because a
                    // document only needs a name when it is being kept.
                    onDestinationNeeded: view.askDestination()
                    // The tab's document said its state changed; the strip
                    // shows names and dirty marks that live here, not in the
                    // model, so it is told to re-read them.
                    onNameChanged: window.tabsRevision += 1
                    onDirtyChanged: window.tabsRevision += 1

                    // The document is gone. Outside a quit sweep that means the
                    // user closed this tab, so the tab goes with it. During a
                    // sweep the tabs must stay put until it finishes, or
                    // removing one would shift the indices it is walking.
                    onClosed: if (window.quitCursor < 0)
                                  window.dropTab(holder.index)

                    // Nothing unsaved is left. During a quit sweep that is the
                    // cue to ask the next tab.
                    onQuitPermitted: if (window.quitCursor >= 0) {
                        window.quitCursor += 1
                        window.continueQuit()
                    }
                }

                DocumentView {
                    id: view
                    anchors.fill: parent
                    session: documentSession
                    blocked: documentSession.closePrompt
                    reading: readingPreferences
                    // Nowhere to save to after all: a quit sweep that was
                    // waiting on this document stops here rather than staying
                    // armed and closing a later tab on its own.
                    onSaveCancelled: window.cancelQuit()
                }

                UnsavedDialog {
                    anchors.fill: parent
                    session: documentSession
                    backdrop: view
                    onCancelled: window.cancelQuit()
                }

                Component.onCompleted: if (holder.initialPath.length > 0)
                                           documentSession.openPath(holder.initialPath)
            }
        }
    }

    // A second `grafita RUTA` hands its document here instead of mapping another
    // window, and a second bare `grafita` raises this one. Best-effort: without
    // a session bus this never fires and every launch opens its own window.
    GrafitaActivation {
        id: activation

        onRaiseRequested: window.requestActivate()

        onOpenRequested: function(path) {
            window.openTab(path)
            window.requestActivate()
        }
    }

    // Files dragged from Siderita (or any manager) open as tabs through the
    // same road as a second launch's `Open`; the bytes still decide whether
    // each one is text, and a refusal shows in its tab as usual.
    // The dropped URLs as plain strings, as Siderita's `droppedUris`. A loop
    // written inside the drop handler made qmllint stop reporting this file.
    function droppedUris(urls) {
        const out = []
        for (let i = 0; i < urls.length; i++)
            out.push(urls[i].toString())
        return out
    }

    DropArea {
        id: fileDrop
        anchors.fill: parent
        z: 100
        keys: ["text/uri-list"]

        onEntered: function(drag) {
            if (!drag.hasUrls)
                drag.accepted = false
        }
        onDropped: function(drop) {
            if (!drop.hasUrls)
                return
            // Not decoded here: Rust reads each URI by bytes.
            activation.openDropped(window.droppedUris(drop.urls))
            drop.accept(Qt.CopyAction)
        }

        // Siderita's drop highlight: an accent rim, nothing filled.
        Rectangle {
            anchors.fill: parent
            visible: fileDrop.containsDrag
            color: CelestinaTheme.clear
            border.width: CelestinaTheme.borderFocus
            border.color: CelestinaTheme.accent
            radius: CelestinaTheme.radiusWindow
        }
    }

    // What a drop left alone, said briefly over the document.
    property string dropNotice: ""

    Timer {
        id: dropNoticeTimer
        interval: 4000
        onTriggered: window.dropNotice = ""
    }

    Rectangle {
        z: 101
        visible: window.dropNotice.length > 0
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: CelestinaTheme.spaceXl
        width: dropNoticeText.implicitWidth + CelestinaTheme.spaceMd * 2
        height: dropNoticeText.implicitHeight + CelestinaTheme.spaceSm * 2
        radius: CelestinaTheme.radiusPill
        color: CelestinaTheme.pillFill

        Text {
            id: dropNoticeText
            anchors.centerIn: parent
            text: window.dropNotice
            color: CelestinaTheme.text
            font.family: CelestinaTheme.sansFamily
            font.pixelSize: CelestinaTheme.fontBody
        }
    }

    Connections {
        target: activation

        function onDropIgnored(count) {
            window.dropNotice = qsTr("Solo se abren archivos locales: %n elemento(s) ignorado(s)",
                                     "", count)
            dropNoticeTimer.restart()
        }
    }

    Component.onCompleted: {
        // Always one tab, even with no document: the empty state carries the
        // button that opens one.
        window.openTab(window.initialPath)
        activation.start()
    }





}
