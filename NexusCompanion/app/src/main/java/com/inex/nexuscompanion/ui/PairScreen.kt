package com.inex.nexuscompanion.ui

import android.net.Uri
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.Store
import com.inex.nexuscompanion.StrokeIcon
import com.inex.nexuscompanion.StrokeKind
import kotlinx.coroutines.launch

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
                store.sharePort = net.lastSharePort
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
        Text("Connect to PC", fontSize = 30.sp, fontWeight = FontWeight.Light, color = nx.tx)
        Spacer(Modifier.height(8.dp))
        Text("On your PC open Nexus → Phone Link, then scan the QR code.", fontSize = 14.sp, color = nx.tx2)
        Spacer(Modifier.height(26.dp))
        Row(
            Modifier
                .fillMaxWidth()
                .height(54.dp)
                .clip(CircleShape)
                .background(if (busy) nx.acc.copy(alpha = 0.7f) else nx.acc)
                .plainClick { if (!busy) scan() },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.Center,
        ) {
            StrokeIcon(StrokeKind.Qr, nx.onp, size = 20.dp)
            Spacer(Modifier.width(10.dp))
            Text(
                if (busy) "Connecting…" else "Scan PC QR Code",
                fontSize = 14.5.sp,
                fontWeight = FontWeight.SemiBold,
                color = nx.onp,
            )
        }
        err?.let {
            Spacer(Modifier.height(14.dp))
            Text(it, color = nx.danger, fontSize = 12.5.sp)
        }
    }
}
