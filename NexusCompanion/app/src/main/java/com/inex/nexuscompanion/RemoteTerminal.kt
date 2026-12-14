package com.inex.nexuscompanion

import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.inex.nexuscompanion.ui.plainClick
import kotlinx.coroutines.launch

private data class TerminalEntry(val cmd: String, val output: String, val exitCode: Int, val isError: Boolean)

@Composable
fun RemoteTerminalView(net: Net, onExit: () -> Unit) {
    val nx = LocalNexusColors.current
    val scope = rememberCoroutineScope()
    var input by remember { mutableStateOf("") }
    var running by remember { mutableStateOf(false) }
    val entries = remember { mutableStateListOf<TerminalEntry>() }

    BackHandler(enabled = true) { onExit() }
    DisposableEffect(Unit) { onDispose { onExit() } }

    fun submit() {
        val cmd = input.trim()
        if (cmd.isEmpty() || running) return
        input = ""
        running = true
        scope.launch {
            val res = net.runTerminal(cmd)
            running = false
            val text = when {
                !res.error.isNullOrBlank() -> res.error
                res.output.isNotBlank() -> res.output
                else -> "(done, exit ${res.exitCode})"
            }
            entries.add(TerminalEntry(cmd, text, res.exitCode, !res.ok || res.exitCode != 0))
            if (!net.remoteTerminalEnabled) onExit()
        }
    }

    Column(
        Modifier
            .fillMaxSize()
            .padding(horizontal = 14.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(nx.card)
                .border(1.dp, nx.line, RoundedCornerShape(16.dp))
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(nx.greenDot))
            Spacer(Modifier.width(10.dp))
            Text(
                "PowerShell Terminal",
                color = nx.tx,
                fontFamily = FontFamily.Monospace,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
            )
            Box(
                Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .background(nx.card2)
                    .plainClick { entries.clear() }
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            ) {
                Text("Clear", color = nx.tx2, fontSize = 11.5.sp, fontWeight = FontWeight.Medium)
            }
            Spacer(Modifier.width(6.dp))
            Box(
                Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .background(nx.danger.copy(alpha = 0.14f))
                    .plainClick { onExit() }
                    .padding(horizontal = 10.dp, vertical = 6.dp),
            ) {
                Text("Exit", color = nx.danger, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
            }
        }

        LazyColumn(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .clip(RoundedCornerShape(20.dp))
                .background(Color(0xFF050507))
                .border(1.dp, nx.line, RoundedCornerShape(20.dp))
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (entries.isEmpty()) {
                item {
                    Text(
                        "Remote PowerShell ready. Any command you run executes on your PC.\nPress Back or Exit to close session.",
                        color = Color(0xFF7B818C),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                    )
                }
            }
            items(entries) { e ->
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(
                        "PS > ${e.cmd}",
                        color = Color(0xFFF5F5F7),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        e.output,
                        color = if (e.isError) Color(0xFFFCA5A5) else Color(0xFFE5E7EB),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.5.sp,
                    )
                }
            }
        }

        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                Modifier
                    .weight(1f)
                    .height(48.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(nx.card)
                    .border(1.dp, nx.line, RoundedCornerShape(16.dp))
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (input.isEmpty()) {
                    Text("PS > command…", fontFamily = FontFamily.Monospace, fontSize = 12.5.sp, color = nx.tx2)
                }
                BasicTextField(
                    value = input,
                    onValueChange = { input = it },
                    singleLine = true,
                    textStyle = TextStyle(color = nx.tx, fontFamily = FontFamily.Monospace, fontSize = 13.sp),
                    cursorBrush = SolidColor(nx.acc),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                    keyboardActions = KeyboardActions(onSend = { submit() }),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            Box(
                Modifier
                    .height(48.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(if (!running && input.isNotBlank()) nx.pri else nx.card2)
                    .plainClick { submit() }
                    .padding(horizontal = 18.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (running) "..." else "Run",
                    fontSize = 13.5.sp,
                    fontWeight = FontWeight.Medium,
                    color = if (!running && input.isNotBlank()) nx.onp else nx.tx2,
                )
            }
        }
    }
}

@Composable
fun ShutdownTimerDialog(
    onDismiss: () -> Unit,
    onSubmitCommand: (String) -> Unit,
) {
    val nx = LocalNexusColors.current
    var amount by remember { mutableStateOf("10") }
    var unit by remember { mutableStateOf("minutes") }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Column(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 22.dp)
                .clip(RoundedCornerShape(28.dp))
                .background(nx.card)
                .padding(22.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Shutdown Timer", fontSize = 20.sp, fontWeight = FontWeight.Medium, color = nx.tx)
            Text(
                "Schedule PC shutdown or cancel an active timer.",
                fontSize = 13.sp,
                color = nx.tx2,
            )

            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                listOf(
                    "5s" to "Shutdown in 5 seconds",
                    "5m" to "Shutdown in 5 minutes",
                    "30m" to "Shutdown in 30 minutes",
                    "1h" to "Shutdown in 1 hour",
                ).forEach { (lbl, cmd) ->
                    Box(
                        Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(10.dp))
                            .background(nx.card2)
                            .plainClick {
                                onDismiss()
                                onSubmitCommand(cmd)
                            }
                            .padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(lbl, fontSize = 13.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                    }
                }
            }

            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Box(
                    Modifier
                        .weight(1.4f)
                        .height(44.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(nx.card)
                        .border(1.dp, nx.line, RoundedCornerShape(16.dp))
                        .padding(horizontal = 16.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    BasicTextField(
                        value = amount,
                        onValueChange = { v -> amount = v.filter { it.isDigit() }.take(4) },
                        singleLine = true,
                        textStyle = TextStyle(color = nx.tx, fontSize = 14.sp),
                        cursorBrush = SolidColor(nx.acc),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                listOf("seconds" to "Sec", "minutes" to "Min", "hours" to "Hr").forEach { (u, lbl) ->
                    val sel = unit == u
                    Box(
                        Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (sel) nx.pri else nx.card2)
                            .plainClick { unit = u }
                            .padding(vertical = 8.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            lbl,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            color = if (sel) nx.onp else nx.tx,
                        )
                    }
                }
            }

            Box(
                Modifier
                    .fillMaxWidth()
                    .height(40.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(nx.danger.copy(alpha = 0.13f))
                    .border(1.dp, nx.danger.copy(alpha = 0.30f), RoundedCornerShape(14.dp))
                    .plainClick {
                        onDismiss()
                        onSubmitCommand("Cancel Shutdown")
                    },
                contentAlignment = Alignment.Center,
            ) {
                Text("Cancel Active Shutdown", color = nx.danger, fontSize = 13.sp, fontWeight = FontWeight.Medium)
            }

            Row(
                Modifier.fillMaxWidth().padding(top = 2.dp),
                horizontalArrangement = Arrangement.spacedBy(18.dp, Alignment.End),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "Close",
                    color = nx.acc,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.plainClick(onDismiss).padding(vertical = 4.dp, horizontal = 4.dp),
                )
                Text(
                    "Set Timer",
                    color = nx.acc,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.plainClick {
                        val n = amount.toIntOrNull()?.coerceAtLeast(1) ?: 10
                        onDismiss()
                        onSubmitCommand("Shutdown in $n $unit")
                    }.padding(vertical = 4.dp, horizontal = 4.dp),
                )
            }
        }
    }
}
