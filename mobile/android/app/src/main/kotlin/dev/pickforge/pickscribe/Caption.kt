package dev.pickforge.pickscribe

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import dev.pickforge.pickscribe.BubblePlacement.Area
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.max

/** A non-interactive window next to the bubble. Only the artwork animates. */
class Caption(private val context: Context, private val params: WindowManager.LayoutParams) {
    private enum class Style { LIVE, READY, NOTICE }

    private val windows = context.getSystemService(WindowManager::class.java)
    private val density get() = context.resources.displayMetrics.density
    private var pill: LiquidGlassCaptionView? = null
    private var text = ""
    private var freshStart = 0
    private var freshAtMs = 0L
    private var raw = false
    private var style = Style.LIVE
    private var liveWidth = 0

    init {
        params.gravity = Gravity.TOP or Gravity.START
        params.flags = params.flags or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
    }

    private fun dp(value: Int) = (value * density).toInt()
    private fun Rect.area() = Area(left, top, right, bottom)

    fun show(
        text: String,
        bubble: Rect,
        area: Rect,
        raw: Boolean = false,
    ) {
        val cleaned = keepRibbonTail(text.trim().replace(WHITESPACE, " "))
        this.raw = raw
        this.style = Style.LIVE
        if (cleaned != this.text) {
            val patch = reconcileStream(this.text, cleaned)
            freshStart = if (patch.matched) patch.keptPrefix else 0
            freshAtMs = SystemClock.uptimeMillis()
            this.text = cleaned
        }
        place(bubble, area)
    }

    fun ready(raw: Boolean) {
        this.raw = raw
        this.style = Style.READY
        pill?.setReady(raw)
    }

    fun notice(message: String, bubble: Rect, area: Rect) {
        val cleaned = message.trim().replace(WHITESPACE, " ")
        if (cleaned.isEmpty()) {
            remove()
            return
        }
        this.raw = false
        this.style = Style.NOTICE
        this.text = cleaned
        this.freshStart = cleaned.length
        this.freshAtMs = 0L
        place(bubble, area)
    }

    fun place(bubble: Rect, area: Rect) {
        if (text.isEmpty()) {
            remove()
            return
        }
        val view = pill ?: create()
        val placement = CaptionPlacement(area.area(), bubble.area(), dp(128))
        val limit = placement.limit(dp(288))
        val width: Int
        val height: Int
        if (style == Style.NOTICE) {
            val natural = ceil(view.noticeWidth(text)).toInt() + view.horizontalChromePx()
            width = natural.coerceAtLeast(dp(64)).coerceAtMost(limit)
            height = view.setNoticeLayout(text, (width - view.horizontalChromePx()).coerceAtLeast(1))
        } else {
            if (style == Style.LIVE) {
                view.updateText(text, freshStart, freshAtMs, raw, reducedMotion())
                liveWidth = maxOf(liveWidth, view.liveWidthPx(), dp(64))
            }
            // Reserve the available side once. Only a drag or resize needs a window update.
            width = if (placement.stacked) minOf(liveWidth, limit) else limit
            height = view.singleLineHeightPx()
            view.fit(liveWidth.coerceAtMost(limit), placement.onLeft)
        }
        val (x, y) = placement.position(width, height)
        if (pill != null && matchesFrame(x, y, width, height)) return
        params.width = width
        params.height = height
        params.x = x
        params.y = y
        if (pill == null) {
            windows.addView(view, params)
            pill = view
        } else {
            windows.updateViewLayout(view, params)
        }
    }

    private fun matchesFrame(x: Int, y: Int, width: Int, height: Int) =
        params.x == x && params.y == y && params.width == width && params.height == height

    private fun reducedMotion() = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        !ValueAnimator.areAnimatorsEnabled()
    } else {
        Settings.Global.getFloat(
            context.contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        ) == 0f
    }

    fun remove() {
        liveWidth = 0
        text = ""
        freshStart = 0
        style = Style.LIVE
        params.width = WindowManager.LayoutParams.WRAP_CONTENT
        params.height = WindowManager.LayoutParams.WRAP_CONTENT
        pill?.stopEffects()
        pill?.let(windows::removeView)
        pill = null
    }

    private fun create() = LiquidGlassCaptionView(context, density)

    companion object {
        internal const val CARET_SUFFIX = " ▏"
        private const val MAX_RIBBON_CHARS = 280
        private val WHITESPACE = Regex("\\s+")

        internal fun keepRibbonTail(text: String): String {
            if (text.length <= MAX_RIBBON_CHARS) return text
            val cut = text.length - MAX_RIBBON_CHARS
            val space = text.indexOf(' ', cut)
            return if (space in cut until text.length - 1) {
                text.substring(space + 1)
            } else {
                text.substring(cut)
            }
        }
    }
}

