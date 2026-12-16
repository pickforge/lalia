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
import android.view.animation.PathInterpolator
import dev.pickforge.pickscribe.BubblePlacement.Area
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.sin

/**
 * Pure Liquid Glass text capsule for mobile dictation.
 * Anchors text to the flexing right accent edge and pulls words continuously from right
 * to left with a soft left-edge dissolve mask, Ember-to-Ink cooling, and analytical
 * G2 right-edge mercury flex (u > 0.68).
 */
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
    private var keyboardTop: Int? = null
    private lateinit var placement: CaptionPlacement
    private var animation: ValueAnimator? = null
    private var target = 0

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
        keyboardTop: Int?,
        raw: Boolean = false,
    ) {
        val cleaned = keepRibbonTail(text.trim().replace(WHITESPACE, " "))
        this.raw = raw
        this.style = Style.LIVE
        if (cleaned != this.text) {
            val patch = reconcileStream(this.text, cleaned)
            val hadPrev = this.text.isNotEmpty()
            val snapWidth = !patch.matched && hadPrev
            val droppedPx = if (patch.droppedChars > 0) {
                pill?.measurePrefix(this.text, patch.droppedChars) ?: 0f
            } else {
                0f
            }
            if (patch.matched && cleaned.length > patch.keptPrefix) {
                freshStart = patch.keptPrefix
                freshAtMs = SystemClock.uptimeMillis()
            } else if (snapWidth) {
                val tail = (cleaned.length - this.text.length).coerceIn(0, 28)
                freshStart = (cleaned.length - tail).coerceAtLeast(0)
                freshAtMs = SystemClock.uptimeMillis()
            } else {
                freshStart = cleaned.length
            }
            this.text = cleaned
            pill?.onLiveStreamUpdated(
                LiveUpdate(
                    text = cleaned,
                    freshStart = freshStart,
                    freshAtMs = freshAtMs,
                    droppedPx = droppedPx,
                    snapWidth = snapWidth,
                    raw = raw,
                    reduced = reducedMotion(),
                ),
            )
        }
        this.keyboardTop = keyboardTop
        place(bubble, area)
    }

    fun ready(raw: Boolean) {
        this.raw = raw
        this.style = Style.READY
        val view = pill ?: return
        animation?.cancel()
        view.setReady(raw)
        if (params.width > 0 && ::placement.isInitialized) {
            render(view, params.width)
        }
    }

    fun notice(message: String, bubble: Rect, area: Rect, keyboardTop: Int?) {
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
        this.keyboardTop = keyboardTop
        animation?.cancel()
        pill?.setNotice(cleaned)
        place(bubble, area)
    }

    fun keyboardChanged(top: Int?, bubble: Rect, area: Rect) {
        if (pill == null || top == keyboardTop) return
        keyboardTop = top
        place(bubble, area)
    }

    fun place(bubble: Rect, area: Rect) {
        if (text.isEmpty()) {
            remove()
            return
        }
        val view = pill ?: create()
        placement = CaptionPlacement(area.area(), bubble.area(), keyboardTop, dp(10))
        val limit = placement.limit(dp(288))
        val measured = ceil(view.measureDisplayWidth(text, style == Style.LIVE)).toInt()
        val natural = measured + view.horizontalChromePx() + dp(4)
        val width = minOf(limit, natural).coerceAtLeast(dp(64))
        val effectiveWidth = if (style == Style.LIVE && params.width > 0) {
            maxOf(width, minOf(params.width, limit))
        } else {
            width
        }
        val start = captionStart(
            params.width,
            effectiveWidth,
            limit,
            reducedMotion() || style != Style.LIVE,
        )
        if (effectiveWidth == target && animation?.isRunning == true && start == params.width && start != effectiveWidth) {
            render(view, start)
            return
        }
        animation?.cancel()
        target = effectiveWidth
        render(view, start)
        if (start == effectiveWidth) return
        animation = ValueAnimator.ofInt(start, effectiveWidth).apply {
            duration = 280
            interpolator = PathInterpolator(0.24f, 0.80f, 0.24f, 1f)
            addUpdateListener { render(view, it.animatedValue as Int) }
            start()
        }
    }

    private fun reducedMotion() = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        !ValueAnimator.areAnimatorsEnabled()
    } else {
        Settings.Global.getFloat(
            context.contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        ) == 0f
    }

    private fun render(view: LiquidGlassCaptionView, width: Int) {
        val room = (width - view.horizontalChromePx()).coerceAtLeast(1)
        val height = if (style == Style.NOTICE) {
            view.setNoticeLayout(text, room)
        } else {
            view.singleLineHeightPx()
        }
        val (x, y) = placement.position(width, height)
        params.width = width
        params.height = height
        params.x = x
        params.y = y
        if (pill == null) {
            if (style == Style.LIVE) {
                view.onLiveStreamUpdated(
                    LiveUpdate(
                        text = text,
                        freshStart = freshStart,
                        freshAtMs = freshAtMs,
                        droppedPx = 0f,
                        snapWidth = false,
                        raw = raw,
                        reduced = reducedMotion(),
                    ),
                )
            }
            windows.addView(view, params)
            pill = view
        } else {
            windows.updateViewLayout(view, params)
        }
    }

    fun remove() {
        animation?.cancel()
        animation = null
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

private data class LiveUpdate(
    val text: String,
    val freshStart: Int,
    val freshAtMs: Long,
    val droppedPx: Float,
    val snapWidth: Boolean,
    val raw: Boolean,
    val reduced: Boolean,
)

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

/**
 * Direct-Canvas Liquid Glass capsule with analytical right-edge mercury contour (u > 0.68),
 * continuous right-to-left scrolling ribbon with smoothed visualWidth, and soft left-edge dissolve.
 */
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
    private val leftCapBox = RectF()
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
    private var phase = 0f
    private var raw = false
    private var ready = false
    private var notice = false
    private var reduced = false
    private var ribbonText = ""
    private var freshStart = 0
    private var freshAtMs = 0L
    private var targetTextWidth = 0f
    private var visualWidth = 0f
    private var lastFrameMs = 0L
    private var noticeLayout: StaticLayout? = null
    private var noticeRoom = -1

    private val animator = object : Runnable {
        override fun run() {
            if (ready || notice) return
            val now = SystemClock.uptimeMillis()
            val dt = ((now - lastFrameMs).coerceIn(1L, 120L)) / 1000f
            lastFrameMs = now
            val activeMotion = stepMotion(dt)
            val cooling = !reduced && (now - freshAtMs) < COOL_MS + 40L
            invalidate()
            val delay = if (activeMotion || cooling) FRAME_MS else CARET_MS
            if (activeMotion || cooling || !reduced) {
                postOnAnimationDelayed(this, delay)
            }
        }
    }

    fun horizontalChromePx(): Int = (marginX * 2) + padL + padR

    fun singleLineHeightPx(): Int {
        val fm = textPaint.fontMetrics
        val lineH = ceil(fm.descent - fm.ascent).toInt()
        return lineH + (marginY * 2) + (padV * 2)
    }

    fun measureDisplayWidth(text: String, showCaret: Boolean): Float {
        val base = (if (notice) noticePaint else textPaint).measureText(text)
        return if (showCaret) base + caretWidth else base
    }

    fun measurePrefix(text: String, chars: Int): Float =
        textPaint.measureText(text, 0, chars.coerceIn(0, text.length))

    fun onLiveStreamUpdated(update: LiveUpdate) {
        this.ribbonText = update.text
        this.freshStart = update.freshStart.coerceIn(0, update.text.length)
        this.freshAtMs = update.freshAtMs
        this.raw = update.raw
        this.ready = false
        this.notice = false
        this.reduced = update.reduced
        this.noticeLayout = null
        val fullW = textPaint.measureText(update.text) + caretWidth
        this.targetTextWidth = fullW
        if (update.reduced || update.snapWidth) {
            this.visualWidth = fullW
        } else if (update.droppedPx > 0f) {
            this.visualWidth = (this.visualWidth - update.droppedPx).coerceAtLeast(0f)
        }
        if (!update.reduced) {
            this.energy = 1f
        }
        invalidate()
        startLoop()
    }

    fun setReady(raw: Boolean) {
        this.raw = raw
        this.ready = true
        this.notice = false
        this.energy = 0f
        this.targetTextWidth = textPaint.measureText(ribbonText)
        this.visualWidth = this.targetTextWidth
        removeCallbacks(animator)
        invalidate()
    }

    fun setNotice(message: String) {
        this.ribbonText = message
        this.notice = true
        this.ready = false
        this.energy = 0f
        this.noticeLayout = null
        this.noticeRoom = -1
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
        postOnAnimationDelayed(animator, FRAME_MS)
    }

    private fun stepMotion(dt: Float): Boolean {
        if (reduced) {
            visualWidth = targetTextWidth
            energy = 0f
            return false
        }
        var moving = false
        if (energy > 0.005f) {
            energy *= exp(-6.5 * dt).toFloat()
            if (energy < 0.005f) energy = 0f
            phase += dt * 7.5f
            moving = energy > 0f
        }
        val diff = targetTextWidth - visualWidth
        if (diff <= 0f || diff < 0.3f) {
            visualWidth = targetTextWidth
        } else {
            visualWidth += diff * (1f - exp(-12.5 * dt).toFloat())
            moving = true
        }
        return moving
    }

    private fun isStaticSurface(): Boolean = reduced || ready || notice

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return

        val staticSurface = isStaticSurface()
        val left = marginX.toFloat()
        val top = marginY.toFloat()
        val right = w - marginX - (if (staticSurface) 0f else 2f * density)
        val bottom = h - marginY
        val pillW = (right - left).coerceAtLeast(10f)
        val pillH = (bottom - top).coerceAtLeast(10f)
        val r = minOf(pillH / 2f, 20f * density)
        val flexAmp = if (staticSurface) 0f else (energy * 2.2f * density)

        pillRect.set(left, top, left + pillW, top + pillH)
        buildAnalyticalMercuryPath(contour, pillRect, r, flexAmp, phase)

        drawGlassSurface(canvas, pillRect, r, flexAmp)
        if (notice) {
            drawNoticeText(canvas, left + padL, top + padV)
        } else {
            drawRibbonText(canvas, left + padL, right - padR, top, bottom)
        }
    }

    private fun drawGlassSurface(
        canvas: Canvas,
        bounds: RectF,
        r: Float,
        flexAmp: Float,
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
        sheenRect.set(left, top, right + flexAmp + 2f * density, top + pillH * 0.48f)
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
        val textX = innerRight - visualWidth
        val needsFade = textX < innerLeft + fadeWidth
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
            leftFadePaint.shader = LinearGradient(
                innerLeft, 0f, innerLeft + fadeWidth, 0f,
                Color.TRANSPARENT, Color.BLACK,
                Shader.TileMode.CLAMP,
            )
            fadeRect.set(innerLeft, top, innerLeft + fadeWidth, bottom)
            canvas.drawRect(fadeRect, leftFadePaint)
        }
        canvas.restoreToCount(save)
    }

    private fun drawRibbonSegments(canvas: Canvas, startX: Float, baseline: Float, now: Long) {
        val split = freshStart.coerceIn(0, ribbonText.length)
        var cursorX = startX
        if (split > 0) {
            textPaint.color = INK
            canvas.drawText(ribbonText, 0, split, cursorX, baseline, textPaint)
            cursorX += textPaint.measureText(ribbonText, 0, split)
        }
        if (split < ribbonText.length) {
            textPaint.color = coolingColor(now)
            canvas.drawText(ribbonText, split, ribbonText.length, cursorX, baseline, textPaint)
            cursorX += textPaint.measureText(ribbonText, split, ribbonText.length)
        }
        if (!ready) {
            val base = if (raw) MARBLE else EMBER
            val blink = reduced || ((now / CARET_MS) % 2L == 0L)
            textPaint.color = if (blink) base else alpha(base, 0.25f)
            canvas.drawText(Caption.CARET_SUFFIX, cursorX, baseline, textPaint)
        }
    }

    private fun coolingColor(now: Long): Int {
        if (ready || reduced) return INK
        val age = (now - freshAtMs).coerceAtLeast(0L)
        val t = (age.toFloat() / COOL_MS).coerceIn(0f, 1f)
        if (t >= 1f) return INK
        val hot = if (raw) Color.WHITE else EMBER_HOT
        return lerpColor(hot, INK, t)
    }

    private fun buildNoticeLayout(text: String, room: Int): StaticLayout =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            StaticLayout.Builder.obtain(text, 0, text.length, noticePaint, room)
                .setAlignment(Layout.Alignment.ALIGN_CENTER)
                .setMaxLines(2)
                .setIncludePad(false)
                .build()
        } else {
            @Suppress("DEPRECATION")
            StaticLayout(text, noticePaint, room, Layout.Alignment.ALIGN_CENTER, 1f, 0f, false)
        }

    private fun buildAnalyticalMercuryPath(
        out: Path,
        bounds: RectF,
        r: Float,
        amp: Float,
        phase: Float,
    ) {
        out.reset()
        if (amp < 0.05f) {
            out.addRoundRect(bounds, r, r, Path.Direction.CW)
            return
        }
        val left = bounds.left
        val top = bounds.top
        val w = bounds.width()
        val h = bounds.height()
        val cxL = left + r
        val cxR = (left + w - r).coerceAtLeast(cxL)
        val flexX = (left + w * FLEX_START_U).coerceIn(cxL, cxR)
        val cy = top + h * 0.5f

        leftCapBox.set(left, top, left + 2f * r, top + h)
        out.arcTo(leftCapBox, 90f, 180f, true)
        out.lineTo(flexX, top)

        val shoulderSteps = 3
        for (i in 1..shoulderSteps) {
            val x = flexX + (cxR - flexX) * (i.toFloat() / shoulderSteps)
            val u = (x - left) / w
            out.lineTo(x, top + rightFlex(u, amp, phase, topEdge = true))
        }

        val capSteps = 10
        for (i in 0..capSteps) {
            val a = (-PI / 2.0) + (i.toDouble() / capSteps) * PI
            val cosA = cos(a).toFloat()
            val sinA = sin(a).toFloat()
            val wobble = amp * (0.72f + 0.28f * sin(phase + sinA * 2.2f))
            out.lineTo(cxR + (r + wobble * cosA) * cosA, cy + r * sinA)
        }

        for (i in 1..shoulderSteps) {
            val x = cxR - (cxR - flexX) * (i.toFloat() / shoulderSteps)
            val u = (x - left) / w
            out.lineTo(x, top + h + rightFlex(u, amp, phase, topEdge = false))
        }

        out.lineTo(cxL, top + h)
        out.close()
    }

    private fun rightFlex(u: Float, amp: Float, phase: Float, topEdge: Boolean): Float {
        if (u <= FLEX_START_U) return 0f
        val k = ((u - FLEX_START_U) / (1f - FLEX_START_U)).coerceIn(0f, 1f)
        val env = k * k * (3f - 2f * k)
        val sign = if (topEdge) -1f else 1f
        return sign * amp * 0.45f * env * (0.55f + 0.45f * sin(phase + u * 8f))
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
        private const val FLEX_START_U = 0.68f
        private const val COOL_MS = 320L
        private const val FRAME_MS = 30L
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
