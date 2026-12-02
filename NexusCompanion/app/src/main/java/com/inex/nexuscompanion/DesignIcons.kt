package com.inex.nexuscompanion

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

enum class BadgeKind {
    Pad, Term, Tune, Cog, Kb, Lock, Bolt, Spk, Timer, Clip, Speed, Pc, Qr
}

enum class StrokeKind {
    Menu, Kb, Lock, Bolt, Pow, Qr, Headphones, Speaker, ChevronDown, ChevronUp, Close
}

enum class PowerTileKind {
    Moon, Lock, Restart
}

private fun gradientPair(kind: BadgeKind): Pair<Color, Color> = when (kind) {
    BadgeKind.Pad, BadgeKind.Spk -> Color(0xFF5AA2FF) to Color(0xFF1A66F0)
    BadgeKind.Pc -> Color(0xFF34D399) to Color(0xFF059669)
    BadgeKind.Kb -> Color(0xFF4ADE80) to Color(0xFF1FA857)
    BadgeKind.Tune, BadgeKind.Timer, BadgeKind.Speed -> Color(0xFFFFB347) to Color(0xFFF2760A)
    BadgeKind.Lock, BadgeKind.Bolt -> Color(0xFFFFD04D) to Color(0xFFF5A300)
    BadgeKind.Clip -> Color(0xFF3CD6C7) to Color(0xFF0E9AA7)
    BadgeKind.Term, BadgeKind.Qr -> Color(0xFF5B606B) to Color(0xFF262A31)
    BadgeKind.Cog -> Color(0xFF8B93A3) to Color(0xFF4B5262)
}

@Composable
fun GradientBadge(kind: BadgeKind, size: Dp = 36.dp, modifier: Modifier = Modifier) {
    val (cTop, cBot) = gradientPair(kind)
    val radius = size * (7f / 24f)
    Canvas(
        modifier
            .size(size)
            .shadow(2.dp, RoundedCornerShape(radius), clip = false, ambientColor = Color.Black.copy(alpha = 0.22f))
    ) {
        val u = this.size.width / 24f
        val cr = CornerRadius(7f * u, 7f * u)
        drawRoundRect(
            brush = Brush.verticalGradient(listOf(cTop, cBot)),
            cornerRadius = cr,
        )
        drawRoundRect(
            brush = Brush.verticalGradient(
                0f to Color.White.copy(alpha = 0.28f),
                0.55f to Color.Transparent,
            ),
            cornerRadius = cr,
        )
        drawBadgeGlyph(kind, u)
    }
}

