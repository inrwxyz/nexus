package com.inex.nexuscompanion.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.CompanionNotification
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.PcState
import com.inex.nexuscompanion.ShareReceiverService
import com.inex.nexuscompanion.ShareTransport
import com.inex.nexuscompanion.Store
import com.inex.nexuscompanion.StrokeIcon
import com.inex.nexuscompanion.StrokeKind
import com.inex.nexuscompanion.TrackpadScreen
import com.inex.nexuscompanion.WallpaperSyncHelper
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private enum class NavTab(val label: String, val badge: BadgeKind) {
    Trackpad("Touchpad", BadgeKind.Pad),
    Share("Share", BadgeKind.Share),
    Command("Command", BadgeKind.Term),
    Control("Control", BadgeKind.Tune),
    Settings("Settings", BadgeKind.Cog),
}

@Composable
fun NexusApp(store: Store, net: Net) {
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
    val caps by net.capabilities.collectAsState()

    DisposableEffect(net) {
        net.onUnauthorized = {
            store.clearPairing()
            ShareReceiverService.sync(ctx, store)
            ShareTransport.stopReceiver()
            paired = false
            padLocked = false
            drawerOpen = false
        }
        net.onShareWake = {
            if (store.isPaired) ShareTransport.ensureReceiverRunning(ctx, store)
        }
        net.onStatusSyncRequested = {
            if (store.isPaired) {
                scope.launch {
                    offline = net.status() == PcState.Offline
                    if (store.shareWallpaper && !offline) {
                        WallpaperSyncHelper.syncIfEnabled(ctx, store, net)
                    }
                }
            }
        }
        onDispose {
            net.onUnauthorized = null
            net.onShareWake = null
            net.onStatusSyncRequested = null
        }
    }

    LaunchedEffect(paired) {
        if (paired) {
            net.configure(store.ip, store.port, store.token, store.udpPort)
            offline = net.status() == PcState.Offline
            val online = !offline
            ShareTransport.ensureReceiverRunning(ctx, store)
            if (net.lastMac.isNotEmpty()) { store.mac = net.lastMac; mac = net.lastMac }
            if (net.lastPcName.isNotEmpty()) { store.pcName = net.lastPcName; pcName = net.lastPcName }
            if (net.lastSharePort in 1024..65535) { store.sharePort = net.lastSharePort }
            ShareReceiverService.sync(ctx, store, online)
            if (store.shareWallpaper && online) {
                WallpaperSyncHelper.syncIfEnabled(ctx, store, net)
            }
        } else {
            CompanionNotification.cancel(ctx)
            ShareReceiverService.sync(ctx, store, false)
            ShareTransport.stopReceiver()
            net.clear()
            activeTab = NavTab.Trackpad
            drawerOpen = false
        }
    }

    LaunchedEffect(paired, offline) {
        if (paired) {
            ShareReceiverService.sync(ctx, store, !offline)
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
                        pcTrackpadOn = caps.touchpad,
                        pcKeyboardOn = caps.keyboardRelay,
                        onOpenDrawer = { drawerOpen = true },
                        onLockedChange = { padLocked = it },
                        onToggle = { padOn = !padOn },
                    )
                    NavTab.Share -> ShareScreen(
                        store = store,
                        onOpenDrawer = { drawerOpen = true },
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
                                Text(pcName.ifEmpty { "Windows PC" }, fontSize = 18.sp, fontWeight = FontWeight.SemiBold, color = nx.tx)
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    Box(Modifier.size(7.dp).clip(CircleShape).background(if (offline) nx.danger else nx.greenDot))
                                    Text(if (offline) "Offline" else "Online", fontSize = 12.5.sp, color = nx.tx2)
                                }
                            }
                            Box(
                                Modifier.size(44.dp).clip(CircleShape).plainClick { drawerOpen = false },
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
                                    Text(tabItem.label, fontSize = 15.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
