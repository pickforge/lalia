package dev.pickforge.pickscribe

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.text.Layout
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.ForegroundColorSpan
import android.view.Gravity
import android.view.WindowManager
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import android.widget.TextView
import dev.pickforge.pickscribe.BubblePlacement.Area
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sin

/**
 * Pure Liquid Glass text capsule for mobile dictation.
 * Shows up to two clean lines of live text with zero chrome inside the pill,
 * Ember-to-Ink cooling on newly arriving glyphs, and a subtle G2 liquid flex
 * focused strictly on the right edge (u > 0.68).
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
        val cleaned = text.trim().replace(WHITESPACE, " ")
        this.raw = raw
        this.style = Style.LIVE
        if (cleaned != this.text) {
            val common = commonPrefixLength(this.text, cleaned)
            if (cleaned.length > common) {
                freshStart = common
                freshAtMs = SystemClock.uptimeMillis()
            }
            this.text = cleaned
            pill?.pulseRightEdge(raw, reducedMotion())
        }
        this.keyboardTop = keyboardTop
        place(bubble, area)
    }

    fun ready(raw: Boolean) {
        this.raw = raw
        this.style = Style.READY
        val view = pill ?: return
        animation?.cancel()
        view.setStaticMode(raw = raw, notice = false, ready = true)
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
        pill?.setStaticMode(raw = false, notice = true, ready = false)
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
        if (style != Style.LIVE) {
            view.setStaticMode(raw = raw, notice = style == Style.NOTICE, ready = style == Style.READY)
        }
        placement = CaptionPlacement(area.area(), bubble.area(), keyboardTop, dp(10))
        val limit = placement.limit(dp(288))
        val suffix = if (style == Style.LIVE) CARET_SUFFIX else ""
        val horizPad = view.horizontalChromePx()
        val measured = ceil(view.labelPaint.measureText(text + suffix)).toInt()
        val natural = measured + horizPad + dp(4)
        val width = minOf(limit, natural).coerceAtLeast(dp(64))
        val start = captionStart(
            params.width,
            width,
            limit,
            reducedMotion() || style != Style.LIVE,
        )
        if (width == target && animation?.isRunning == true && start == params.width && start != width) {
            render(view, start)
            return
        }
        animation?.cancel()
        target = width
        render(view, start)
        if (start == width) return
        animation = ValueAnimator.ofInt(start, width).apply {
            duration = 320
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
        val showCaret = style == Style.LIVE
        val (shown, trimmedPrefix) = fitTwoLines(text, view.labelPaint, room, showCaret)
        val adjustedFresh = (freshStart - trimmedPrefix).coerceIn(0, shown.length)
        view.refreshStyledText(
            shown = shown,
            freshStart = adjustedFresh,
            freshAtMs = freshAtMs,
            raw = raw,
            ready = style == Style.READY,
            notice = style == Style.NOTICE,
        )

        val displayForHeight = if (showCaret) shown + CARET_SUFFIX else shown
        val lineCount = countLines(displayForHeight, view.labelPaint, room).coerceIn(1, MAX_LINES)
        val height = lineCount * view.labelLineHeight() + view.verticalChromePx()
        val (x, y) = placement.position(width, height)
        params.width = width
        params.height = height
        params.x = x
        params.y = y
        if (pill == null) {
            windows.addView(view, params)
            pill = view
            if (style == Style.LIVE) {
                view.pulseRightEdge(raw, reducedMotion())
            }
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

    private fun fitTwoLines(
        full: String,
        paint: TextPaint,
        room: Int,
        showCaret: Boolean,
    ): Pair<String, Int> {
        if (full.isEmpty() || room <= 0) return "" to 0
        val suffix = if (showCaret) CARET_SUFFIX else ""
        if (countLines(full + suffix, paint, room) <= MAX_LINES) {
            return full to 0
        }
        val layout = makeLayout(full + suffix, paint, room)
        var start = layout.getLineStart((layout.lineCount - MAX_LINES).coerceAtLeast(0))
            .coerceIn(0, full.length)
        while (start < full.length) {
            val tail = full.substring(start).trimStart()
            val candidate = "…$tail"
            if (countLines(candidate + suffix, paint, room) <= MAX_LINES) {
                val trimDelta = (full.length - tail.length) - 1
                return candidate to trimDelta.coerceAtLeast(0)
            }
            val nextSpace = full.indexOf(' ', start + 1)
            start = if (nextSpace in (start + 1) until full.length) {
                nextSpace + 1
            } else {
                start + 1
            }
        }
        return "…" to full.length
    }

    private fun countLines(text: String, paint: TextPaint, room: Int): Int {
        if (text.isEmpty() || room <= 0) return 1
        return makeLayout(text, paint, room).lineCount
    }

    private fun makeLayout(text: String, paint: TextPaint, room: Int): StaticLayout =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            StaticLayout.Builder.obtain(text, 0, text.length, paint, room)
                .setAlignment(Layout.Alignment.ALIGN_NORMAL)
                .setIncludePad(false)
                .build()
        } else {
            @Suppress("DEPRECATION")
            StaticLayout(text, paint, room, Layout.Alignment.ALIGN_NORMAL, 1f, 0f, false)
        }

    companion object {
        private const val MAX_LINES = 2
        internal const val CARET_SUFFIX = " ▏"
        private val WHITESPACE = Regex("\\s+")
    }
}

internal fun commonPrefixLength(a: String, b: String): Int {
    val len = minOf(a.length, b.length)
    var i = 0
    while (i < len && a[i] == b[i]) i++
    return i
}

/**
 * Draws the Liquid Glass capsule with curved top specular highlight, Fresnel rim,
 * and G2 Leve mercury flex restricted strictly to the right edge (u > 0.68).
 */