internal data class StreamPatch(val droppedChars: Int, val keptPrefix: Int, val matched: Boolean = true)

internal fun commonPrefixLength(a: String, b: String): Int {
    val len = minOf(a.length, b.length)
    var i = 0
    while (i < len && a[i].lowercaseChar() == b[i].lowercaseChar()) i++
    return i
}

private fun findAnchorShift(prev: String, next: String, minOverlap: Int): StreamPatch? {
    val anchorLen = 16
    if (prev.length < anchorLen || next.length < anchorLen) return null
    for (anchorAt in intArrayOf(0, 12, 28, 48)) {
        if (anchorAt + anchorLen > next.length) break
        val needle = next.substring(anchorAt, anchorAt + anchorLen)
        val pos = prev.indexOf(needle, startIndex = anchorAt + 1, ignoreCase = true)
        if (pos < 0) continue
        val shift = pos - anchorAt
        var kept = anchorAt + anchorLen
        while (shift + kept < prev.length && kept < next.length &&
            prev[shift + kept].lowercaseChar() == next[kept].lowercaseChar()
        ) {
            kept++
        }
        if (kept >= minOverlap) return StreamPatch(shift, kept, matched = true)
    }
    return null
}

internal fun reconcileStream(prev: String, next: String): StreamPatch {
    if (prev.isEmpty()) return StreamPatch(0, 0, matched = true)
    val prefix = commonPrefixLength(prev, next)
    val base = StreamPatch(0, prefix, matched = prefix >= 4 || prev.length < 16)
    if (prev.length < 48 || prefix + 12 >= prev.length) return base
    val minOverlap = minOf(12, prev.length, next.length)
    val shifted = bestOverlapShift(prev, next, minOverlap, prefix)
    if (shifted != null) return shifted
    val anchored = findAnchorShift(prev, next, minOverlap)
    return if (anchored != null && anchored.keptPrefix > prefix) anchored else base
}

private fun bestOverlapShift(
    prev: String,
    next: String,
    minOverlap: Int,
    baseline: Int,
): StreamPatch? {
    var best: StreamPatch? = null
    var bestOverlap = baseline
    for (shift in 1 until prev.length) {
        val maxLen = minOf(prev.length - shift, next.length)
        if (maxLen < minOverlap || maxLen <= bestOverlap) break
        val overlap = prefixMatchIgnoreCase(prev, shift, next, maxLen)
        if (overlap >= minOverlap && overlap > bestOverlap) {
            bestOverlap = overlap
            best = StreamPatch(shift, overlap, matched = true)
        }
    }
    return best
}

private fun prefixMatchIgnoreCase(prev: String, shift: Int, next: String, maxLen: Int): Int {
    var overlap = 0
    while (overlap < maxLen && prev[shift + overlap].lowercaseChar() == next[overlap].lowercaseChar()) {
        overlap++
    }
    return overlap
}