private fun DrawScope.drawBadgeGlyph(kind: BadgeKind, u: Float) {
    val strokeW = 1.7f * u
    val stroke = Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round)
    val white = Color.White
    when (kind) {
        BadgeKind.Pad -> {
            // Classic precision trackpad: left/right bottom click zones + crisp cursor arrow on pad
            drawRoundRect(white, Offset(4.5f * u, 5.5f * u), Size(15f * u, 13f * u), CornerRadius(2.6f * u), style = stroke)
            drawLine(white.copy(alpha = 0.75f), Offset(4.5f * u, 14.8f * u), Offset(19.5f * u, 14.8f * u), 1.4f * u, StrokeCap.Round)
            drawLine(white.copy(alpha = 0.75f), Offset(12f * u, 14.8f * u), Offset(12f * u, 18.5f * u), 1.4f * u, StrokeCap.Round)
            val ptr = Path().apply {
                moveTo(9.8f * u, 8.2f * u)
                lineTo(10.6f * u, 13.0f * u)
                lineTo(12.2f * u, 11.4f * u)
                lineTo(14.8f * u, 10.6f * u)
                close()
            }
            drawPath(ptr, white)
        }
        BadgeKind.Term -> {
            val chev = Path().apply {
                moveTo(7.5f * u, 9.5f * u)
                lineTo(10.5f * u, 12f * u)
                lineTo(7.5f * u, 14.5f * u)
            }
            drawPath(chev, Color(0xFF4ADE80), style = Stroke(width = 1.8f * u, cap = StrokeCap.Round, join = StrokeJoin.Round))
            drawLine(white, Offset(12.5f * u, 15f * u), Offset(16.5f * u, 15f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Tune -> {
            drawLine(white.copy(alpha = 0.6f), Offset(6f * u, 8.5f * u), Offset(18f * u, 8.5f * u), strokeW, StrokeCap.Round)
            drawLine(white.copy(alpha = 0.6f), Offset(6f * u, 15.5f * u), Offset(18f * u, 15.5f * u), strokeW, StrokeCap.Round)
            drawCircle(white, radius = 2.4f * u, center = Offset(14.5f * u, 8.5f * u))
            drawCircle(white, radius = 2.4f * u, center = Offset(9.5f * u, 15.5f * u))
        }
        BadgeKind.Cog -> {
            drawCircle(white, 2.6f * u, Offset(12f * u, 12f * u), style = stroke)
            drawCircle(white, 6f * u, Offset(12f * u, 12f * u), style = stroke)
            val spokes = listOf(
                Offset(12f, 3.6f) to Offset(12f, 5.6f),
                Offset(12f, 18.4f) to Offset(12f, 20.4f),
                Offset(3.6f, 12f) to Offset(5.6f, 12f),
                Offset(18.4f, 12f) to Offset(20.4f, 12f),
                Offset(6f, 6f) to Offset(7.4f, 7.4f),
                Offset(16.6f, 16.6f) to Offset(18f, 18f),
                Offset(18f, 6f) to Offset(16.6f, 7.4f),
                Offset(7.4f, 16.6f) to Offset(6f, 18f),
            )
            spokes.forEach { (a, b) -> drawLine(white, Offset(a.x * u, a.y * u), Offset(b.x * u, b.y * u), strokeW, StrokeCap.Round) }
        }
        BadgeKind.Kb -> {
            drawRoundRect(white, Offset(4f * u, 7.5f * u), Size(16f * u, 9f * u), CornerRadius(2.5f * u), style = stroke)
            listOf(7.5f, 10.5f, 13.5f, 16.5f).forEach { x ->
                drawCircle(white, 0.9f * u, Offset(x * u, 11f * u))
            }
            drawLine(white, Offset(8f * u, 14f * u), Offset(16f * u, 14f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Lock -> {
            drawRoundRect(white, Offset(7f * u, 11f * u), Size(10f * u, 7.5f * u), CornerRadius(2f * u))
            val arch = Path().apply {
                moveTo(9f * u, 11f * u)
                lineTo(9f * u, 9f * u)
                cubicTo(9f * u, 7.3f * u, 10.3f * u, 6f * u, 12f * u, 6f * u)
                cubicTo(13.7f * u, 6f * u, 15f * u, 7.3f * u, 15f * u, 9f * u)
                lineTo(15f * u, 11f * u)
            }
            drawPath(arch, white, style = stroke)
            drawCircle(Color(0xFFF5A300), 1.15f * u, Offset(12f * u, 14.8f * u))
        }
        BadgeKind.Bolt -> {
            val bolt = Path().apply {
                moveTo(13f * u, 4.5f * u)
                lineTo(7.5f * u, 13f * u)
                lineTo(11.5f * u, 13f * u)
                lineTo(10.5f * u, 19.5f * u)
                lineTo(16.5f * u, 11f * u)
                lineTo(12.5f * u, 11f * u)
                close()
            }
            drawPath(bolt, white)
        }
        BadgeKind.Spk -> {
            val horn = Path().apply {
                moveTo(6f * u, 10f * u)
                lineTo(8.8f * u, 10f * u)
                lineTo(13f * u, 6.5f * u)
                lineTo(13f * u, 17.5f * u)
                lineTo(8.8f * u, 14f * u)
                lineTo(6f * u, 14f * u)
                close()
            }
            drawPath(horn, white)
            drawArc(
                white, -45f, 90f, false,
                topLeft = Offset(12.5f * u, 8.5f * u), size = Size(6.5f * u, 7f * u), style = stroke,
            )
        }
        BadgeKind.Timer -> {
            drawCircle(white, 6f * u, Offset(12f * u, 13f * u), style = stroke)
            val hand = Path().apply {
                moveTo(12f * u, 10f * u)
                lineTo(12f * u, 13f * u)
                lineTo(14f * u, 14.5f * u)
            }
            drawPath(hand, white, style = stroke)
            drawLine(white, Offset(10f * u, 5f * u), Offset(14f * u, 5f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Clip -> {
            drawRoundRect(white, Offset(7f * u, 6.5f * u), Size(10f * u, 12f * u), CornerRadius(2f * u), style = stroke)
            drawRoundRect(white, Offset(9.5f * u, 5f * u), Size(5f * u, 3f * u), CornerRadius(1f * u))
            drawLine(white, Offset(9.5f * u, 12f * u), Offset(14.5f * u, 12f * u), strokeW, StrokeCap.Round)
            drawLine(white, Offset(9.5f * u, 15f * u), Offset(12.5f * u, 15f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Speed -> {
            drawArc(
                white, 180f, 180f, false,
                topLeft = Offset(6f * u, 10f * u), size = Size(12f * u, 12f * u), style = stroke,
            )
            drawLine(white, Offset(12f * u, 16f * u), Offset(15f * u, 12.5f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Pc -> {
            // Clear widescreen PC desktop monitor + slim stand neck + base foot
            drawRoundRect(white.copy(alpha = 0.22f), Offset(4.2f * u, 5.5f * u), Size(15.6f * u, 10f * u), CornerRadius(2f * u))
            drawRoundRect(white, Offset(4.2f * u, 5.5f * u), Size(15.6f * u, 10f * u), CornerRadius(2f * u), style = stroke)
            drawLine(white, Offset(12f * u, 15.5f * u), Offset(12f * u, 18.5f * u), strokeW, StrokeCap.Round)
            drawLine(white, Offset(8.5f * u, 18.8f * u), Offset(15.5f * u, 18.8f * u), strokeW, StrokeCap.Round)
        }
        BadgeKind.Qr -> {
            drawRoundRect(white, Offset(5.5f * u, 5.5f * u), Size(5f * u, 5f * u), CornerRadius(1.2f * u), style = stroke)
            drawRoundRect(white, Offset(13.5f * u, 5.5f * u), Size(5f * u, 5f * u), CornerRadius(1.2f * u), style = stroke)
            drawRoundRect(white, Offset(5.5f * u, 13.5f * u), Size(5f * u, 5f * u), CornerRadius(1.2f * u), style = stroke)
            val tail = Path().apply {
                moveTo(14f * u, 14f * u); lineTo(16f * u, 14f * u); lineTo(16f * u, 16f * u)
                moveTo(14f * u, 18.5f * u); lineTo(16f * u, 18.5f * u)
                moveTo(18.5f * u, 17f * u); lineTo(18.5f * u, 18.5f * u)
            }
            drawPath(tail, white, style = stroke)
            drawCircle(white, 0.9f * u, Offset(18.5f * u, 14f * u))
        }
    }
}

@Composable
fun PowerTileGlyph(kind: PowerTileKind, size: Dp = 30.dp) {
    Canvas(Modifier.size(size)) {
        val u = this.size.width / 24f
        val strokeW = 1.8f * u
        val stroke = Stroke(width = strokeW, cap = StrokeCap.Round, join = StrokeJoin.Round)
        val white = Color.White
        when (kind) {
            PowerTileKind.Moon -> {
                val moon = Path().apply {
                    moveTo(17.5f * u, 13.5f * u)
                    cubicTo(16.6f * u, 16.4f * u, 13.8f * u, 18.4f * u, 10.6f * u, 18f * u)
                    cubicTo(7.4f * u, 17.6f * u, 5.2f * u, 14.8f * u, 5.6f * u, 11.6f * u)
                    cubicTo(6f * u, 8.7f * u, 8.3f * u, 6.6f * u, 11.2f * u, 6.5f * u)
                    cubicTo(9.8f * u, 8.7f * u, 10.3f * u, 11.7f * u, 12.5f * u, 13.3f * u)
                    cubicTo(14.1f * u, 14.4f * u, 16f * u, 14.5f * u, 17.5f * u, 13.5f * u)
                    close()
                }
                drawPath(moon, white)
            }
            PowerTileKind.Lock -> {
                drawRoundRect(white, Offset(7f * u, 11f * u), Size(10f * u, 7.5f * u), CornerRadius(2f * u))
                val arch = Path().apply {
                    moveTo(9f * u, 11f * u)
                    lineTo(9f * u, 9f * u)
                    cubicTo(9f * u, 7.3f * u, 10.3f * u, 6f * u, 12f * u, 6f * u)
                    cubicTo(13.7f * u, 6f * u, 15f * u, 7.3f * u, 15f * u, 9f * u)
                    lineTo(15f * u, 11f * u)
                }
                drawPath(arch, white, style = stroke)
                drawCircle(Color(0xFFF5A300), 1.15f * u, Offset(12f * u, 14.8f * u))
            }
            PowerTileKind.Restart -> {
                drawArc(
                    white, -125f, 305f, false,
                    topLeft = Offset(7f * u, 7f * u), size = Size(10f * u, 10f * u), style = stroke,
                )
                val arrow = Path().apply {
                    moveTo(7f * u, 6.5f * u); lineTo(7f * u, 9.5f * u); lineTo(10f * u, 9.5f * u)
                }
                drawPath(arrow, white, style = stroke)
            }
        }
    }
}

@Composable
fun StrokeIcon(
    kind: StrokeKind,
    tint: Color,
    size: Dp = 22.dp,
    strokeWidthFactor: Float = 1.8f,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier.size(size)) {
        val u = this.size.width / 24f
        val sw = strokeWidthFactor * u
        val st = Stroke(width = sw, cap = StrokeCap.Round, join = StrokeJoin.Round)
        when (kind) {
            StrokeKind.Menu -> {
                listOf(6f, 12f, 18f).forEach { y ->
                    drawLine(tint, Offset(4f * u, y * u), Offset(20f * u, y * u), sw, StrokeCap.Round)
                }
            }
            StrokeKind.Kb -> {
                drawRoundRect(tint, Offset(2f * u, 6f * u), Size(20f * u, 12f * u), CornerRadius(2.5f * u), style = st)
                listOf(6f, 10f, 14f, 18f).forEach { x ->
                    drawCircle(tint, 0.9f * u, Offset(x * u, 10f * u))
                }
                drawLine(tint, Offset(7f * u, 14f * u), Offset(17f * u, 14f * u), sw, StrokeCap.Round)
            }
            StrokeKind.Lock -> {
                drawRoundRect(tint, Offset(5f * u, 11f * u), Size(14f * u, 9f * u), CornerRadius(2.5f * u), style = st)
                val arch = Path().apply {
                    moveTo(8f * u, 11f * u); lineTo(8f * u, 8f * u)
                    cubicTo(8f * u, 5.8f * u, 9.8f * u, 4f * u, 12f * u, 4f * u)
                    cubicTo(14.2f * u, 4f * u, 16f * u, 5.8f * u, 16f * u, 8f * u)
                    lineTo(16f * u, 11f * u)
                }
                drawPath(arch, tint, style = st)
            }
            StrokeKind.Bolt -> {
                val p = Path().apply {
                    moveTo(13f * u, 2f * u); lineTo(5f * u, 14f * u); lineTo(11f * u, 14f * u)
                    lineTo(10f * u, 22f * u); lineTo(18f * u, 10f * u); lineTo(12f * u, 10f * u); close()
                }
                drawPath(p, tint, style = st)
            }
            StrokeKind.Pow -> {
                drawLine(tint, Offset(12f * u, 3f * u), Offset(12f * u, 12f * u), sw, StrokeCap.Round)
                drawArc(
                    tint, -48f, 276f, false,
                    topLeft = Offset(4f * u, 4.5f * u), size = Size(16f * u, 16f * u), style = st,
                )
            }
            StrokeKind.Qr -> {
                drawRoundRect(tint, Offset(3f * u, 3f * u), Size(7f * u, 7f * u), CornerRadius(1.5f * u), style = st)
                drawRoundRect(tint, Offset(14f * u, 3f * u), Size(7f * u, 7f * u), CornerRadius(1.5f * u), style = st)
                drawRoundRect(tint, Offset(3f * u, 14f * u), Size(7f * u, 7f * u), CornerRadius(1.5f * u), style = st)
                val p = Path().apply {
                    moveTo(14f * u, 14f * u); lineTo(17f * u, 14f * u); lineTo(17f * u, 17f * u)
                    moveTo(14f * u, 21f * u); lineTo(17f * u, 21f * u)
                    moveTo(21f * u, 18f * u); lineTo(21f * u, 21f * u)
                }
                drawPath(p, tint, style = st)
                drawCircle(tint, 0.9f * u, Offset(21f * u, 14f * u))
            }
            StrokeKind.Headphones -> {
                drawArc(
                    tint, 180f, 180f, false,
                    topLeft = Offset(4f * u, 4f * u), size = Size(16f * u, 15f * u), style = st,
                )
                drawRoundRect(tint, Offset(4f * u, 12.5f * u), Size(3.5f * u, 6.5f * u), CornerRadius(1.5f * u), style = st)
                drawRoundRect(tint, Offset(16.5f * u, 12.5f * u), Size(3.5f * u, 6.5f * u), CornerRadius(1.5f * u), style = st)
            }
            StrokeKind.Speaker -> {
                val p = Path().apply {
                    moveTo(4f * u, 9f * u); lineTo(8f * u, 9f * u); lineTo(13f * u, 5f * u)
                    lineTo(13f * u, 19f * u); lineTo(8f * u, 15f * u); lineTo(4f * u, 15f * u); close()
                }
                drawPath(p, tint, style = st)
                drawArc(
                    tint, -45f, 90f, false,
                    topLeft = Offset(13.5f * u, 8f * u), size = Size(6.5f * u, 8f * u), style = st,
                )
            }
            StrokeKind.ChevronDown -> {
                val p = Path().apply {
                    moveTo(7f * u, 10f * u); lineTo(12f * u, 15f * u); lineTo(17f * u, 10f * u)
                }
                drawPath(p, tint, style = st)
            }
            StrokeKind.ChevronUp -> {
                val p = Path().apply {
                    moveTo(7f * u, 14f * u); lineTo(12f * u, 9f * u); lineTo(17f * u, 14f * u)
                }
                drawPath(p, tint, style = st)
            }
            StrokeKind.Close -> {
                drawLine(tint, Offset(6f * u, 6f * u), Offset(18f * u, 18f * u), sw, StrokeCap.Round)
                drawLine(tint, Offset(18f * u, 6f * u), Offset(6f * u, 18f * u), sw, StrokeCap.Round)
            }
        }
    }
}

@Composable
fun GoogleMicGlyph(size: Dp = 38.dp) {
    Canvas(Modifier.size(size)) {
        val w = this.size.width
        val h = this.size.height
        val cx = w / 2f
        val sw = w * 0.1f
        val capW = w * 0.25f
        val capH = h * 0.45f
        drawRoundRect(
            color = Color(0xFF4285F4),
            topLeft = Offset(cx - capW / 2f, h * 0.10f),
            size = Size(capW, capH),
            cornerRadius = CornerRadius(capW / 2f, capW / 2f),
        )
        val arcR = w * 0.26f
        val arcTop = h * 0.20f
        val arcSize = Size(arcR * 2f, arcR * 2f)
        val arcLeft = cx - arcR
        drawArc(
            color = Color(0xFFF9AB00),
            startAngle = 130f, sweepAngle = 50f, useCenter = false,
            topLeft = Offset(arcLeft, arcTop), size = arcSize,
            style = Stroke(width = sw, cap = StrokeCap.Round),
        )
        drawArc(
            color = Color(0xFFEA4335),
            startAngle = 0f, sweepAngle = 134f, useCenter = false,
            topLeft = Offset(arcLeft, arcTop), size = arcSize,
            style = Stroke(width = sw, cap = StrokeCap.Round),
        )
        drawLine(
            color = Color(0xFF34A853),
            start = Offset(cx, arcTop + arcSize.height),
            end = Offset(cx, h * 0.88f),
            strokeWidth = sw,
            cap = StrokeCap.Round,
        )
    }
}
