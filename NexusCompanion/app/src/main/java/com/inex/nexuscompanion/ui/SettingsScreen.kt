package com.inex.nexuscompanion.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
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
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.ClipboardAccessibilityService
import com.inex.nexuscompanion.ClipboardSyncHelper
import com.inex.nexuscompanion.CompanionNotification
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.ShareReceiverService
import com.inex.nexuscompanion.Store
import com.inex.nexuscompanion.WallpaperSyncHelper
import kotlinx.coroutines.launch
import java.util.Locale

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
    var shareBg by remember { mutableStateOf(store.shareBgEnabled) }
    var shareWp by remember { mutableStateOf(store.shareWallpaper) }
    var wpPermOk by remember { mutableStateOf(WallpaperSyncHelper.hasPermission(ctx)) }
    var wpHasLocal by remember { mutableStateOf(WallpaperSyncHelper.hasPickedPreview(ctx)) }

    val wpPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val saved = WallpaperSyncHelper.savePickedUri(ctx, uri)
            wpHasLocal = WallpaperSyncHelper.hasPickedPreview(ctx)
            val synced = saved != null && WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
            Toast.makeText(
                ctx,
                if (synced) "Wallpaper synced to PC" else "Could not read selected image",
                Toast.LENGTH_SHORT,
            ).show()
        }
    }

    val permLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
        CompanionNotification.update(ctx, store)
        ShareReceiverService.sync(ctx, store)
        if (shareWp) {
            scope.launch {
                val ok = WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
                if (!ok && !wpHasLocal) {
                    wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                }
            }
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

    fun requestNotifPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            permLauncher.launch(arrayOf(Manifest.permission.POST_NOTIFICATIONS))
        }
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
            scope.launch { ClipboardSyncHelper.syncClipboardNow(ctx, store, net, force = true) }
        }
    }

    fun toggleShareWallpaper(on: Boolean) {
        shareWp = on
        store.shareWallpaper = on
        if (on) {
            wpPermOk = WallpaperSyncHelper.hasPermission(ctx)
            wpHasLocal = WallpaperSyncHelper.hasPickedPreview(ctx)
            scope.launch {
                val ok = WallpaperSyncHelper.syncIfEnabled(ctx, store, net, force = true)
                if (ok) {
                    Toast.makeText(ctx, "Wallpaper synced to PC", Toast.LENGTH_SHORT).show()
                } else {
                    wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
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
            // Card 1: Paired PC + Unpair
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp)) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Pc, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Paired PC", fontSize = 12.sp, color = nx.tx2)
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                            Box(Modifier.size(8.dp).clip(CircleShape).background(nx.greenDot))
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
                                    ShareReceiverService.sync(ctx, store)
                                    onUnpaired()
                                }
                            }
                            .padding(horizontal = 14.dp, vertical = 7.dp),
                    ) {
                        Text("Unpair", fontSize = 13.sp, fontWeight = FontWeight.Medium, color = nx.danger)
                    }
                }
            }

            // Card 2: Nexus Share Background Receiver (opt-in)
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp)) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Share, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Receive Files in Background", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text("Optional: allow PC → Phone files while phone is locked", fontSize = 12.sp, color = nx.tx2)
                    }
                    NexusSwitch(
                        checked = shareBg,
                        onCheckedChange = {
                            shareBg = it
                            store.shareBgEnabled = it
                            if (it) requestNotifPermissionIfNeeded()
                            ShareReceiverService.sync(ctx, store)
                        },
                    )
                }
            }

            // Card 3: Cursor Speed
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp),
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
                    colors = SliderDefaults.colors(thumbColor = nx.acc, activeTrackColor = nx.acc, inactiveTrackColor = nx.card2),
                )
            }

            // Card 4: Auto-open Keyboard
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp)) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Kb, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Auto-open Keyboard", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text(
                            if (caps.keyboardRelay) "Off = manual tap on “Keys”" else "Off (Keyboard Relay disabled in PC settings)",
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

            // Card 4b: Live PC Phone Link Controls (shows Off clearly instead of vanishing)
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Tune, size = 36.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("PC Phone Link Features", fontSize = 14.5.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        Text("Synced live from your PC settings", fontSize = 12.sp, color = nx.tx2)
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(
                        "Trackpad" to caps.touchpad,
                        "Keyboard" to caps.keyboardRelay,
                        "Terminal" to caps.remoteTerminal,
                    ).forEach { (label, on) ->
                        Column(
                            Modifier
                                .weight(1f)
                                .clip(RoundedCornerShape(12.dp))
                                .background(nx.card2)
                                .border(0.75.dp, nx.line, RoundedCornerShape(12.dp))
                                .padding(horizontal = 8.dp, vertical = 8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Text(label, fontSize = 11.5.sp, color = nx.tx2)
                            Text(
                                if (on) "On" else "Off",
                                fontSize = 12.5.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = if (on) nx.tx else nx.tx2,
                            )
                        }
                    }
                }
            }

            // Card 5: Clipboard Sync
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp),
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
                    NexusSwitch(checked = clipSync, onCheckedChange = { enableClipboardSync(it) })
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

            // Card 6: Phone Wallpaper preview on PC
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(nx.card).padding(16.dp),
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
                            if (shareWp && (caps.hasWallpaper || wpHasLocal)) "Showing inside PC pairing frame" else "Pick an image or mirror phone wallpaper to PC",
                            fontSize = 12.sp,
                            color = nx.tx2,
                        )
                    }
                    NexusSwitch(checked = shareWp, onCheckedChange = { toggleShareWallpaper(it) })
                }
                if (shareWp) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                        Box(
                            Modifier
                                .clip(CircleShape)
                                .background(nx.card2)
                                .border(0.75.dp, nx.line, CircleShape)
                                .plainClick {
                                    wpPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                }
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                        ) {
                            Text(if (wpHasLocal) "Change Image" else "Pick Image", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                        }
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }
}
