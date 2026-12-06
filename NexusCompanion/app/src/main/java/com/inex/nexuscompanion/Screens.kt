package com.inex.nexuscompanion

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.speech.RecognizerIntent
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.util.Locale

@Composable
internal fun Modifier.plainClick(onClick: () -> Unit): Modifier =
    clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClick)

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}

private enum class NavTab(val label: String, val badge: BadgeKind) {
    Trackpad("Touchpad", BadgeKind.Pad),
    Command("Command", BadgeKind.Term),
    Control("Control", BadgeKind.Tune),
    Settings("Settings", BadgeKind.Cog),
}

@Composable
fun App(store: Store, net: Net) {
    val nx = LocalNexusColors.current
    val ctx = LocalContext.current
    val view = LocalView.current
    val scope = rememberCoroutineScope()

    var paired by remember { mutableStateOf(store.isPaired) }
    var activeTab by remember { mutableStateOf(NavTab.Trackpad) }
    var speed by remember { mutableFloatStateOf(store.speed) }
    var padOn by remember { mutableStateOf(false) }
    var offline by remember { mutableStateOf(false) }
    var padLocked by remember { mutableStateOf(false) }
    var mac by remember { mutableStateOf(store.mac) }
    var pcName by remember { mutableStateOf(store.pcName) }
    var drawerOpen by remember { mutableStateOf(false) }

    DisposableEffect(net) {
        net.onUnauthorized = {
            store.clearPairing()
            paired = false
            padLocked = false
            drawerOpen = false
        }
        onDispose { net.onUnauthorized = null }
    }

    LaunchedEffect(paired) {
        if (paired) {
            net.configure(store.ip, store.port, store.token, store.udpPort)
            CompanionNotification.update(ctx, store)
            offline = net.status() == PcState.Offline
            if (net.lastMac.isNotEmpty()) { store.mac = net.lastMac; mac = net.lastMac }
            if (net.lastPcName.isNotEmpty()) { store.pcName = net.lastPcName; pcName = net.lastPcName }
            CompanionNotification.update(ctx, store)
            if (store.shareWallpaper && !offline) {
                WallpaperSyncHelper.syncIfEnabled(ctx, store, net)
            }
        } else {
            CompanionNotification.cancel(ctx)
            net.clear()
            activeTab = NavTab.Trackpad
            drawerOpen = false
        }
    }

    val darkBars = nx.dark
    SideEffect {
        val act = ctx.findActivity() ?: return@SideEffect
        val c = WindowCompat.getInsetsController(act.window, view)
        c.isAppearanceLightStatusBars = !darkBars
        c.isAppearanceLightNavigationBars = !darkBars
    }

    BackHandler(enabled = drawerOpen) { drawerOpen = false }

    Box(
        Modifier
            .fillMaxSize()
            .background(nx.bg)
            .systemBarsPadding()
            .imePadding()
    ) {
        if (!paired) {
            PairScreen(store, net) {
                paired = true
                mac = store.mac
                pcName = store.pcName
            }
        } else {
            Box(Modifier.fillMaxSize()) {
                when (activeTab) {
                    NavTab.Trackpad -> TrackpadScreen(
                        net = net,
                        speed = speed,
                        enabled = padOn,
                        locked = padLocked,
                        autoKeyboard = store.autoKeyboard,
                        onOpenDrawer = { drawerOpen = true },
                        onLockedChange = { padLocked = it },
                        onToggle = { padOn = !padOn },
                    )
                    NavTab.Command -> CommandScreen(
                        net = net,
                        offline = offline,
                        hasMac = mac.isNotEmpty(),
                        onOpenDrawer = { drawerOpen = true },
                        onWake = {
                            scope.launch {
                                net.wake(mac, store.ip)
                                delay(10_000)
                                offline = net.status() == PcState.Offline
                            }
                        },
                        onReach = { reachable -> offline = !reachable },
                    )
                    NavTab.Control -> ControlScreen(
                        net = net,
                        store = store,
                        offline = offline,
                        onOpenDrawer = { drawerOpen = true },
                        onOfflineChange = { offline = it },
                    )
                    NavTab.Settings -> SettingsScreen(
                        store = store,
                        net = net,
                        speed = speed,
                        onOpenDrawer = { drawerOpen = true },
                        onSpeed = { speed = it; store.speed = it },
                        onUnpaired = { paired = false },
                    )
                }

                // Google Gemini style seamless full-screen menu overlay
                AnimatedVisibility(
                    visible = drawerOpen,
                    enter = fadeIn(tween(180)) + slideInVertically(tween(200, easing = FastOutSlowInEasing)) { 18 },
                    exit = fadeOut(tween(150)),
                ) {
                    Column(
                        Modifier
                            .fillMaxSize()
                            .background(nx.bg)
                            .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                            .padding(horizontal = 14.dp),
                    ) {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .padding(start = 6.dp, end = 0.dp, top = 14.dp, bottom = 14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            GradientBadge(BadgeKind.Pc, size = 36.dp)
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(
                                    pcName.ifEmpty { "Windows PC" },
                                    fontSize = 18.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = nx.tx,
                                )
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    Box(
                                        Modifier
                                            .size(7.dp)
                                            .clip(CircleShape)
                                            .background(if (offline) nx.danger else nx.greenDot)
                                    )
                                    Text(
                                        if (offline) "Offline" else "Connected",
                                        fontSize = 12.5.sp,
                                        color = nx.tx2,
                                    )
                                }
                            }
                            Box(
                                Modifier
                                    .size(44.dp)
                                    .clip(CircleShape)
                                    .plainClick { drawerOpen = false },
                                contentAlignment = Alignment.Center,
                            ) {
                                StrokeIcon(StrokeKind.Close, nx.tx, size = 22.dp)
                            }
                        }

                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            NavTab.entries.forEach { tabItem ->
                                val selected = tabItem == activeTab
                                Row(
                                    Modifier
                                        .fillMaxWidth()
                                        .height(54.dp)
                                        .clip(CircleShape)
                                        .background(if (selected) nx.acc.copy(alpha = 0.16f) else Color.Transparent)
                                        .plainClick {
                                            drawerOpen = false
                                            activeTab = tabItem
                                        }
                                        .padding(horizontal = 16.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                                ) {
                                    GradientBadge(tabItem.badge, size = 30.dp)
                                    Text(
                                        tabItem.label,
                                        fontSize = 15.sp,
                                        fontWeight = FontWeight.Medium,
                                        color = nx.tx,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ScreenTopBar(
    title: String,
    onOpenDrawer: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
) {
    val nx = LocalNexusColors.current
    Row(
        Modifier
            .fillMaxWidth()
            .padding(start = 8.dp, end = 12.dp, top = 14.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier
                .size(44.dp)
                .clip(CircleShape)
                .plainClick(onOpenDrawer),
            contentAlignment = Alignment.Center,
        ) {
            StrokeIcon(StrokeKind.Menu, nx.tx, size = 22.dp)
        }
        Spacer(Modifier.width(6.dp))
        Text(
            title,
            fontSize = 20.sp,
            fontWeight = FontWeight.Medium,
            color = nx.tx,
            modifier = Modifier.weight(1f),
        )
        trailing?.invoke()
    }
}

@Composable
fun PairScreen(store: Store, net: Net, onDone: () -> Unit) {
    val nx = LocalNexusColors.current
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var err by remember { mutableStateOf<String?>(null) }

    fun doPair(ip: String, port: Int, udp: Int, key: String) {
        busy = true
        err = null
        scope.launch {
            val r = net.pair(ip, port, key, Build.MODEL)
            busy = false
            val t = r.token
            if (t != null) {
                store.ip = ip
                store.port = port
                store.udpPort = udp
                store.token = t
                store.mac = r.mac
                store.pcName = r.pcName
                onDone()
            } else {
                err = r.error
            }
        }
    }

    fun scan() {
        err = null
        val options = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .build()
        GmsBarcodeScanning.getClient(ctx, options).startScan()
            .addOnSuccessListener { b ->
                val uri = runCatching { Uri.parse(b.rawValue ?: "") }.getOrNull()
                val ip = uri?.getQueryParameter("ip")
                val key = uri?.getQueryParameter("key")
                val port = uri?.getQueryParameter("port")?.toIntOrNull() ?: 41780
                val udp = uri?.getQueryParameter("udp")?.toIntOrNull() ?: 41781
                if (uri?.scheme == "nexus" && uri.host == "pair" && !ip.isNullOrBlank() && !key.isNullOrBlank()) {
                    doPair(ip, port, udp, key)
                } else if ((b.rawValue ?: "").startsWith("WIFI:T:ADB")) {
                    err = "This is a Wireless Debugging QR. Please scan from Phone Settings > Developer Options > Wireless Debugging > Pair device with QR code."
                } else {
                    err = "This is not a Nexus pairing QR."
                }
            }
            .addOnFailureListener { err = "QR scanner is not available on this phone." }
    }

    Column(
        Modifier
            .fillMaxSize()
            .background(nx.bg)
            .padding(30.dp),
        verticalArrangement = Arrangement.Center,
    ) {
        GradientBadge(BadgeKind.Qr, size = 38.dp)
        Spacer(Modifier.height(14.dp))
        Text(
            "Connect to PC",
            fontSize = 30.sp,
            fontWeight = FontWeight.Light,
            color = nx.tx,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            "On your PC open Nexus → Phone Link, then scan the QR code.",
            fontSize = 14.sp,
            color = nx.tx2,
        )
        Spacer(Modifier.height(26.dp))
        Row(
            Modifier
                .fillMaxWidth()
                .height(54.dp)
                .clip(CircleShape)
                .background(if (busy) nx.pri.copy(alpha = 0.7f) else nx.pri)
                .plainClick { if (!busy) scan() },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Center,
        ) {
            StrokeIcon(StrokeKind.Qr, nx.onp, size = 20.dp)
            Spacer(Modifier.width(10.dp))
            Text(
                if (busy) "Connecting…" else "Scan PC QR Code",
                fontSize = 14.5.sp,
                fontWeight = FontWeight.Medium,
                color = nx.onp,
            )
        }
        err?.let {
            Spacer(Modifier.height(14.dp))
            Text(it, color = nx.danger, fontSize = 12.5.sp)
        }
    }
}

private data class Cmd(val text: String, val tags: String = "")

private val BUILT_IN = listOf(
    Cmd("Close Chrome"), Cmd("Close Spotify"),
    Cmd("Volume 20%", "sound audio"), Cmd("Volume 50%", "sound audio"), Cmd("Volume 100%", "sound audio"),
    Cmd("Mute PC", "volume sound audio"),
    Cmd("Shutdown PC", "power off"), Cmd("Shutdown in 5 seconds", "power timer off"),
    Cmd("Shutdown in 10 minutes", "power timer off"), Cmd("Shutdown in 30 minutes", "power timer off"),
    Cmd("Shutdown in 1 hour", "power timer off"), Cmd("Cancel Shutdown", "abort power stop"),
    Cmd("Restart PC", "power reboot"), Cmd("Restart in 5 minutes", "power timer reboot"),
    Cmd("Sleep PC", "power suspend"),
    Cmd("Lock PC", "power"), Cmd("Show Desktop", "minimize"),
    Cmd("Spotify Pause", "music"), Cmd("Spotify Next", "music skip"),
)

private fun suggest(q: String): List<Cmd> {
    val s = q.trim().lowercase()
    if (s.isEmpty()) return emptyList()
    return BUILT_IN.filter { c ->
        c.text.lowercase().contains(s) ||
            "${c.text} ${c.tags}".lowercase().split(' ', '%').any { it.startsWith(s) }
    }.filter { !it.text.equals(q.trim(), ignoreCase = true) }.take(5)
}

@Composable
private fun MicPulseButton(onClick: () -> Unit) {
    val nx = LocalNexusColors.current
    val anim = rememberInfiniteTransition(label = "micPulse")
    val ringScale by anim.animateFloat(
        initialValue = 1f,
        targetValue = 1.35f,
        animationSpec = infiniteRepeatable(tween(2600, easing = FastOutSlowInEasing), RepeatMode.Restart),
        label = "scale",
    )
    val ringAlpha by anim.animateFloat(
        initialValue = 0.50f,
        targetValue = 0f,
        animationSpec = infiniteRepeatable(tween(2600, easing = FastOutSlowInEasing), RepeatMode.Restart),
        label = "alpha",
    )

    Box(
        Modifier
            .size(116.dp)
            .padding(8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Canvas(
            Modifier
                .size(84.dp)
                .graphicsLayer {
                    scaleX = ringScale
                    scaleY = ringScale
                }
        ) {
            drawCircle(
                color = Color(0xFF4285F4).copy(alpha = ringAlpha),
                style = Stroke(width = 2.dp.toPx()),
            )
        }
        Box(
            Modifier
                .size(84.dp)
                .shadow(8.dp, CircleShape, ambientColor = Color(0xFF4285F4).copy(alpha = 0.25f), spotColor = Color(0xFF4285F4).copy(alpha = 0.25f))
                .clip(CircleShape)
                .background(nx.card)
                .plainClick(onClick),
            contentAlignment = Alignment.Center,
        ) {
            GoogleMicGlyph(size = 38.dp)
        }
    }
}

@Composable
fun CommandScreen(
    net: Net,
    offline: Boolean,
    hasMac: Boolean,
    onOpenDrawer: () -> Unit,
    onWake: () -> Unit,
    onReach: (Boolean) -> Unit,
) {
    val nx = LocalNexusColors.current
    val scope = rememberCoroutineScope()
    var text by remember { mutableStateOf("") }
    var inputFocused by remember { mutableStateOf(false) }
    val log = remember { mutableStateListOf<Pair<String, Reply>>() }
    var terminalAvailable by remember { mutableStateOf(net.remoteTerminalEnabled) }
    var terminalActive by remember { mutableStateOf(false) }
    var confirmTerminal by remember { mutableStateOf(false) }
    var shutdownTimerOpen by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        val st = net.status()
        onReach(st != PcState.Offline)
        terminalAvailable = net.remoteTerminalEnabled
        if (!terminalAvailable) terminalActive = false
    }

    fun sendCmd(c: String) {
        val cmd = c.trim()
        if (cmd.isEmpty()) return
        scope.launch {
            val reply = net.command(cmd)
            onReach(reply != Reply.Offline)
            log.add(0, cmd to reply)
        }
    }

    if (terminalActive) {
        RemoteTerminalView(net = net, onExit = { terminalActive = false })
        return
    }

    val speech = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        r.data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.let { sendCmd(it) }
    }
    fun listen() {
        try {
            speech.launch(
                Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                    .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            )
        } catch (_: ActivityNotFoundException) {}
    }

    val suggestions = remember(text) { suggest(text) }

    Column(Modifier.fillMaxSize().background(nx.bg)) {
        ScreenTopBar(
            title = "Command",
            onOpenDrawer = onOpenDrawer,
            trailing = if (offline) {
                {
                    Box(
                        Modifier
                            .clip(CircleShape)
                            .background(nx.card2)
                            .plainClick {
                                if (hasMac) onWake() else scope.launch { onReach(net.status() != PcState.Offline) }
                            }
                            .padding(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Text(if (hasMac) "Wake PC" else "PC offline", fontSize = 12.sp, color = nx.tx2, fontWeight = FontWeight.Medium)
                    }
                }
            } else null,
        )

        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.Center) {
                MicPulseButton { listen() }
            }

            // Input pill matching HTML `.inp`
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(50.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(nx.card)
                    .border(1.dp, if (inputFocused) nx.acc else nx.line, RoundedCornerShape(16.dp))
                    .padding(horizontal = 16.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (text.isEmpty()) {
                    Text("Type a command…", fontSize = 14.sp, color = nx.tx2)
                }
                BasicTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    textStyle = TextStyle(color = nx.tx, fontSize = 14.sp),
                    cursorBrush = SolidColor(nx.acc),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { sendCmd(text); text = "" }),
                    modifier = Modifier
                        .fillMaxWidth()
                        .onFocusChanged { inputFocused = it.isFocused },
                )
            }

            if (suggestions.isNotEmpty()) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(16.dp))
                        .background(nx.card)
                ) {
                    suggestions.forEachIndexed { idx, c ->
                        if (idx > 0) HorizontalDivider(color = nx.line, thickness = 1.dp)
                        Text(
                            c.text,
                            fontSize = 14.sp,
                            color = nx.tx,
                            modifier = Modifier
                                .fillMaxWidth()
                                .plainClick {
                                    scope.launch {
                                        text = c.text
                                        sendCmd(c.text)
                                        delay(320)
                                        text = ""
                                    }
                                }
                                .padding(horizontal = 16.dp, vertical = 13.dp),
                        )
                    }
                }
            }

            // Action Card: Shutdown Timer + optional Remote Terminal
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(horizontal = 16.dp, vertical = 6.dp),
            ) {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .plainClick { shutdownTimerOpen = true }
                        .padding(vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Timer, size = 30.dp)
                    Text("Shutdown Timer", fontWeight = FontWeight.Medium, fontSize = 14.sp, color = nx.tx, modifier = Modifier.weight(1f))
                    Text("Schedule ›", fontSize = 12.sp, color = nx.tx2)
                }

                if (terminalAvailable) {
                    HorizontalDivider(color = nx.line, thickness = 1.dp)
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .plainClick { confirmTerminal = true }
                            .padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        GradientBadge(BadgeKind.Term, size = 30.dp)
                        Text("Remote Terminal", fontWeight = FontWeight.Medium, fontSize = 14.sp, color = nx.tx, modifier = Modifier.weight(1f))
                        Text("PowerShell ›", fontSize = 12.sp, color = nx.danger)
                    }
                }
            }

            // Recent Commands Card matching HTML `.card` Recent list
            if (log.isNotEmpty()) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(nx.card)
                        .padding(horizontal = 16.dp, vertical = 6.dp),
                ) {
                    Text(
                        "Recent",
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.Medium,
                        letterSpacing = 0.3.sp,
                        color = nx.tx2,
                        modifier = Modifier.padding(top = 10.dp, bottom = 4.dp),
                    )
                    log.forEachIndexed { idx, (cmd, ok) ->
                        if (idx > 0) HorizontalDivider(color = nx.line, thickness = 1.dp)
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .plainClick { sendCmd(cmd) }
                                .padding(vertical = 11.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(cmd, fontSize = 14.sp, color = nx.tx, modifier = Modifier.weight(1f))
                            Spacer(Modifier.width(12.dp))
                            Text(
                                when (ok) {
                                    Reply.Done -> "Done"
                                    Reply.Failed -> "Failed"
                                    Reply.Offline -> "PC offline"
                                    Reply.Unauthorized -> "Unpaired"
                                },
                                fontSize = 12.sp,
                                color = if (ok == Reply.Done) nx.tx2 else nx.danger,
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }

    if (shutdownTimerOpen) {
        ShutdownTimerDialog(
            onDismiss = { shutdownTimerOpen = false },
            onSubmitCommand = { sendCmd(it) },
        )
    }

    if (confirmTerminal) {
        ConfirmModal(
            title = "Allow Terminal Access?",
            body = "Are you sure? Running terminal commands gives full PowerShell access on your PC. Pressing Back closes it immediately.",
            confirmLabel = "Allow Access",
            confirmColor = nx.danger,
            onDismiss = { confirmTerminal = false },
            onConfirm = {
                confirmTerminal = false
                terminalActive = true
            },
        )
    }
}

@Composable
private fun AudioSwitcherCard(net: Net) {
    val nx = LocalNexusColors.current
    val scope = rememberCoroutineScope()
    var devs by remember { mutableStateOf<List<AudioDev>>(emptyList()) }
    var expanded by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        devs = net.audioDevices() ?: emptyList()
    }

    val currentDev = devs.firstOrNull { it.isDefault } ?: devs.firstOrNull()

    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(20.dp))
            .background(nx.card)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            GradientBadge(BadgeKind.Spk, size = 36.dp)
            Column(Modifier.weight(1f)) {
                Text("Audio Output", fontWeight = FontWeight.Medium, fontSize = 14.5.sp, color = nx.tx)
                Text("Tap to change device", fontSize = 12.sp, color = nx.tx2)
            }
        }

        Box(Modifier.fillMaxWidth()) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(nx.card2)
                    .plainClick {
                        expanded = !expanded
                        if (devs.isEmpty()) {
                            scope.launch { devs = net.audioDevices() ?: emptyList() }
                        }
                    }
                    .padding(horizontal = 14.dp, vertical = 11.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                StrokeIcon(
                    if (currentDev?.kind == "headphones") StrokeKind.Headphones else StrokeKind.Speaker,
                    nx.tx,
                    size = 20.dp,
                )
                Column(Modifier.weight(1f)) {
                    Text(
                        currentDev?.name ?: if (devs.isEmpty()) "Loading devices…" else "Select Device",
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Medium,
                        color = nx.tx,
                        maxLines = 1,
                    )
                    Text(
                        if (devs.isNotEmpty()) "${devs.size} device${if (devs.size == 1) "" else "s"}" else "Default playback device",
                        fontSize = 12.sp,
                        color = nx.tx2,
                    )
                }
                StrokeIcon(
                    if (expanded) StrokeKind.ChevronUp else StrokeKind.ChevronDown,
                    nx.tx2,
                    size = 18.dp,
                )
            }

            DropdownMenu(
                expanded = expanded,
                onDismissRequest = { expanded = false },
                modifier = Modifier.background(nx.card2),
            ) {
                devs.forEach { dev ->
                    val isCurrent = dev.isDefault
                    DropdownMenuItem(
                        text = {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                StrokeIcon(
                                    if (dev.kind == "headphones") StrokeKind.Headphones else StrokeKind.Speaker,
                                    if (isCurrent) nx.acc else nx.tx,
                                    size = 18.dp,
                                )
                                Text(
                                    dev.name,
                                    fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal,
                                    color = if (isCurrent) nx.acc else nx.tx,
                                )
                            }
                        },
                        onClick = {
                            expanded = false
                            if (!isCurrent) {
                                scope.launch {
                                    if (net.audioSwitch(dev.id)) {
                                        devs = devs.map { it.copy(isDefault = it.id == dev.id) }
                                    }
                                }
                            }
                        },
                    )
                }
            }
        }
    }
}

