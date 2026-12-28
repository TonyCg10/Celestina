package org.celestina.magnetita

import android.content.ClipboardManager
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import android.os.BatteryManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.ui.Modifier
import dev.chrisbanes.haze.hazeSource
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import org.celestina.magnetita.ui.components.BottomTabs
import org.celestina.magnetita.ui.components.Canvas
import org.celestina.magnetita.ui.components.Destination
import org.celestina.magnetita.ui.components.LocalSheetBackdrop
import org.celestina.magnetita.ui.components.NoticeHost
import org.celestina.magnetita.ui.components.NoticeState
import org.celestina.magnetita.ui.components.SheetBackdrop
import org.celestina.magnetita.ui.components.sheetBlur
import org.celestina.magnetita.ui.components.sheetShrink
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import dev.chrisbanes.haze.HazeState
import androidx.compose.runtime.DisposableEffect
import kotlinx.coroutines.delay
import org.celestina.magnetita.mirror.MirrorInput
import org.celestina.magnetita.storage.PhoneStorage
import org.celestina.magnetita.settings.Preferences
import org.celestina.magnetita.core.Core
import org.celestina.magnetita.link.LinkService
import org.celestina.magnetita.link.LinkState
import org.celestina.magnetita.link.CorePairing
import org.celestina.magnetita.link.LocalAddresses
import org.celestina.magnetita.link.MediaCommand
import org.celestina.magnetita.link.Outbound
import org.celestina.magnetita.link.PairingConsent
import org.celestina.magnetita.link.PairingState
import org.celestina.magnetita.notifications.PhoneNotifications
import org.celestina.magnetita.phone.PhonePermissions
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import org.celestina.magnetita.ui.screens.ControlScreen
import org.celestina.magnetita.ui.screens.Remote
import org.celestina.magnetita.ui.screens.PairConfirmScreen
import org.celestina.magnetita.ui.screens.ScanScreen
import org.celestina.magnetita.ui.screens.ScriptsScreen
import org.celestina.magnetita.ui.screens.SettingsScreen
import org.celestina.magnetita.ui.screens.TechScreen
import org.celestina.magnetita.ui.theme.MagnetitaTheme
import androidx.compose.ui.platform.LocalWindowInfo
import org.celestina.magnetita.share.MAX_FILES_PER_SEND
import org.celestina.magnetita.share.describeFile
import org.celestina.magnetita.ui.home.HomeState
import org.celestina.magnetita.ui.home.Permission
import org.celestina.magnetita.ui.home.currentPinId
import org.celestina.magnetita.ui.home.homeState
import org.celestina.magnetita.ui.screens.HomeScreen
import org.celestina.magnetita.ui.screens.UnpairedScreen
import uniffi.magnetita_mobile.clipboardSyncable
import uniffi.magnetita_mobile.Identity
import uniffi.magnetita_mobile.PinnedDesktop

/** What the core answered once, off the UI thread. */
private data class FromCore(val identity: Identity?, val pinned: List<PinnedDesktop>, val failed: Boolean)

