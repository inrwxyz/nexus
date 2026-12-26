package com.inex.nexuscompanion.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.inex.nexuscompanion.AppUpdater
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.ClipboardAccessibilityService
import com.inex.nexuscompanion.ClipboardSyncHelper
import com.inex.nexuscompanion.CompanionNotification
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.NexusColors
import com.inex.nexuscompanion.PcState
import com.inex.nexuscompanion.Store
import com.inex.nexuscompanion.WallpaperSyncHelper
import kotlinx.coroutines.launch
import java.util.Locale

private fun Modifier.settingsCard(nx: NexusColors): Modifier =
    fillMaxWidth()
        .clip(RoundedCornerShape(20.dp))
        .background(nx.card)
        .border(0.75.dp, nx.line, RoundedCornerShape(20.dp))
        .padding(16.dp)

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
    val caps by net.capabilities.collectAsState()

    var autoKey by remember { mutableStateOf(store.autoKeyboard) }
    var clipSync by remember { mutableStateOf(store.clipboardSync) }
    var bgEnabled by remember { mutableStateOf(ClipboardAccessibilityService.isEnabled(ctx)) }
    var shareWp by remember { mutableStateOf(store.shareWallpaper) }
    var wpPermOk by remember { mutableStateOf(WallpaperSyncHelper.hasPermission(ctx)) }
    var autoUpdate by remember { mutableStateOf(store.autoUpdate) }
    var checkingUpdate by remember { mutableStateOf(false) }
    var downloadingUpdate by remember { mutableStateOf(false) }
    var downloadPct by remember { mutableIntStateOf(0) }
    var updateNote by remember { mutableStateOf<String?>(null) }
    val latestUpdate by AppUpdater.latestState.collectAsState()
    val appVer = remember { AppUpdater.currentVersion(ctx) }

    val wpPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val saved = WallpaperSyncHelper.savePickedUri(ctx, uri)
            val synced = saved != null && WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
            Toast.makeText(
                ctx,
                if (synced) "Wallpaper synced to PC" else "Could not read selected image",
                Toast.LENGTH_SHORT,
            ).show()
        }
    }

    val wpPermLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
        if (shareWp) {
            scope.launch {
                val ok = WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
                if (ok) {
                    Toast.makeText(ctx, "Wallpaper synced to PC", Toast.LENGTH_SHORT).show()
                } else if (wpPermOk) {
                    wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }
            }
        }
    }

    val permLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
        CompanionNotification.update(ctx, store, caps.online)
        if (shareWp) {
            scope.launch { WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true) }
        }
    }

    DisposableEffect(lifecycleOwner) {
        val obs = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                bgEnabled = ClipboardAccessibilityService.isEnabled(ctx)
                wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
                scope.launch {
                    val isOnline = net.status() != PcState.Offline
                    CompanionNotification.update(ctx, store, isOnline)
                    if (isOnline && shareWp) {
                        WallpaperSyncHelper.syncIfEnabled(ctx, store, net)
                    }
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
            CompanionNotification.update(ctx, store, caps.online)
            scope.launch { ClipboardSyncHelper.syncClipboardNow(ctx, store, net, force = true) }
        }
    }

    fun requestWallpaperPermission() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE && !Environment.isExternalStorageManager()) {
            try {
                ctx.startActivity(
                    Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION).apply {
                        data = Uri.parse("package:${ctx.packageName}")
                    },
                )
            } catch (_: Exception) {
                ctx.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
            }
            return
        }
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_IMAGES
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        if (ContextCompat.checkSelfPermission(ctx, perm) != PackageManager.PERMISSION_GRANTED) {
            wpPermLauncher.launch(arrayOf(perm))
        } else {
            wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        }
    }

    fun toggleShareWallpaper(on: Boolean) {
        shareWp = on
        store.shareWallpaper = on
        if (on) {
            wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
            scope.launch {
                val ok = WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
                if (ok) {
                    Toast.makeText(ctx, "Wallpaper synced to PC", Toast.LENGTH_SHORT).show()
                } else if (!wpPermOk) {
                    requestWallpaperPermission()
                } else {
                    wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }
            }
        } else {
            store.lastWallpaperHash = ""
            WallpaperSyncHelper.clearLocalCache(ctx)
            scope.launch { net.clearWallpaper() }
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
            // Card 1: Paired PC + Unpair
            Column(Modifier.settingsCard(nx)) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Pc, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Paired PC", fontSize = 12.sp, color = nx.tx2)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            Box(Modifier.size(8.dp).clip(CircleShape).background(if (caps.online) nx.greenDot else nx.danger))
                            Text(store.pcName.ifEmpty { "Windows PC" }, fontSize = 16.sp, fontWeight = FontWeight.Medium, color = nx.tx)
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
                                    CompanionNotification.cancel(ctx)
                                    onUnpaired()
                                }
                            }
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                    ) {
                        Text("Unpair", fontSize = 13.sp, fontWeight = FontWeight.Medium, color = nx.danger)
                    }
                }
            }

            // Card 2: Cursor Speed
            Column(
                Modifier.settingsCard(nx),
                verticalArrangement = Arrangement.spacedBy(4.dp),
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
                Box(Modifier.fillMaxWidth().height(34.dp), contentAlignment = Alignment.Center) {
                    Slider(
                        value = speed,
                        onValueChange = onSpeed,
                        valueRange = 0.5f..2.5f,
                        colors = SliderDefaults.colors(thumbColor = nx.acc, activeTrackColor = nx.acc, inactiveTrackColor = nx.card2),
                    )
                }
            }

            // Card 3: Auto-open Keyboard
            Column(Modifier.settingsCard(nx)) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Kb, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Auto-open Keyboard", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text(
                            if (caps.keyboardRelay) "Off = manual tap on “Keys”" else "Off in PC Phone Link settings",
                            fontSize = 12.sp,
                            color = nx.tx2,
                        )
                    }
                    NexusSwitch(
                        checked = autoKey && caps.keyboardRelay,
                        onCheckedChange = { want ->
                            if (!caps.keyboardRelay) {
                                Toast.makeText(ctx, "Enable Keyboard Relay in PC Phone Link settings first", Toast.LENGTH_SHORT).show()
                            } else {
                                autoKey = want
                                store.autoKeyboard = want
                            }
                        },
                    )
                }
            }

            // Card 4: Clipboard Sync
            Column(
                Modifier.settingsCard(nx),
                verticalArrangement = Arrangement.spacedBy(10.dp),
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
                    NexusSwitch(checked = clipSync, onCheckedChange = { enableClipboardSync(it) })
                }

                if (clipSync) {
                    Row(
                        Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    ) {
                        if (!bgEnabled) {
                            Box(
                                Modifier
                                    .clip(CircleShape)
                                    .background(nx.pri)
                                    .plainClick { ctx.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) }
                                    .padding(horizontal = 12.dp, vertical = 7.dp),
                            ) {
                                Text("Enable Auto-Sync", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.onp)
                            }
                        }
                        Box(
                            Modifier
                                .clip(CircleShape)
                                .background(nx.card2)
                                .border(0.75.dp, nx.line, CircleShape)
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
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                        ) {
                            Text("Sync Now", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        }
                    }
                }
            }

            // Card 5: Phone Wallpaper preview on PC
            Column(
                Modifier.settingsCard(nx),
                verticalArrangement = Arrangement.spacedBy(10.dp),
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
                            "Mirror your phone wallpaper inside PC Phone Link",
                            fontSize = 12.sp,
                            color = nx.tx2,
                        )
                    }
                    NexusSwitch(checked = shareWp, onCheckedChange = { toggleShareWallpaper(it) })
                }

                if (shareWp && !caps.hasWallpaper && !wpPermOk && !WallpaperSyncHelper.hasPickedPreview(ctx)) {
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End,
                    ) {
                        Box(
                            Modifier
                                .clip(CircleShape)
                                .background(nx.pri)
                                .plainClick { requestWallpaperPermission() }
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                        ) {
                            Text("Grant Access", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.onp)
                        }
                    }
                }
            }

            // Card 6: App Updates (GitHub Releases)
            Column(
                Modifier.settingsCard(nx),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Update, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("App Updates", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        val info = latestUpdate
                        val statusText = when {
                            downloadingUpdate -> "Downloading update… $downloadPct%"
                            checkingUpdate -> "Checking GitHub Releases…"
                            updateNote != null -> updateNote!!
                            info?.available == true -> "Update available · v${info.latestVersion}"
                            info != null && info.error == null -> "Up to date · v$appVer"
                            else -> "Auto-check on launch · v$appVer"
                        }
                        val statusColor = when {
                            info?.available == true && updateNote == null -> nx.greenDot
                            updateNote?.startsWith("Update check failed") == true || updateNote?.startsWith("Update failed") == true -> nx.danger
                            else -> nx.tx2
                        }
                        Text(statusText, fontSize = 12.sp, color = statusColor)
                    }
                    NexusSwitch(
                        checked = autoUpdate,
                        onCheckedChange = { on ->
                            autoUpdate = on
                            store.autoUpdate = on
                        },
                    )
                }

                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                ) {
                    val info = latestUpdate
                    val hasApk = info?.available == true && info.asset != null
                    val btnLabel = when {
                        downloadingUpdate -> "Downloading $downloadPct%"
                        checkingUpdate -> "Checking…"
                        hasApk -> "Install v${info!!.latestVersion}"
                        info?.available == true -> "Open release"
                        else -> "Check updates"
                    }
                    Box(
                        Modifier
                            .clip(CircleShape)
                            .background(if (info?.available == true) nx.pri else nx.card2)
                            .border(0.75.dp, nx.line, CircleShape)
                            .plainClick {
                                if (checkingUpdate || downloadingUpdate) return@plainClick
                                if (info?.available == true) {
                                    if (info.asset != null) {
                                        if (!AppUpdater.canInstallPackages(ctx)) {
                                            Toast.makeText(
                                                ctx,
                                                "Allow 'Install unknown apps' for Inex Link, then tap Install again",
                                                Toast.LENGTH_LONG,
                                            ).show()
                                            AppUpdater.openInstallPermissionSettings(ctx)
                                            return@plainClick
                                        }
                                        downloadingUpdate = true
                                        downloadPct = 0
                                        updateNote = null
                                        scope.launch {
                                            val res = AppUpdater.downloadApk(ctx, info) { pct ->
                                                ContextCompat.getMainExecutor(ctx).execute { downloadPct = pct }
                                            }
                                            downloadingUpdate = false
                                            res.onSuccess { file ->
                                                val ok = AppUpdater.launchInstaller(ctx, file)
                                                updateNote = if (ok) "Opening installer…" else "Failed to launch installer"
                                            }.onFailure { err ->
                                                updateNote = "Update failed: ${err.message ?: "error"}"
                                            }
                                        }
                                    } else {
                                        runCatching {
                                            ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(info.releaseUrl)))
                                        }
                                    }
                                } else {
                                    checkingUpdate = true
                                    updateNote = null
                                    scope.launch {
                                        val res = AppUpdater.checkLatestRelease(ctx)
                                        checkingUpdate = false
                                        updateNote = when {
                                            res.error != null -> "Update check failed (${res.error})"
                                            res.available -> null
                                            else -> "Up to date · v${res.currentVersion}"
                                        }
                                    }
                                }
                            }
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                    ) {
                        Text(
                            btnLabel,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            color = if (info?.available == true) nx.onp else nx.tx,
                        )
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }
}
