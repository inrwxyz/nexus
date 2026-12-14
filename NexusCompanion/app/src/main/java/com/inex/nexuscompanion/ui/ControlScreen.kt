package com.inex.nexuscompanion.ui

import android.widget.Toast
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import com.inex.nexuscompanion.AudioDev
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.PcState
import com.inex.nexuscompanion.PowerTileGlyph
import com.inex.nexuscompanion.PowerTileKind
import com.inex.nexuscompanion.Reply
import com.inex.nexuscompanion.Store
import com.inex.nexuscompanion.StrokeIcon
import com.inex.nexuscompanion.StrokeKind
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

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

                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    val tiles = listOf(
                        Triple(PowerTileKind.Moon, "Sleep", "Sleep PC"),
                        Triple(PowerTileKind.Lock, "Lock", "Lock PC"),
                        Triple(PowerTileKind.Restart, "Restart", "Restart PC"),
                    )
                    tiles.forEach { (glyph, label, cmd) ->
                        val shape = RoundedCornerShape(16.dp)
                        Column(
                            Modifier
                                .weight(1f)
                                .height(62.dp)
                                .clip(shape)
                                .background(nx.card2)
                                .border(0.85.dp, nx.line, shape)
                                .plainClick {
                                    scope.launch {
                                        val res = net.command(cmd)
                                        if (res == Reply.Offline) {
                                            onOfflineChange(true)
                                            Toast.makeText(ctx, "PC is offline", Toast.LENGTH_SHORT).show()
                                        }
                                    }
                                },
                            verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            PowerTileGlyph(glyph, tint = nx.tx, holeColor = nx.card2, size = 24.dp)
                            Text(label, fontSize = 11.sp, fontWeight = FontWeight.Medium, color = nx.tx2)
                        }
                    }
                }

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