@Composable
fun ControlScreen(
    net: Net,
    store: Store,
    offline: Boolean,
    onOpenDrawer: () -> Unit,
    onOfflineChange: (Boolean) -> Unit,
) {
    val nx = LocalNexusColors.current
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val mac = store.mac
    var confirmShutdown by remember { mutableStateOf(false) }

    Column(Modifier.fillMaxSize().background(nx.bg)) {
        ScreenTopBar(title = "Control", onOpenDrawer = onOpenDrawer)

        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AudioSwitcherCard(net)

            // Power & Remote Wake Card matching HTML
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Bolt, size = 36.dp)
                    Text("Power & Remote Wake", fontWeight = FontWeight.Medium, fontSize = 14.5.sp, color = nx.tx)
                }

                // Primary Wake-on-LAN pill button
                Row(
                    Modifier
                        .fillMaxWidth()
                        .height(46.dp)
                        .clip(CircleShape)
                        .background(nx.pri)
                        .plainClick {
                            if (mac.isEmpty()) {
                                Toast.makeText(ctx, "PC MAC not saved yet — connect once while PC is online", Toast.LENGTH_SHORT).show()
                            } else {
                                scope.launch {
                                    net.wake(mac, store.ip)
                                    Toast.makeText(ctx, "Wake-on-LAN packet sent", Toast.LENGTH_SHORT).show()
                                    delay(10_000)
                                    onOfflineChange(net.status() == PcState.Offline)
                                }
                            }
                        },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                ) {
                    StrokeIcon(StrokeKind.Bolt, nx.onp, size = 18.dp)
                    Text("Send Wake-on-LAN Packet", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = nx.onp)
                }

                // 3 Gradient Tile Buttons: Sleep (Blue), Lock (Amber), Restart (Teal)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    val tiles = listOf(
                        Triple(PowerTileKind.Moon, Color(0xFF5AA2FF) to Color(0xFF1A66F0), "Sleep PC"),
                        Triple(PowerTileKind.Lock, Color(0xFFFFD04D) to Color(0xFFF5A300), "Lock PC"),
                        Triple(PowerTileKind.Restart, Color(0xFF3CD6C7) to Color(0xFF0E9AA7), "Restart PC"),
                    )
                    tiles.forEach { (glyph, grad, cmd) ->
                        val shape = RoundedCornerShape(18.dp)
                        Box(
                            Modifier
                                .weight(1f)
                                .height(54.dp)
                                .shadow(2.dp, shape, ambientColor = Color.Black.copy(alpha = 0.18f))
                                .clip(shape)
                                .background(Brush.verticalGradient(listOf(grad.first, grad.second)))
                                .plainClick {
                                    scope.launch {
                                        val res = net.command(cmd)
                                        if (res == Reply.Offline) {
                                            onOfflineChange(true)
                                            Toast.makeText(ctx, "PC is offline", Toast.LENGTH_SHORT).show()
                                        }
                                    }
                                },
                            contentAlignment = Alignment.Center,
                        ) {
                            PowerTileGlyph(glyph, size = 30.dp)
                        }
                    }
                }

                // Danger Shut Down PC button
                Row(
                    Modifier
                        .fillMaxWidth()
                        .height(46.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(nx.danger.copy(alpha = 0.13f))
                        .border(1.dp, nx.danger.copy(alpha = 0.30f), RoundedCornerShape(14.dp))
                        .plainClick { confirmShutdown = true },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                ) {
                    StrokeIcon(StrokeKind.Pow, nx.danger, size = 18.dp)
                    Text("Shut Down PC", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = nx.danger)
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }

    if (confirmShutdown) {
        val targetPc = store.pcName.ifEmpty { "your PC" }
        ConfirmModal(
            title = "Shut Down PC?",
            body = "Are you sure you want to shut down $targetPc? (5s timer starts on PC)",
            confirmLabel = "Shut Down",
            confirmColor = nx.danger,
            onDismiss = { confirmShutdown = false },
            onConfirm = {
                confirmShutdown = false
                scope.launch {
                    val res = net.command("Shutdown PC")
                    Toast.makeText(
                        ctx,
                        if (res == Reply.Done) "Shutting down $targetPc…" else "Could not reach PC",
                        Toast.LENGTH_SHORT,
                    ).show()
                }
            },
        )
    }
}

