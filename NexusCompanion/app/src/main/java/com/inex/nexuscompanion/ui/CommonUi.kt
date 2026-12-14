package com.inex.nexuscompanion.ui

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.inex.nexuscompanion.LocalNexusColors
import com.inex.nexuscompanion.StrokeIcon
import com.inex.nexuscompanion.StrokeKind

@Composable
internal fun Modifier.plainClick(onClick: () -> Unit): Modifier =
    clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClick)

internal tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}

@Composable
internal fun ScreenTopBar(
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
internal fun NexusSwitch(checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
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
                .offset { IntOffset(thumbX.roundToPx(), 0) }
                .align(Alignment.CenterStart)
                .size(thumbSize)
                .clip(CircleShape)
                .background(thumbColor)
        )
    }
}

@Composable
internal fun ConfirmModal(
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