private class LiquidGlassCaptionView(
    context: Context,
    private val density: Float,
) : View(context) {
    private val padL = (15f * density).toInt()
    private val padR = (17f * density).toInt()
    private val padV = (9f * density).toInt()
    private val marginX = (4f * density).toInt()
    private val marginY = (4f * density).toInt()
    private val fadeWidth = 28f * density

    private val textPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_SP,
            14f,
            context.resources.displayMetrics,
        )
        color = INK
    }
    private val noticePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_SP,
            13.5f,
            context.resources.displayMetrics,
        )
        color = AMBER
    }
    private val caretWidth = textPaint.measureText(Caption.CARET_SUFFIX)

    private val contour = Path()
    private val sheenClip = Path()
    private val pillRect = RectF()
    private val sheenRect = RectF()
    private val fadeRect = RectF()

    private val shadowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(90, 0, 0, 0)
    }
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val sheenPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = max(1f, density)
    }
    private val rightGlowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = max(1.2f, 1.45f * density)
    }
    private val leftFadePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN)
    }

    private var energy = 0f
    private var raw = false
    private var ready = false
    private var notice = false
    private val isLive get() = !notice && !ready
    private var reduced = false
    private var ribbonText = ""
    private var freshAtMs = 0L
    private var targetTextWidth = 0f
    private var freshX = 0f
    private var anchorRight = false
    private var targetWidth = 0f
    private var visualWidth = 0f
    private var lastFrameMs = 0L
    private var noticeLayout: StaticLayout? = null
    private var noticeRoom = -1

    private val animator = object : Runnable {
        override fun run() {
            if (!isLive) return
            val now = SystemClock.uptimeMillis()
            val dt = ((now - lastFrameMs).coerceIn(1L, 120L)) / 1000f
            lastFrameMs = now
            val activeMotion = stepMotion(dt)
            val cooling = !reduced && (now - freshAtMs) < COOL_MS + 40L
            invalidate()
            if (activeMotion || cooling) {
                postOnAnimation(this)
            } else if (!reduced) {
                val untilBlink = CARET_MS - (now - freshAtMs) % CARET_MS
                postOnAnimationDelayed(this, untilBlink)
            }
        }
    }

    fun horizontalChromePx(): Int = (marginX * 2) + padL + padR

    fun singleLineHeightPx(): Int {
        val fm = textPaint.fontMetrics
        val lineH = ceil(fm.descent - fm.ascent).toInt()
        return lineH + (marginY * 2) + (padV * 2)
    }

    fun noticeWidth(text: String) = noticePaint.measureText(text)

    fun liveWidthPx() = ceil(targetTextWidth).toInt() + horizontalChromePx() + (4f * density).toInt()

    fun updateText(text: String, start: Int, at: Long, raw: Boolean, reduced: Boolean) {
        if (isLive && ribbonText == text && this.raw == raw && this.reduced == reduced) return
        ribbonText = text
        freshX = textPaint.measureText(text, 0, start.coerceIn(0, text.length))
        freshAtMs = at
        this.raw = raw
        this.reduced = reduced
        ready = false
        notice = false
        noticeLayout = null
        targetTextWidth = textPaint.measureText(text) + caretWidth
        energy = if (reduced) 0f else 1f
        invalidate()
        startLoop()
    }

    fun fit(width: Int, onLeft: Boolean) {
        anchorRight = onLeft
        targetWidth = width.toFloat()
        // Ready and reduced-motion updates both clear the animation energy.
        if (energy == 0f || visualWidth == 0f || visualWidth > targetWidth) {
            visualWidth = targetWidth
        } else {
            // Even large replacements become legible on the first frame.
            visualWidth = max(visualWidth, targetWidth - 10f * density)
        }
        invalidate()
    }

    fun setReady(raw: Boolean) {
        this.raw = raw
        this.ready = true
        this.notice = false
        this.energy = 0f
        this.targetTextWidth = textPaint.measureText(ribbonText)
        this.visualWidth = targetWidth
        removeCallbacks(animator)
        invalidate()
    }

    fun setNoticeLayout(message: String, room: Int): Int {
        this.notice = true
        this.ready = false
        this.energy = 0f
        removeCallbacks(animator)
        if (noticeLayout == null || noticeRoom != room || ribbonText != message) {
            ribbonText = message
            noticeRoom = room
            noticeLayout = buildNoticeLayout(message, room)
        }
        invalidate()
        val layout = noticeLayout ?: return singleLineHeightPx()
        return layout.height + (marginY * 2) + (padV * 2)
    }

    fun stopEffects() {
        energy = 0f
        removeCallbacks(animator)
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(animator)
        super.onDetachedFromWindow()
    }

    private fun startLoop() {
        removeCallbacks(animator)
        lastFrameMs = SystemClock.uptimeMillis()
        if (!reduced) postOnAnimation(animator)
    }

    private fun stepMotion(dt: Float): Boolean {
        if (reduced) {
            visualWidth = targetWidth
            energy = 0f
            return false
        }
        var moving = false
        if (energy > 0.005f) {
            energy *= exp(-15.0 * dt).toFloat()
            if (energy < 0.005f) energy = 0f
            moving = energy > 0f
        }
        val diff = targetWidth - visualWidth
        if (diff < 0.3f) {
            visualWidth = targetWidth
        } else {
            visualWidth += diff * (1f - exp(-24.0 * dt).toFloat())
            moving = true
        }
        return moving
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val span = if (notice) w else visualWidth.coerceAtMost(w)
        val origin = if (anchorRight && !notice) w - span else 0f
        val left = origin + marginX
        val top = marginY.toFloat()
        val right = origin + span - marginX
        val bottom = h - marginY
        val pillW = (right - left).coerceAtLeast(10f)
        val pillH = (bottom - top).coerceAtLeast(10f)
        val r = minOf(pillW / 2f, pillH / 2f, 20f * density)
        pillRect.set(left, top, left + pillW, top + pillH)
        contour.reset()
        contour.addRoundRect(pillRect, r, r, Path.Direction.CW)
        drawGlassSurface(canvas, pillRect, r)
        if (notice) {
            drawNoticeText(canvas, left + padL, top + padV)
        } else {
            // Let the padding absorb the last few pixels of growth. The
            // opening word never disappears while the capsule catches up.
            val inset = (targetWidth - span).coerceIn(0f, 10f * density) / 2f
            drawRibbonText(canvas, left + padL - inset, right - padR + inset, top, bottom)
        }
    }

    private fun drawGlassSurface(
        canvas: Canvas,
        bounds: RectF,
        r: Float,
    ) {
        val left = bounds.left
        val top = bounds.top
        val right = bounds.right
        val bottom = bounds.bottom
        val pillW = bounds.width()
        val pillH = bounds.height()

        canvas.save()
        canvas.translate(0f, 1.5f * density)
        canvas.drawPath(contour, shadowPaint)
        canvas.restore()

        fillPaint.shader = LinearGradient(
            left, top, left, bottom,
            if (notice) NOTICE_GLASS_TOP else GLASS_TOP,
            if (notice) NOTICE_GLASS_BOTTOM else GLASS_BOTTOM,
            Shader.TileMode.CLAMP,
        )
        canvas.drawPath(contour, fillPaint)

        sheenPaint.shader = LinearGradient(
            left, top, left, top + pillH * 0.48f,
            alpha(Color.WHITE, 0.14f), Color.TRANSPARENT,
            Shader.TileMode.CLAMP,
        )
        canvas.save()
        canvas.clipPath(contour)
        sheenRect.set(left, top, right, top + pillH * 0.48f)
        sheenClip.reset()
        sheenClip.addRoundRect(sheenRect, r, r, Path.Direction.CW)
        canvas.drawPath(sheenClip, sheenPaint)
        canvas.restore()

        rimPaint.color = if (notice) alpha(AMBER, 0.52f) else alpha(Color.WHITE, 0.18f)
        canvas.drawPath(contour, rimPaint)
        drawRightAccentRim(canvas, right, top + pillH / 2f, pillW, pillH)
    }

    private fun drawRightAccentRim(
        canvas: Canvas,
        right: Float,
        cy: Float,
        pillW: Float,
        pillH: Float,
    ) {
        val accent = when {
            notice -> AMBER
            ready -> MINT
            raw -> MARBLE
            else -> EMBER
        }
        val glowAlpha = if (ready || notice) 0.85f else (0.38f + 0.45f * energy)
        rightGlowPaint.shader = RadialGradient(
            right, cy,
            max(pillH * 1.15f, pillW * 0.36f),
            intArrayOf(alpha(accent, glowAlpha), alpha(accent, glowAlpha * 0.25f), Color.TRANSPARENT),
            floatArrayOf(0f, 0.55f, 1f),
            Shader.TileMode.CLAMP,
        )
        canvas.drawPath(contour, rightGlowPaint)
    }

    private fun drawNoticeText(canvas: Canvas, x: Float, y: Float) {
        val layout = noticeLayout ?: return
        canvas.save()
        canvas.translate(x, y)
        layout.draw(canvas)
        canvas.restore()
    }

    private fun drawRibbonText(
        canvas: Canvas,
        innerLeft: Float,
        innerRight: Float,
        top: Float,
        bottom: Float,
    ) {
        if (ribbonText.isEmpty() || innerRight <= innerLeft) return
        val textX = minOf(innerLeft, innerRight - targetTextWidth)
        val needsFade = textX < innerLeft
        val save = if (needsFade) {
            canvas.saveLayer(innerLeft, top, innerRight, bottom, null)
        } else {
            canvas.save()
        }
        canvas.clipRect(innerLeft, top, innerRight, bottom)

        val fm = textPaint.fontMetrics
        val baseline = (top + bottom) * 0.5f - (fm.ascent + fm.descent) * 0.5f
        val now = SystemClock.uptimeMillis()
        drawRibbonSegments(canvas, textX, baseline, now)

        if (needsFade) {
            val fadeEnd = innerLeft + minOf(fadeWidth, (innerRight - innerLeft) * 0.25f)
            leftFadePaint.shader = LinearGradient(
                innerLeft, 0f, fadeEnd, 0f,
                Color.TRANSPARENT, Color.BLACK,
                Shader.TileMode.CLAMP,
            )
            fadeRect.set(innerLeft, top, fadeEnd, bottom)
            canvas.drawRect(fadeRect, leftFadePaint)
        }
        canvas.restoreToCount(save)
    }

    private fun drawRibbonSegments(canvas: Canvas, startX: Float, baseline: Float, now: Long) {
        val end = startX + targetTextWidth - (if (ready) 0f else caretWidth)
        val age = (now - freshAtMs).coerceAtLeast(0L)
        val start = max(startX + freshX, 0f)
        textPaint.color = INK
        if (!ready && !reduced && age < COOL_MS && end > start) {
            // Shade one shaped text run, so a partial update never splits a
            // ligature, combining accent or emoji into separate draw calls.
            val t = age.toFloat() / COOL_MS
            val hot = if (raw) MARBLE else EMBER_HOT
            val head = 1f - (1f - t) * (1f - t)
            val glow = lerpColor(hot, INK, head)
            textPaint.shader = LinearGradient(
                start - 1f, 0f, end, 0f,
                intArrayOf(INK, glow, alpha(lerpColor(hot, INK, t), 0.48f + 0.52f * head)),
                floatArrayOf(0f, 0.01f + 0.85f * head, 1f),
                Shader.TileMode.CLAMP,
            )
        }
        canvas.drawText(ribbonText, startX, baseline, textPaint)
        textPaint.shader = null
        if (!ready) {
            val base = if (raw) MARBLE else EMBER
            val blink = reduced || (age / CARET_MS) % 2L == 0L
            textPaint.color = if (blink) base else alpha(base, 0.25f)
            canvas.drawText(Caption.CARET_SUFFIX, end, baseline, textPaint)
        }
    }

    private fun buildNoticeLayout(text: String, room: Int): StaticLayout =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            StaticLayout.Builder.obtain(text, 0, text.length, noticePaint, room)
                .setAlignment(Layout.Alignment.ALIGN_CENTER)
                .setMaxLines(4)
                .setEllipsize(android.text.TextUtils.TruncateAt.END)
                .setIncludePad(false)
                .build()
        } else {
            @Suppress("DEPRECATION")
            StaticLayout(text, noticePaint, room, Layout.Alignment.ALIGN_CENTER, 1f, 0f, false)
        }

    private fun lerpColor(a: Int, b: Int, t: Float): Int {
        val r = (Color.red(a) + (Color.red(b) - Color.red(a)) * t).toInt()
        val g = (Color.green(a) + (Color.green(b) - Color.green(a)) * t).toInt()
        val bl = (Color.blue(a) + (Color.blue(b) - Color.blue(a)) * t).toInt()
        return Color.rgb(r, g, bl)
    }

    private fun alpha(color: Int, alpha: Float) =
        (color and 0xFFFFFF) or ((alpha * 255f).toInt().coerceIn(0, 255) shl 24)

    companion object {
        private const val COOL_MS = 220L
        private const val CARET_MS = 450L

        private val INK = Color.parseColor("#F2F2F3")
        private val EMBER = Color.parseColor("#FF7A1A")
        private val EMBER_HOT = Color.parseColor("#FF9C54")
        private val MARBLE = Color.parseColor("#E9E6DF")
        private val MINT = Color.parseColor("#34D399")
        private val AMBER = Color.parseColor("#F59E0B")
        private val GLASS_TOP = Color.parseColor("#E81B1B22")
        private val GLASS_BOTTOM = Color.parseColor("#F2101015")
        private val NOTICE_GLASS_TOP = Color.parseColor("#EC2A1E0C")
        private val NOTICE_GLASS_BOTTOM = Color.parseColor("#F51E1508")
    }
}
