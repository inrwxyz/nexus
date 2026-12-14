package com.inex.nexuscompanion

import android.content.pm.ActivityInfo
import android.graphics.Rect
import android.os.Build
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.widget.Toast
import com.inex.nexuscompanion.ui.findActivity
import com.inex.nexuscompanion.ui.plainClick
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.abs

private const val MOVE_GAIN = 1.4f
private const val MOVE_ACCEL = 0.12f
private const val MOVE_GAIN_MAX = 4.2f
private const val SCROLL_GAIN = 0.6f
private const val NATURAL_SCROLL = true
private const val TAP_MAX_MS = 320L
private const val HOLD_MS = 350L

@Composable
fun TrackpadScreen(
    net: Net,
    speed: Float,
    enabled: Boolean,
    locked: Boolean,
    autoKeyboard: Boolean = false,
    pcTrackpadOn: Boolean = true,
    pcKeyboardOn: Boolean = true,
    onOpenDrawer: () -> Unit,
    onLockedChange: (Boolean) -> Unit,
    onToggle: () -> Unit,
) {
    val nx = LocalNexusColors.current
    val view = LocalView.current
    val ctx = LocalContext.current
    val userSpeed by rememberUpdatedState(speed)
    val effectivePadOn = enabled && pcTrackpadOn

    var keyboardOpen by remember { mutableStateOf(false) }
    var textInput by remember { mutableStateOf("") }
    val focusRequester = remember { FocusRequester() }
    val keyboardController = LocalSoftwareKeyboardController.current

    LaunchedEffect(pcKeyboardOn) {
        if (!pcKeyboardOn) keyboardOpen = false
    }

    DisposableEffect(autoKeyboard, pcKeyboardOn) {
        net.onAutoKeyboard = if (autoKeyboard && pcKeyboardOn) { open -> keyboardOpen = open } else null
        onDispose { net.onAutoKeyboard = null }
    }

    DisposableEffect(Unit) {
        view.keepScreenOn = true
        onDispose {
            view.keepScreenOn = false
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) view.systemGestureExclusionRects = emptyList()
        }
    }

    DisposableEffect(locked) {
        val act = ctx.findActivity()
        if (act != null) {
            act.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            if (locked) {
                val c = WindowCompat.getInsetsController(act.window, view)
                c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                c.hide(WindowInsetsCompat.Type.systemBars())
                try { act.startLockTask() } catch (_: Exception) {}
            }
        }
        onDispose {
            if (locked && act != null) {
                try { act.stopLockTask() } catch (_: Exception) {}
                act.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
                WindowCompat.getInsetsController(act.window, view).show(WindowInsetsCompat.Type.systemBars())
            }
        }
    }
    BackHandler(enabled = locked) { /* swallowed while locked */ }

    LaunchedEffect(keyboardOpen) {
        if (keyboardOpen) {
            delay(100)
            try {
                focusRequester.requestFocus()
                keyboardController?.show()
            } catch (_: Exception) {}
        } else {
            try {
                keyboardController?.hide()
            } catch (_: Exception) {}
        }
    }

    val doEnter = {
        net.key("enter")
        textInput = ""
        if (autoKeyboard) {
            keyboardOpen = false
            keyboardController?.hide()
        }
    }

    Column(Modifier.fillMaxSize().background(nx.bg)) {
        if (!locked) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .padding(start = 10.dp, end = 16.dp, top = 14.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .plainClick(onOpenDrawer),
                    contentAlignment = Alignment.Center,
                ) {
                    StrokeIcon(StrokeKind.Menu, nx.tx, size = 21.dp)
                }

                Spacer(Modifier.weight(1f))

                val pillShape = RoundedCornerShape(20.dp)

                Row(
                    Modifier
                        .clip(pillShape)
                        .background(if (keyboardOpen && pcKeyboardOn) nx.pri else nx.card2)
                        .border(1.dp, if (keyboardOpen && pcKeyboardOn) nx.pri else nx.line, pillShape)
                        .plainClick {
                            if (pcKeyboardOn) {
                                keyboardOpen = !keyboardOpen
                            } else {
                                Toast.makeText(ctx, "Keyboard Relay is Off in PC settings", Toast.LENGTH_SHORT).show()
                            }
                        }
                        .padding(horizontal = 11.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    val fg = if (!pcKeyboardOn) nx.tx2 else if (keyboardOpen) nx.onp else nx.tx
                    StrokeIcon(StrokeKind.Kb, fg, size = 14.dp)
                    Text(if (pcKeyboardOn) "Keys" else "Keys · Off", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = fg)
                }

                Row(
                    Modifier
                        .clip(pillShape)
                        .background(nx.card2)
                        .border(1.dp, nx.line, pillShape)
                        .plainClick { onLockedChange(true) }
                        .padding(horizontal = 11.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    StrokeIcon(StrokeKind.Lock, nx.tx, size = 14.dp)
                    Text("Lock", fontSize = 12.sp, fontWeight = FontWeight.Medium, color = nx.tx)
                }

                Box(
                    Modifier
                        .clip(pillShape)
                        .background(if (effectivePadOn) nx.pri else nx.card2)
                        .border(1.dp, if (effectivePadOn) nx.pri else nx.line, pillShape)
                        .plainClick {
                            if (pcTrackpadOn) {
                                onToggle()
                            } else {
                                Toast.makeText(ctx, "Wireless Trackpad is Off in PC settings", Toast.LENGTH_SHORT).show()
                            }
                        }
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        when {
                            !pcTrackpadOn -> "Off on PC"
                            enabled -> "On"
                            else -> "Off"
                        },
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        color = if (effectivePadOn) nx.onp else nx.tx2,
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = keyboardOpen,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .then(if (locked) Modifier.displayCutoutPadding().padding(top = 8.dp) else Modifier)
                    .padding(horizontal = 12.dp, vertical = 6.dp)
                    .clip(RoundedCornerShape(18.dp))
                    .background(nx.card)
                    .border(1.dp, nx.line, RoundedCornerShape(18.dp))
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Row(
                    Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val quickKeys = listOf(
                        "Esc" to { net.key("escape") },
                        "Tab" to { net.key("tab") },
                        "↑" to { net.key("up") },
                        "↓" to { net.key("down") },
                        "←" to { net.key("left") },
                        "→" to { net.key("right") },
                    )
                    quickKeys.forEach { (lbl, action) ->
                        Box(
                            Modifier
                                .clip(RoundedCornerShape(9.dp))
                                .background(nx.card2)
                                .plainClick {
                                    view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                                    action()
                                }
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(lbl, fontSize = 12.sp, color = nx.tx)
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    Box(
                        Modifier
                            .size(28.dp)
                            .clip(CircleShape)
                            .background(nx.card2)
                            .plainClick {
                                keyboardOpen = false
                                keyboardController?.hide()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        StrokeIcon(StrokeKind.Close, nx.tx2, size = 14.dp)
                    }
                }

                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(nx.bg)
                        .border(1.dp, nx.line, RoundedCornerShape(10.dp))
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) {
                        if (textInput.isEmpty()) {
                            Text("Type here (sends keys live to PC)…", fontSize = 12.sp, color = nx.tx2)
                        }
                        BasicTextField(
                            value = textInput,
                            onValueChange = { newText ->
                                val old = textInput
                                var prefix = 0
                                val maxPrefix = minOf(old.length, newText.length)
                                while (prefix < maxPrefix && old[prefix] == newText[prefix]) {
                                    prefix++
                                }
                                if (prefix > 0 && Character.isHighSurrogate(old[prefix - 1])) {
                                    prefix--
                                }
                                val delCount = if (prefix < old.length) {
                                    Character.codePointCount(old, prefix, old.length)
                                } else 0
                                repeat(delCount) { net.key("backspace") }
                                if (prefix < newText.length) {
                                    net.text(newText.substring(prefix))
                                }
                                textInput = newText
                            },
                            textStyle = TextStyle(color = nx.tx, fontSize = 13.5.sp),
                            cursorBrush = SolidColor(nx.acc),
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                            keyboardActions = KeyboardActions(onSend = { doEnter() }),
                            modifier = Modifier.fillMaxWidth().focusRequester(focusRequester),
                        )
                    }
                    Spacer(Modifier.width(8.dp))
                    Box(
                        Modifier
                            .clip(RoundedCornerShape(8.dp))
                            .background(if (textInput.isNotEmpty()) nx.pri else nx.card2)
                            .plainClick { doEnter() }
                            .padding(horizontal = 10.dp, vertical = 5.dp),
                    ) {
                        Text(
                            "Enter ↵",
                            fontSize = 11.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = if (textInput.isNotEmpty()) nx.onp else nx.tx2,
                        )
                    }
                }
            }
        }

        val padShape = RoundedCornerShape(22.dp)
        Box(
            Modifier
                .fillMaxWidth()
                .weight(1f)
                .then(if (locked) Modifier.displayCutoutPadding().padding(horizontal = 14.dp, vertical = 14.dp) else Modifier.padding(start = 14.dp, end = 14.dp, top = 2.dp, bottom = 14.dp))
                .onSizeChanged { size ->
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        view.systemGestureExclusionRects =
                            if (locked) listOf(Rect(0, 0, size.width, size.height)) else emptyList()
                    }
                }
        ) {
            Box(
                Modifier
                    .fillMaxSize()
                    .clip(padShape)
                    .background(nx.padBg)
                    .border(1.8.dp, nx.padBorder, padShape)
                    .pointerInput(effectivePadOn) {
                        if (!effectivePadOn) return@pointerInput
                        val slop = viewConfiguration.touchSlop
                        val swipeMin = 60.dp.toPx()
                        val dens = density

                        awaitEachGesture {
                            val downMap = mutableMapOf<PointerId, Offset>()
                            var t0 = 0L
                            var endT = 0L
                            var maxFingers = 0
                            var moved = false
                            var isScrolling = false
                            var dragging = false
                            var swipe = Offset.Zero

                            try {
                                while (true) {
                                    val holdArmed = t0 != 0L && maxFingers == 1 && !moved && !dragging
                                    val event = if (holdArmed) {
                                        val left = HOLD_MS - (SystemClock.uptimeMillis() - t0)
                                        if (left <= 0) null else withTimeoutOrNull(left) { awaitPointerEvent() }
                                    } else awaitPointerEvent()

                                    if (event == null) {
                                        dragging = true
                                        net.down("left")
                                        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                                        continue
                                    }

                                    val pressed = event.changes.filter { it.pressed }
                                    if (pressed.isEmpty()) {
                                        endT = event.changes.firstOrNull()?.uptimeMillis ?: SystemClock.uptimeMillis()
                                        event.changes.forEach { it.consume() }
                                        break
                                    }
                                    if (t0 == 0L) t0 = pressed.first().uptimeMillis
                                    maxFingers = maxOf(maxFingers, pressed.size)

                                    if (dragging && pressed.size >= 2) {
                                        dragging = false
                                        net.up("left")
                                    }

                                    for (p in pressed) if (!downMap.containsKey(p.id)) downMap[p.id] = p.position
                                    for (p in pressed) {
                                        if ((p.position - (downMap[p.id] ?: p.position)).getDistance() > slop) moved = true
                                    }

                                    when (pressed.size) {
                                        1 -> {
                                            val delta = pressed[0].positionChange()
                                            if ((moved || dragging) && delta != Offset.Zero) {
                                                val dp = Offset(delta.x / dens, delta.y / dens)
                                                val g = (MOVE_GAIN + dp.getDistance() * MOVE_ACCEL)
                                                    .coerceAtMost(MOVE_GAIN_MAX) * userSpeed
                                                net.move(dp.x * g, dp.y * g)
                                            }
                                        }
                                        2 -> {
                                            val avg = (pressed[0].positionChange() + pressed[1].positionChange()) / 2f
                                            if (moved && avg != Offset.Zero) {
                                                val dp = Offset(avg.x / dens, avg.y / dens)
                                                val sx = if (NATURAL_SCROLL) -dp.x else dp.x
                                                val sy = if (NATURAL_SCROLL) -dp.y else dp.y
                                                net.scroll(sx * SCROLL_GAIN, sy * SCROLL_GAIN)
                                                isScrolling = true
                                            }
                                        }
                                        3 -> {
                                            swipe += Offset(
                                                pressed.map { it.positionChange().x }.average().toFloat(),
                                                pressed.map { it.positionChange().y }.average().toFloat(),
                                            )
                                        }
                                    }
                                    event.changes.forEach { it.consume() }
                                }

                                val duration = endT - t0
                                when {
                                    dragging -> Unit
                                    !moved && duration < TAP_MAX_MS -> when (maxFingers) {
                                        1 -> net.click("left")
                                        2 -> net.click("right")
                                    }
                                    maxFingers >= 3 && moved -> {
                                        val ax = abs(swipe.x); val ay = abs(swipe.y)
                                        if (maxOf(ax, ay) > swipeMin) {
                                            net.gesture(
                                                if (ay >= ax) { if (swipe.y < 0) "swipe_up" else "swipe_down" }
                                                else { if (swipe.x < 0) "swipe_left" else "swipe_right" }
                                            )
                                        }
                                    }
                                    isScrolling -> net.scrollEnd()
                                }
                            } finally {
                                if (dragging) {
                                    net.up("left")
                                }
                            }
                        }
                    }
            )

            if (!locked) {
                Text(
                    "Touchpad",
                    fontSize = 11.5.sp,
                    letterSpacing = 0.5.sp,
                    color = nx.tx2.copy(alpha = 0.72f),
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .padding(top = 10.dp),
                )
            }

            if (!effectivePadOn) {
                Text(
                    if (!pcTrackpadOn) "Wireless Trackpad is Off in PC settings" else "Touchpad is Off · tap “Off” above to turn on",
                    fontSize = 12.5.sp,
                    color = nx.tx2,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp),
                )
            }

            if (locked) {
                Row(
                    Modifier
                        .align(Alignment.TopEnd)
                        .padding(top = 14.dp, end = 14.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        Modifier
                            .size(44.dp)
                            .shadow(2.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.16f))
                            .clip(CircleShape)
                            .background(if (keyboardOpen && pcKeyboardOn) nx.pri else nx.card)
                            .border(1.dp, if (keyboardOpen && pcKeyboardOn) nx.pri else nx.line, CircleShape)
                            .plainClick {
                                if (pcKeyboardOn) {
                                    keyboardOpen = !keyboardOpen
                                } else {
                                    Toast.makeText(ctx, "Keyboard Relay is Off in PC settings", Toast.LENGTH_SHORT).show()
                                }
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        StrokeIcon(StrokeKind.Kb, if (!pcKeyboardOn) nx.tx2 else if (keyboardOpen) nx.onp else nx.tx, size = 20.dp)
                    }

                    Box(
                        Modifier
                            .size(44.dp)
                            .shadow(2.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.16f))
                            .clip(CircleShape)
                            .background(nx.card)
                            .border(1.dp, nx.line, CircleShape)
                            .pointerInput(Unit) {
                                detectTapGestures(onDoubleTap = { onLockedChange(false) })
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        StrokeIcon(StrokeKind.Lock, nx.tx, size = 20.dp)
                    }
                }
            }
        }
    }
}