@Composable
private fun NexusSwitch(checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    val nx = LocalNexusColors.current
    val trackColor by animateColorAsState(if (checked) nx.acc else nx.card2, label = "swTrack")
    val borderColor by animateColorAsState(if (checked) nx.acc else nx.tx2, label = "swBorder")
    val thumbColor by animateColorAsState(if (checked) nx.bg else nx.tx2, label = "swThumb")
    val thumbSize by animateDpAsState(if (checked) 20.dp else 16.dp, label = "swSz")
    val thumbX by animateDpAsState(if (checked) 25.dp else 5.dp, label = "swX")

    Box(
        Modifier
            .size(width = 50.dp, height = 30.dp)
            .clip(CircleShape)
            .background(trackColor)
            .border(2.dp, borderColor, CircleShape)
            .plainClick { onCheckedChange(!checked) }
    ) {
        Box(
            Modifier
                .offset(x = thumbX)
                .align(Alignment.CenterStart)
                .size(thumbSize)
                .clip(CircleShape)
                .background(thumbColor)
        )
    }
}

@Composable
fun SettingsScreen(
    store: Store,
    net: Net,
    speed: Float,
    onOpenDrawer: () -> Unit,
    onSpeed: (Float) -> Unit,
    onUnpaired: () -> Unit,
) {
    val nx = LocalNexusColors.current
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val lifecycleOwner = LocalLifecycleOwner.current
    var autoKey by remember { mutableStateOf(store.autoKeyboard) }
    var clipSync by remember { mutableStateOf(store.clipboardSync) }
    var bgEnabled by remember { mutableStateOf(ClipboardAccessibilityService.isEnabled(ctx)) }
    var shareWp by remember { mutableStateOf(store.shareWallpaper) }
    var wpPermOk by remember { mutableStateOf(WallpaperSyncHelper.hasPermission(ctx)) }

    val permLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
        CompanionNotification.update(ctx, store)
        if (shareWp && wpPermOk) {
            scope.launch { WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true) }
        }
    }

    DisposableEffect(lifecycleOwner) {
        val obs = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                bgEnabled = ClipboardAccessibilityService.isEnabled(ctx)
                wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
                CompanionNotification.update(ctx, store)
                if (shareWp && wpPermOk) {
                    scope.launch { WallpaperSyncHelper.syncIfEnabled(ctx, store, net) }
                }
            }
        }
        lifecycleOwner.lifecycle.addObserver(obs)
        onDispose { lifecycleOwner.lifecycle.removeObserver(obs) }
    }

    LaunchedEffect(clipSync) {
        bgEnabled = ClipboardAccessibilityService.isEnabled(ctx)
    }

    fun enableClipboardSync(on: Boolean) {
        clipSync = on
        store.clipboardSync = on
        if (on) {
            val missing = mutableListOf<String>()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                    missing += Manifest.permission.POST_NOTIFICATIONS
                }
                if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.READ_MEDIA_IMAGES) != PackageManager.PERMISSION_GRANTED) {
                    missing += Manifest.permission.READ_MEDIA_IMAGES
                }
            } else if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.READ_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED) {
                missing += Manifest.permission.READ_EXTERNAL_STORAGE
            }
            if (missing.isNotEmpty()) permLauncher.launch(missing.toTypedArray())
            bgEnabled = ClipboardAccessibilityService.isEnabled(ctx)
            CompanionNotification.update(ctx, store)
            scope.launch {
                ClipboardSyncHelper.syncClipboardNow(ctx, store, net, force = true)
            }
        }
    }

    fun toggleShareWallpaper(on: Boolean) {
        shareWp = on
        store.shareWallpaper = on
        if (on) {
            wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
            if (!wpPermOk) {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                    try {
                        val i = Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {
                            data = Uri.parse("package:${ctx.packageName}")
                        }
                        ctx.startActivity(i)
                    } catch (_: Exception) {
                        ctx.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                    }
                } else {
                    val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        Manifest.permission.READ_MEDIA_IMAGES
                    } else {
                        Manifest.permission.READ_EXTERNAL_STORAGE
                    }
                    permLauncher.launch(arrayOf(perm))
                }
            } else {
                scope.launch {
                    val ok = WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
                    Toast.makeText(
                        ctx,
                        if (ok) "Wallpaper synced to PC" else "Could not read current wallpaper",
                        Toast.LENGTH_SHORT,
                    ).show()
                }
            }
        }
    }

    Column(Modifier.fillMaxSize().background(nx.bg)) {
        ScreenTopBar(title = "Settings", onOpenDrawer = onOpenDrawer)

        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // Card 1: Connected PC + Unpair pill
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Pc, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Connected PC", fontSize = 12.sp, color = nx.tx2)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            Box(Modifier.size(8.dp).clip(CircleShape).background(nx.greenDot))
                            Text(
                                store.pcName.ifEmpty { "Windows PC" },
                                fontSize = 16.sp,
                                fontWeight = FontWeight.Medium,
                                color = nx.tx,
                            )
                        }
                    }
                    Box(
                        Modifier
                            .clip(CircleShape)
                            .background(nx.danger.copy(alpha = 0.13f))
                            .plainClick {
                                scope.launch {
                                    net.unpair()
                                    store.clearPairing()
                                    onUnpaired()
                                }
                            }
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                    ) {
                        Text("Unpair", fontSize = 13.sp, fontWeight = FontWeight.Medium, color = nx.danger)
                    }
                }
            }

            // Card 2: Cursor Speed Slider
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Speed, size = 36.dp)
                    Text("Cursor Speed", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx, modifier = Modifier.weight(1f))
                    Text(String.format(Locale.US, "%.1f×", speed), fontSize = 12.5.sp, color = nx.tx2)
                }
                Slider(
                    value = speed,
                    onValueChange = onSpeed,
                    valueRange = 0.5f..2.5f,
                    colors = SliderDefaults.colors(
                        thumbColor = nx.acc,
                        activeTrackColor = nx.acc,
                        inactiveTrackColor = nx.card2,
                    ),
                )
            }

            // Card 3: Auto-open Keyboard
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Kb, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Auto-open Keyboard", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text("Off = manual tap on “Keys”", fontSize = 12.sp, color = nx.tx2)
                    }
                    NexusSwitch(
                        checked = autoKey,
                        onCheckedChange = {
                            autoKey = it
                            store.autoKeyboard = it
                        },
                    )
                }
            }

            // Card 4: Clipboard Sync + status footer row
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Clip, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Clipboard Sync", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text("Sync copied text, links & screenshots to PC", fontSize = 12.sp, color = nx.tx2)
                    }
                    NexusSwitch(
                        checked = clipSync,
                        onCheckedChange = { enableClipboardSync(it) },
                    )
                }

                if (clipSync) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            if (bgEnabled) "Background auto-sync active" else "Enable Accessibility for automatic background sync",
                            fontSize = 12.sp,
                            color = if (bgEnabled) nx.green else nx.tx2,
                            modifier = Modifier.weight(1f),
                        )
                        if (!bgEnabled) {
                            Box(
                                Modifier
                                    .clip(CircleShape)
                                    .background(nx.pri)
                                    .plainClick { ctx.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
                                    .padding(horizontal = 12.dp, vertical = 7.dp),
                            ) {
                                Text("Enable", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.onp)
                            }
                        }
                        Box(
                            Modifier
                                .clip(CircleShape)
                                .background(nx.card2)
                                .plainClick {
                                    bgEnabled = ClipboardAccessibilityService.isEnabled(ctx)
                                    scope.launch {
                                        val ok = ClipboardSyncHelper.syncClipboardNow(ctx, store, net, force = true)
                                        Toast.makeText(
                                            ctx,
                                            if (ok) "Clipboard synced to PC" else "No text/link/image in clipboard",
                                            Toast.LENGTH_SHORT,
                                        ).show()
                                    }
                                }
                                .padding(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Text("Sync Now", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        }
                    }
                }
            }

            // Card 5: Optional Phone Wallpaper preview on PC
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Pc, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Show Wallpaper on PC", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text(
                            "Optional: show your wallpaper inside the PC pairing frame. Safe to leave off.",
                            fontSize = 12.sp,
                            color = nx.tx2,
                        )
                    }
                    NexusSwitch(
                        checked = shareWp,
                        onCheckedChange = { toggleShareWallpaper(it) },
                    )
                }
                if (shareWp && !wpPermOk) {
                    Text(
                        "Needs storage permission on Android to read system wallpaper (tap toggle again to grant).",
                        fontSize = 11.5.sp,
                        color = nx.tx2,
                    )
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable
private fun ConfirmModal(
    title: String,
    body: String,
    confirmLabel: String,
    confirmColor: Color,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val nx = LocalNexusColors.current
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(nx.card)
                .padding(22.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(title, fontSize = 20.sp, fontWeight = FontWeight.Medium, color = nx.tx)
            Text(body, fontSize = 13.5.sp, color = nx.tx2)
            Row(
                Modifier.fillMaxWidth().padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(18.dp, Alignment.End),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "Cancel",
                    color = nx.tx2,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.plainClick(onDismiss).padding(4.dp),
                )
                Text(
                    confirmLabel,
                    color = confirmColor,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.plainClick(onConfirm).padding(4.dp),
                )
            }
        }
    }
}