class MainActivity : ComponentActivity() {
    private val notices = NoticeState()
    private val sheetBackdrop = SheetBackdrop()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        LinkService.start(this)
        // A recreated activity (rotation, process restore) gets its old intent back; it was offered already.
        if (savedInstanceState == null) offerPairing(intent)
        setContent {
            MagnetitaTheme {
                CompositionLocalProvider(LocalSheetBackdrop provides sheetBackdrop) {
                Canvas {
                    var scanning by remember { mutableStateOf(false) }
                    var page by remember { mutableStateOf(Destination.Home) }
                    var tech by remember { mutableStateOf(false) }
                    val commands by LinkService.commands.collectAsState()
                    val commandResult by LinkService.commandResult.collectAsState()
                    var core by remember { mutableStateOf(FromCore(null, emptyList(), false)) }
                    val link by LinkService.state.collectAsState()
                    val ringing by LinkService.ringing.collectAsState()
                    val consent by pairing.state.collectAsState()
                    val desktopMedia by LinkService.desktopMedia.collectAsState()
                    var phoneGranted by remember { mutableStateOf(PhonePermissions.allGranted(this)) }
                    val focusedNow = LocalWindowInfo.current.isWindowFocused
                    val mirrorInput = remember(link, phoneGranted, focusedNow) { MirrorInput.enabled(this) }
                    val storage = remember { PhoneStorage(this) }
                    var storageShared by remember { mutableStateOf(storage.available()) }
                    var wholePhone by remember { mutableStateOf(storage.wholePhone()) }
                    // The all-files grant is given on a system page; re-read it when the app comes back.
                    LaunchedEffect(link, phoneGranted, focusedNow) {
                        wholePhone = storage.wholePhone()
                        storageShared = storage.available()
                    }
                    val pickTree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
                        if (tree != null) PhoneStorage.granted(this, tree)
                        storageShared = storage.available()
                    }
                    val askPhone = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
                        phoneGranted = PhonePermissions.allGranted(this)
                        if (phoneGranted) LinkService.phoneGranted(this)
                    }
                    LaunchedEffect(focusedNow) {
                        val now = PhonePermissions.allGranted(this@MainActivity)
                        if (now && !phoneGranted) LinkService.phoneGranted(this@MainActivity)
                        phoneGranted = now
                    }
                    // While the screen is in front, the desktop's players are wanted.
                    LaunchedEffect(link) {
                        if (link is LinkState.Connected) {
                            while (true) {
                                LinkService.send(this@MainActivity, Outbound.MediaWanted)
                                delay(60_000)
                            }
                        }
                    }
                    // Pins change on pair and forget; both show in the link state.
                    val pinsChanged by LinkService.pinsChanged.collectAsState()
                    LaunchedEffect(link::class, pinsChanged) { core = readCore() }
                    val preferences = remember { Preferences(this) }
                    var mediaNotifications by remember { mutableStateOf(preferences.mediaNotifications) }
                    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris -> sendFiles(uris) }
                    // Grants are given on system pages; the link state and the window's focus re-read them.
                    val granted = remember(link, phoneGranted, storageShared, wholePhone, mirrorInput, focusedNow) {
                        buildSet {
                            if (PhoneNotifications.enabled(applicationContext)) add(Permission.Notifications)
                            if (phoneGranted) add(Permission.Phone)
                            if (mirrorInput) add(Permission.ScreenControl)
                            if (storageShared || wholePhone) add(Permission.Files)
                        }
                    }
                    val pinId = currentPinId(core.pinned.map { it.deviceId }, link)
                    val pin = core.pinned.firstOrNull { it.deviceId == pinId }
                    val home = homeState(link, pin?.name, granted)
                    BackHandler(enabled = scanning) { scanning = false }
                    if (consent !is PairingState.Idle) {
                        // Pairing waits for the person: the only way to it is the confirm button.
                        BackHandler { pairing.dismiss() }
                        if (consent is PairingState.Confirming) {
                            // The offer ends on its own once its time is up.
                            LaunchedEffect(consent) {
                                while (pairing.state.value == consent) {
                                    val left = pairing.remainingMs()
                                    if (left == 0L) {
                                        pairing.expire()
                                        break
                                    }
                                    delay(left)
                                }
                            }
                            // No other app's overlay may sit over the confirm button (tapjacking).
                            DisposableEffect(Unit) {
                                window.setHideOverlayWindows(true)
                                onDispose { window.setHideOverlayWindows(false) }
                            }
                        }
                        PairConfirmScreen(
                            state = consent,
                            onPair = { offer -> pairing.confirm(offer)?.let { uri -> LinkService.pair(this, uri) } },
                            onDismiss = { pairing.dismiss() },
                        )
                    } else if (scanning) {
                        ScanScreen(
                            onLink = { uri -> offerLink(uri); scanning = false },
                            onBack = { scanning = false },
                        )
                    } else if (home !is HomeState.Paired) {
                        // Until the core has answered, a paired phone would flash the unpaired page.
                        if (core.identity != null || core.failed) {
                            UnpairedScreen(core.failed, (home as HomeState.Unpaired).connecting, onScan = { scanning = true })
                        }
                        LaunchedEffect(Unit) {
                            page = Destination.Home
                            tech = false
                        }
                    } else {
                        BackHandler(enabled = page != Destination.Home) { page = Destination.Home }
                        val haze = remember { HazeState() }
                        val backdrop = LocalSheetBackdrop.current
                        // The page runs under the pill, which floats on glass.
                        Box(Modifier.fillMaxSize()) {
                            // An open sheet blurs and shrinks the page; the tab bar shrinks with it.
                            Box(Modifier.fillMaxSize().sheetBlur(backdrop).sheetShrink(backdrop)) {
                            Box(Modifier.fillMaxSize().hazeSource(haze)) {
                                if (page == Destination.Settings && tech) {
                                    BackHandler { tech = false }
                                    TechScreen(
                                        address = (link as? LinkState.Connected)?.address,
                                        pc = pin,
                                        identity = core.identity,
                                        coreFailed = core.failed,
                                        onForget = { id -> tech = false; LinkService.forget(this@MainActivity, id) },
                                        onBack = { tech = false },
                                    )
                                } else if (page == Destination.Settings) {
                                    SettingsScreen(
                                        granted = granted,
                                        wholePhone = wholePhone,
                                        pc = home.pc,
                                        mediaNotifications = mediaNotifications,
                                        onMediaNotifications = { on ->
                                            preferences.mediaNotifications = on
                                            mediaNotifications = on
                                        },
                                        onGrant = { permission ->
                                            when (permission) {
                                                Permission.Notifications -> startActivity(Intent(android.provider.Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
                                                Permission.Phone -> askPhone.launch(PhonePermissions.ALL)
                                                Permission.ScreenControl -> startActivity(Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))
                                                Permission.Files -> startActivity(PhoneStorage.allFilesIntent(this@MainActivity))
                                            }
                                        },
                                        onFolder = { pickTree.launch(null) },
                                        onTech = { tech = true },
                                    )
                                } else if (page == Destination.Trackpad) {
                                    val remote = remember {
                                        object : Remote {
                                            override fun move(dx: Int, dy: Int) = LinkService.move(dx, dy)
                                            override fun button(button: Int, pressed: Boolean) = LinkService.input { it.pointerButton(button, pressed) }
                                            override fun scroll(dx: Int, dy: Int) = LinkService.input { it.scroll(dx, dy) }
                                            override fun key(code: Int, pressed: Boolean) = LinkService.input { it.key(code, pressed) }
                                            override fun type(text: String) = LinkService.input { it.typeText(text) }
                                        }
                                    }
                                    ControlScreen(remote, home.pc.takeIf { home.canSend })
                                } else if (page == Destination.Scripts) {
                                    ScriptsScreen(commands, commandResult, home.pc, home.canSend) { id ->
                                        LinkService.send(this@MainActivity, Outbound.RunCommand(id))
                                    }
                                } else {
                                    HomeScreen(
                                        state = home,
                                        battery = readBattery().first,
                                        filesShared = when {
                                            wholePhone -> R.string.files_short_whole
                                            storageShared -> R.string.files_short_folder
                                            else -> R.string.files_short_none
                                        },
                                        ringing = ringing,
                                        media = desktopMedia,
                                        onSendFile = { pickFiles.launch(arrayOf("*/*")) },
                                        onSendClipboard = { sendClipboard() },
                                        onStopRinging = { LinkService.stopRinging(this@MainActivity) },
                                        onMedia = { button -> desktopMedia?.let { LinkService.send(this@MainActivity, Outbound.MediaControl(MediaCommand(it.player, button, null, null))) } },
                                        onPermissions = { page = Destination.Settings },
                                    )
                                }
                            }
                            }
                            if (!(page == Destination.Settings && tech)) {
                                BottomTabs(page, { page = it; tech = false }, haze, Modifier.align(Alignment.BottomCenter).sheetShrink(backdrop))
                            }
                            NoticeHost(notices, haze, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 76.dp))
                        }
                    }
                }
                }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        pairing.screenStarted()
    }

    /** Leaving the foreground drops a waiting offer; a planted link must not wait for a genuine scan. */
    override fun onStop() {
        pairing.screenStopped(isChangingConfigurations)
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) LinkService.focused(this) else LinkService.blurred(this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        offerPairing(intent)
    }

    private fun sendFiles(uris: List<Uri>) {
        if (uris.isEmpty()) return
        val picked = uris.take(MAX_FILES_PER_SEND)
        val files = picked.mapNotNull { describeFile(contentResolver, it) }
        files.forEach { LinkService.send(this, it) }
        // One notice says it all: a second one would replace the first.
        val said = buildList {
            if (files.size < picked.size) add(getString(R.string.file_unreadable))
            if (picked.size < uris.size) add(getString(R.string.files_capped, MAX_FILES_PER_SEND))
            if (files.isNotEmpty()) add(resources.getQuantityString(R.plurals.files_offered, files.size, files.size))
        }
        if (said.isNotEmpty()) toast(said.joinToString("\n"))
    }

    /** Only the app in front may read the clipboard, which is why this is the activity's. */
    private fun sendClipboard() {
        val clip = getSystemService(CLIPBOARD_SERVICE) as ClipboardManager
        val text = clip.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString()
        when {
            text.isNullOrBlank() -> toast(getString(R.string.clipboard_empty))
            !clipboardSyncable(text) -> toast(getString(R.string.clipboard_refused))
            else -> {
                LinkService.sendClipboard(this, text)
                toast(getString(R.string.clipboard_sent))
            }
        }
    }

    /** In-app notice on glass; the other activities and the service keep the system toast, as they show over other apps. */
    private fun toast(text: String) = notices.show(text)

    private suspend fun readCore(): FromCore = withContext(Dispatchers.IO) {
        runCatching { FromCore(Core.identity(applicationContext), Core.pinned(applicationContext), false) }
            .getOrElse { FromCore(null, emptyList(), true) }
    }

    @Composable
    private fun readBattery(): Pair<Int, Boolean> {
        val status = applicationContext.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val level = status?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) ?: -1
        val scale = status?.getIntExtra(BatteryManager.EXTRA_SCALE, 100) ?: 100
        val plugged = status?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        return (if (level >= 0 && scale > 0) level * 100 / scale else 0) to (plugged != 0)
    }

    /**
     * A `magnetita://pair` link, from the system camera or any other app,
     * is only offered: the consent screen shows the desktop it names and
     * nothing pairs until the person confirms it there.
     */
    private fun offerPairing(intent: Intent?) {
        val data = intent?.data ?: return
        if (intent.action != Intent.ACTION_VIEW || data.scheme != "magnetita" || data.host != "pair") return
        // Recents replays the intent that opened the task; that is not a new request.
        if ((intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return
        offerLink(data.toString())
    }

    private fun offerLink(uri: String) {
        if (!pairing.offer(uri, LocalAddresses.of(this))) android.util.Log.i(TAG, "pairing link ignored: a conflict or the same link is on screen")
    }

    companion object {
        private const val TAG = "magnetita-main"

        /** Outlives the activity's recreation; the process's death drops a waiting offer, which is the safe side. */
        private val pairing = PairingConsent(CorePairing::preview) { android.os.SystemClock.elapsedRealtime() }
    }
}