private class LiquidGlassCaptionView(
    context: Context,
    private val density: Float,
) : FrameLayout(context) {
    private val padL = (15f * density).toInt()
    private val padR = (17f * density).toInt()
    private val padV = (9f * density).toInt()
    private val marginX = (4f * density).toInt()
    private val marginY = (4f * density).toInt()

    private val label = TextView(context).apply {
        textSize = 14f
        setTextColor(INK)
        includeFontPadding = false
        maxLines = 2
        setLineSpacing(2f * density, 1f)
    }

    val labelPaint: TextPaint get() = label.paint
    fun labelLineHeight(): Int = label.lineHeight
    fun horizontalChromePx(): Int = (marginX * 2) + padL + padR
    fun verticalChromePx(): Int = (marginY * 2) + (padV * 2)

    private val contour = Path()
    private val sheenClip = Path()
    private val pillRect = RectF()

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
        strokeWidth = max(1.2f, 1.35f * density)
    }

    private var energy = 0f
    private var phase = 0f
    private var raw = false
    private var ready = false
    private var notice = false
    private var reduced = false
    private var shownText = ""
    private var freshStart = 0
    private var freshAtMs = 0L
    private var lastFrameMs = 0L

    private val animator = object : Runnable {
        override fun run() {
            if (ready || notice) return
            val now = SystemClock.uptimeMillis()
            val dt = ((now - lastFrameMs).coerceIn(1L, 120L)) / 1000f
            lastFrameMs = now
            var keepGoing = false

            if (!reduced && energy > 0.005f) {
                energy *= Math.exp((-6.5 * dt)).toFloat()
                if (energy < 0.005f) energy = 0f
                phase += dt * 7.5f
                keepGoing = energy > 0f
            }

            val coolAge = now - freshAtMs
            if (coolAge < COOL_MS + 60L) {
                applyStyledText(now)
                keepGoing = true
            } else if (!reduced) {
                applyStyledText(now)
                keepGoing = true
            }

            invalidate()
            if (keepGoing) {
                val delay = if (energy > 0f || coolAge < COOL_MS + 60L) FRAME_MS else CARET_MS
                postOnAnimationDelayed(this, delay)
            }
        }
    }

    init {
        setWillNotDraw(false)
        setPadding(marginX + padL, marginY + padV, marginX + padR, marginY + padV)
        addView(
            label,
            LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT, Gravity.CENTER_VERTICAL),
        )
    }

    fun pulseRightEdge(raw: Boolean, reduced: Boolean) {
        this.raw = raw
        this.ready = false
        this.notice = false
        this.reduced = reduced
        if (!reduced) {
            energy = 1f
        }
        startLoop()
    }

    fun setStaticMode(raw: Boolean, notice: Boolean, ready: Boolean) {
        this.raw = raw
        this.notice = notice
        this.ready = ready
        this.energy = 0f
        removeCallbacks(animator)
        invalidate()
    }

    fun refreshStyledText(
        shown: String,
        freshStart: Int,
        freshAtMs: Long,
        raw: Boolean,
        ready: Boolean,
        notice: Boolean,
    ) {
        this.shownText = shown
        this.freshStart = freshStart.coerceIn(0, shown.length)
        this.freshAtMs = freshAtMs
        this.raw = raw
        this.ready = ready
        this.notice = notice
        applyStyledText(SystemClock.uptimeMillis())
        if (!ready && !notice) startLoop()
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

    private fun applyStyledText(now: Long) {
        val builder = SpannableStringBuilder(shownText)
        if (notice) {
            builder.setSpan(
                ForegroundColorSpan(AMBER),
                0,
                builder.length,
                Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
            )
            label.text = builder
            return
        }
        if (!ready) {
            applyFreshCooling(builder, now)
            appendCaret(builder, now)
        }
        label.text = builder
    }

    private fun applyFreshCooling(builder: SpannableStringBuilder, now: Long) {
        if (reduced || freshStart >= shownText.length) return
        val age = (now - freshAtMs).coerceAtLeast(0L)
        val t = (age.toFloat() / COOL_MS).coerceIn(0f, 1f)
        if (t >= 1f) return
        val hot = if (raw) Color.WHITE else EMBER_HOT
        builder.setSpan(
            ForegroundColorSpan(lerpColor(hot, INK, t)),
            freshStart,
            shownText.length,
            Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
        )
    }

    private fun appendCaret(builder: SpannableStringBuilder, now: Long) {
        val base = if (raw) MARBLE else EMBER
        val blink = reduced || ((now / 450L) % 2L == 0L)
        val caretColor = if (blink) base else alpha(base, 0.25f)
        val start = builder.length
        builder.append(Caption.CARET_SUFFIX)
        builder.setSpan(
            ForegroundColorSpan(caretColor),
            start,
            builder.length,
            Spanned.SPAN_EXCLUSIVE_EXCLUSIVE,
        )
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
        buildRightMercuryPath(contour, pillRect, r, flexAmp, phase)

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

        drawTopSheen(canvas, left, top, right + flexAmp + 2f * density, pillH, r)

        rimPaint.color = if (notice) alpha(AMBER, 0.52f) else alpha(Color.WHITE, 0.18f)
        canvas.drawPath(contour, rimPaint)
        drawRightAccentRim(canvas, right, top + pillH / 2f, pillW, pillH)
    }

    private fun drawTopSheen(
        canvas: Canvas,
        left: Float,
        top: Float,
        right: Float,
        pillH: Float,
        r: Float,
    ) {
        sheenPaint.shader = LinearGradient(
            left, top, left, top + pillH * 0.48f,
            alpha(Color.WHITE, 0.14f), Color.TRANSPARENT,
            Shader.TileMode.CLAMP,
        )
        canvas.save()
        canvas.clipPath(contour)
        pillRect.set(left, top, right, top + pillH * 0.48f)
        sheenClip.reset()
        sheenClip.addRoundRect(pillRect, r, r, Path.Direction.CW)
        canvas.drawPath(sheenClip, sheenPaint)
        canvas.restore()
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

    private fun buildRightMercuryPath(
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
        val cxR = left + w - r
        val cyT = top + r
        val cyB = top + h - r
        val steps = 16

        out.moveTo(cxL, top)
        for (i in 1..steps) {
            val frac = i.toFloat() / steps
            val x = cxL + (cxR - cxL) * frac
            val u = (x - left) / w
            val dy = rightFlex(u, amp, phase, topEdge = true)
            out.lineTo(x, top + dy)
        }

        val capSteps = 12
        for (i in 0..capSteps) {
            val a = (-PI / 2.0) + (i.toDouble() / capSteps) * PI
            val cosA = cos(a).toFloat()
            val sinA = sin(a).toFloat()
            val wobble = amp * (0.72f + 0.28f * sin(phase + sinA * 2.2f))
            val x = cxR + (r + wobble * cosA) * cosA
            val y = (if (sinA < 0f) cyT else cyB) + r * sinA
            out.lineTo(x, y)
        }

        for (i in 1..steps) {
            val frac = 1f - (i.toFloat() / steps)
            val x = cxL + (cxR - cxL) * frac
            val u = (x - left) / w
            val dy = rightFlex(u, amp, phase, topEdge = false)
            out.lineTo(x, top + h + dy)
        }

        for (i in 1..capSteps) {
            val a = (PI / 2.0) + (i.toDouble() / capSteps) * PI
            val cosA = cos(a).toFloat()
            val sinA = sin(a).toFloat()
            val x = cxL + r * cosA
            val y = (if (sinA < 0f) cyT else cyB) + r * sinA
            out.lineTo(x, y)
        }
        out.close()
    }

    private fun rightFlex(u: Float, amp: Float, phase: Float, topEdge: Boolean): Float {
        if (u <= 0.68f) return 0f
        val k = ((u - 0.68f) / 0.32f).coerceIn(0f, 1f)
        val env = k * k * (3f - 2f * k)
        val sign = if (topEdge) -1f else 1f
        val wave = 0.55f + 0.45f * sin(phase + u * 8f)
        return sign * amp * 0.45f * env * wave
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
