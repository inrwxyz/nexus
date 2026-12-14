package com.inex.nexuscompanion.ui

import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.ShareReceiverService
import com.inex.nexuscompanion.ShareTransport
import com.inex.nexuscompanion.Store
import java.util.Locale

@Composable
fun ShareScreen(
    store: Store,
    onOpenDrawer: () -> Unit,
) {
    val nx = LocalNexusColors.current
    val ctx = LocalContext.current
    val activeProgress by ShareTransport.activeProgress.collectAsState()
    val history by ShareTransport.recentHistory.collectAsState()
    val busy = activeProgress != null

    fun sendList(uris: List<Uri>) {
        if (uris.isEmpty()) return
        if (!store.isPaired) {
            Toast.makeText(ctx, "Pair your phone with Nexus PC first.", Toast.LENGTH_SHORT).show()
            return
        }
        ShareReceiverService.startSend(ctx, uris)
        Toast.makeText(ctx, "Sending via top notification…", Toast.LENGTH_SHORT).show()
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        sendList(uris)
    }

    Column(Modifier.fillMaxSize().background(nx.bg)) {
        ScreenTopBar(title = "Nexus Share", onOpenDrawer = onOpenDrawer)

        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 4.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .border(0.75.dp, nx.line, RoundedCornerShape(20.dp))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Share, size = 36.dp)
                    Column(Modifier.weight(1f)) {
                        Text(
                            "Send to ${store.pcName.ifEmpty { "PC" }}",
                            fontWeight = FontWeight.Medium,
                            fontSize = 15.sp,
                            color = nx.tx,
                        )
                        Text(
                            "End-to-end encrypted local Wi-Fi transfer (Port ${store.sharePort})",
                            fontSize = 12.sp,
                            color = nx.tx2,
                        )
                    }
                }

                Box(
                    Modifier
                        .fillMaxWidth()
                        .height(48.dp)
                        .clip(CircleShape)
                        .background(if (busy) nx.acc.copy(alpha = 0.65f) else nx.acc)
                        .plainClick { if (!busy) picker.launch(arrayOf("*/*")) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        if (busy) "Streaming encrypted…" else "Pick Files to Send to PC",
                        fontSize = 14.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = nx.onp,
                    )
                }

                activeProgress?.let { p ->
                    val progressFloat = (p.pct / 100f).coerceIn(0f, 1f)
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            p.fileName,
                            fontSize = 12.5.sp,
                            color = nx.tx,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        LinearProgressIndicator(
                            progress = { progressFloat },
                            modifier = Modifier.fillMaxWidth().height(5.dp).clip(CircleShape),
                            color = nx.acc,
                            trackColor = nx.card2,
                        )
                        Text(
                            String.format(Locale.US, "%d%% · %.1f MB/s", p.pct, p.mbps),
                            fontSize = 11.5.sp,
                            color = nx.tx2,
                        )
                    }
                }
            }

            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .border(0.75.dp, nx.line, RoundedCornerShape(20.dp))
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text("System Share Sheet", fontSize = 14.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                Text(
                    "From Gallery or Files, tap Share → Send to Nexus PC. Live progress stays in your top notification.",
                    fontSize = 12.sp,
                    color = nx.tx2,
                )
            }

            if (history.isNotEmpty()) {
                Column(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(20.dp))
                        .background(nx.card)
                        .border(0.75.dp, nx.line, RoundedCornerShape(20.dp))
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                ) {
                    Text("Recent Transfers", fontSize = 12.5.sp, fontWeight = FontWeight.Medium, color = nx.tx2)
                    history.forEachIndexed { idx, rec ->
                        if (idx > 0) HorizontalDivider(color = nx.line, thickness = 1.dp)
                        Row(
                            Modifier.fillMaxWidth().padding(vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Box(
                                Modifier
                                    .size(8.dp)
                                    .clip(CircleShape)
                                    .background(if (rec.ok) nx.greenDot else nx.danger)
                            )
                            Column(Modifier.weight(1f)) {
                                Text(rec.name, fontSize = 13.5.sp, color = nx.tx, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(rec.detail, fontSize = 11.5.sp, color = nx.tx2)
                            }
                            if (rec.sizeBytes > 0) {
                                Text(
                                    formatBytes(rec.sizeBytes),
                                    fontSize = 11.5.sp,
                                    color = nx.tx2,
                                )
                            }
                        }
                    }
                }
            }

            Spacer(Modifier.height(16.dp))
        }
    }
}

private fun formatBytes(b: Long): String {
    if (b >= 1024L * 1024L * 1024L) return String.format(Locale.US, "%.1f GB", b / (1024.0 * 1024.0 * 1024.0))
    if (b >= 1024L * 1024L) return String.format(Locale.US, "%.1f MB", b / (1024.0 * 1024.0))
    if (b >= 1024L) return "${b / 1024L} KB"
    return "$b B"
}
