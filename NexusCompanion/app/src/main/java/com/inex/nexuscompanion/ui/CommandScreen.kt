package com.inex.nexuscompanion.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.speech.RecognizerIntent
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.inex.nexuscompanion.BadgeKind
import com.inex.nexuscompanion.GoogleMicGlyph
import com.inex.nexuscompanion.GradientBadge
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.Net
import com.inex.nexuscompanion.PcState
import com.inex.nexuscompanion.RemoteTerminalView
import com.inex.nexuscompanion.Reply
import com.inex.nexuscompanion.ShutdownTimerDialog
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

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

    Box(Modifier.size(116.dp).padding(8.dp), contentAlignment = Alignment.Center) {
        Canvas(
            Modifier
                .size(84.dp)
                .graphicsLayer {
                    scaleX = ringScale
                    scaleY = ringScale
                }
        ) {
            drawCircle(color = nx.tx.copy(alpha = ringAlpha), style = Stroke(width = 2.dp.toPx()))
        }
        Box(
            Modifier
                .size(84.dp)
                .shadow(6.dp, CircleShape, ambientColor = nx.tx.copy(alpha = 0.08f), spotColor = nx.tx.copy(alpha = 0.08f))
                .clip(CircleShape)
                .background(nx.card)
                .border(0.85.dp, nx.line, CircleShape)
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
    val ctx = LocalContext.current
    val scope = rememberCoroutineScope()
    val caps by net.capabilities.collectAsState()
    var text by remember { mutableStateOf("") }
    var inputFocused by remember { mutableStateOf(false) }
    val log = remember { mutableStateListOf<Pair<String, Reply>>() }
    var terminalActive by remember { mutableStateOf(false) }
    var confirmTerminal by remember { mutableStateOf(false) }
    var shutdownTimerOpen by remember { mutableStateOf(false) }
    val terminalAvailable = caps.remoteTerminal

    LaunchedEffect(Unit) {
        val st = net.status()
        onReach(st != PcState.Offline)
    }

    LaunchedEffect(terminalAvailable) {
        if (!terminalAvailable) {
            terminalActive = false
            confirmTerminal = false
        }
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
                    modifier = Modifier.fillMaxWidth().onFocusChanged { inputFocused = it.isFocused },
                )
            }

            if (suggestions.isNotEmpty()) {
                Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(nx.card)) {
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

            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(20.dp))
                    .background(nx.card)
                    .padding(horizontal = 16.dp, vertical = 6.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth().plainClick { shutdownTimerOpen = true }.padding(vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Timer, size = 30.dp)
                    Text("Shutdown Timer", fontWeight = FontWeight.Medium, fontSize = 14.sp, color = nx.tx, modifier = Modifier.weight(1f))
                    Text("Schedule ›", fontSize = 12.sp, color = nx.tx2)
                }

                HorizontalDivider(color = nx.line, thickness = 1.dp)
                Row(
                    Modifier.fillMaxWidth().plainClick {
                        if (terminalAvailable) {
                            confirmTerminal = true
                        } else {
                            Toast.makeText(ctx, "Remote Terminal is Off in PC Phone Link settings", Toast.LENGTH_SHORT).show()
                        }
                    }.padding(vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    GradientBadge(BadgeKind.Term, size = 30.dp)
                    Text(
                        "Remote Terminal",
                        fontWeight = FontWeight.Medium,
                        fontSize = 14.sp,
                        color = if (terminalAvailable) nx.tx else nx.tx2,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        if (terminalAvailable) "PowerShell ›" else "Off",
                        fontSize = 12.sp,
                        color = if (terminalAvailable) nx.danger else nx.tx2,
                    )
                }
            }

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
                            Modifier.fillMaxWidth().plainClick { sendCmd(cmd) }.padding(vertical = 11.dp),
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
        ShutdownTimerDialog(onDismiss = { shutdownTimerOpen = false }, onSubmitCommand = { sendCmd(it) })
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
