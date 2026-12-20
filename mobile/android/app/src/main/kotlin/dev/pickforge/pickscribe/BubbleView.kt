package dev.pickforge.pickscribe

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.SweepGradient
import android.graphics.Typeface
import android.os.Build
import android.os.SystemClock
import android.provider.Settings
import android.view.View
import kotlin.math.log10
import kotlin.math.max

/**
 * Calíope's eyes become a waveform while listening. The rim and timer
 * indicate the dictation mode independently of speech activity.
 */
class BubbleView(context: Context) : View(context) {
    enum class Mode { IDLE, LISTENING, THINKING, READY, NOTICE }

    var mode = Mode.IDLE
        private set
    private var raw = false
    private var levelSource: () -> Float = { 0f }
    // The center follows the meter. Each pair follows the previous pair.
    private val levels = FloatArray(4)
    private val loud get() = levels[0]
    private var phase = 0f
    private var elapsedMs = 0L
    private var frozenElapsedMs = 0L

    // Geometry set in onSizeChanged.
    private var size = 0f
    private var cx = 0f
    private var cy = 0f
    private var discR = 0f
    private var density = context.resources.displayMetrics.density

    private val glow = Paint(Paint.ANTI_ALIAS_FLAG)
    private val shadow = Paint(Paint.ANTI_ALIAS_FLAG)
    private val body = Paint(Paint.ANTI_ALIAS_FLAG)
    private val sheen = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rim = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val arcPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val chipFill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = CHIP_BG
    }
    private val chipRim = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
    }
    private val chipText = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.MONOSPACE
        textAlign = Paint.Align.CENTER
        fontFeatureSettings = "tnum"
    }
    private val chipMark = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val portraitPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)

    private val discClip = Path()
    private val sheenClip = Path()
    private val checkPath = Path()
    private val arcBox = RectF()
    private val chipBox = RectF()
    private val spinBox = RectF()
    private val portraitDst = RectF()
    private val portraits = mutableMapOf<Mode, Bitmap>()

    init {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            requestedFrameRate = 1000f / FRAME_MS
        }
    }

    private var start = 0L
    private var last = 0L
    private var lastShownSec = -1L

    private val tick = object : Runnable {
        override fun run() {
            if (mode != Mode.LISTENING && mode != Mode.THINKING) return
            val now = SystemClock.uptimeMillis()
            if (mode == Mode.LISTENING) {
                elapsedMs = (now - start).coerceAtLeast(0L)
            }
            if (reducedMotion()) {
                stepReducedTick(this)
                return
            }
            phase = ((now - start) % PERIOD_MS) / PERIOD_MS.toFloat()
            val needsDraw = mode != Mode.LISTENING || stepListeningFrame(now)
            last = now
            if (needsDraw) invalidate()
            postOnAnimationDelayed(this, FRAME_MS)
        }
    }

    private fun stepReducedTick(self: Runnable) {
        if (mode != Mode.LISTENING) return
        val sec = elapsedMs / 1000L
        if (sec != lastShownSec) {
            lastShownSec = sec
            invalidate()
        }
        postOnAnimationDelayed(self, REDUCED_TIMER_MS)
    }

    private fun stepListeningFrame(now: Long): Boolean {
        val active = levels.any { it > 0f }
        val blend = ((now - last) / 80f).coerceIn(0.08f, 0.65f)
        for (i in levels.lastIndex downTo 0) {
            val target = if (i == 0) loudness(levelSource()) else levels[i - 1]
            levels[i] += (target - levels[i]) * blend
            if (levels[i] < 0.001f) levels[i] = 0f
        }
        val sec = elapsedMs / 1000L
        val changed = loud > 0f || active || sec != lastShownSec
        lastShownSec = sec
        return changed
    }

    fun idle() {
        elapsedMs = 0L
        frozenElapsedMs = 0L
        lastShownSec = -1L
        levels.fill(0f)
        setMode(Mode.IDLE)
    }

    fun listening(raw: Boolean, level: () -> Float) {
        this.raw = raw
        levelSource = level
        levels.fill(0f)
        elapsedMs = 0L
        frozenElapsedMs = 0L
        lastShownSec = -1L
        shade()
        setMode(Mode.LISTENING)
    }

    fun thinking() {
        frozenElapsedMs = elapsedMs
        shade()
        setMode(Mode.THINKING)
    }

    fun ready() {
        frozenElapsedMs = elapsedMs
        levels.fill(0f)
        shade()
        setMode(Mode.READY)
    }

    fun notice() {
        levels.fill(0f)
        shade()
        setMode(Mode.NOTICE)
    }

    private fun setMode(next: Mode) {
        val enteringActive = mode == Mode.IDLE || mode == Mode.READY || mode == Mode.NOTICE
        mode = next
        removeCallbacks(tick)
        shade()
        if (next == Mode.LISTENING || next == Mode.THINKING) {
            if (enteringActive || next == Mode.LISTENING) {
                start = SystemClock.uptimeMillis()
                last = start
            }
            invalidate()
            if (!reducedMotion() || next == Mode.LISTENING) {
                postOnAnimationDelayed(this.tick, if (reducedMotion()) REDUCED_TIMER_MS else FRAME_MS)
            }
        } else {
            invalidate()
        }
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(tick)
        super.onDetachedFromWindow()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        density = context.resources.displayMetrics.density
        size = minOf(w, h).toFloat()
        cx = w / 2f
        cy = h * 0.45f
        discR = size * 0.31f

        shadow.shader = RadialGradient(
            cx, cy + discR * 0.16f, discR * 1.28f,
            intArrayOf(alpha(Color.BLACK, 0.56f), alpha(Color.BLACK, 0.24f), Color.TRANSPARENT),
            floatArrayOf(0f, 0.72f, 1f),
            Shader.TileMode.CLAMP,
        )
        body.shader = RadialGradient(
            cx - discR * 0.18f, cy - discR * 0.26f, discR * 1.15f,
            intArrayOf(BODY_HI, BODY_MID, BODY_EDGE),
            floatArrayOf(0f, 0.74f, 1f),
            Shader.TileMode.CLAMP,
        )
        sheen.shader = LinearGradient(
            cx, cy - discR, cx, cy - discR * 0.08f,
            alpha(Color.WHITE, 0.22f), Color.TRANSPARENT,
            Shader.TileMode.CLAMP,
        )

        discClip.reset()
        discClip.addCircle(cx, cy, discR - max(1f, density), Path.Direction.CW)

        sheenClip.reset()
        sheenClip.addOval(
            cx - discR * 0.86f,
            cy - discR * 0.96f,
            cx + discR * 0.86f,
            cy - discR * 0.06f,
            Path.Direction.CW,
        )

        val half = discR * 0.79f
        val centerY = cy + discR * 0.055f
        portraitDst.set(cx - half, centerY - half, cx + half, centerY + half)

        rim.strokeWidth = max(1f, density * 1.1f)
        arcPaint.strokeWidth = max(1.8f, density * 2.0f)
        chipRim.strokeWidth = max(1f, density * 0.9f)
        chipText.textSize = (size * 0.145f).coerceIn(8.5f * density, 11.5f * density)
        chipMark.strokeWidth = max(1.5f, density * 1.6f)
        shade()
    }

    private fun shade() {
        if (size == 0f) return
        val accent = activeAccent()
        glow.shader = RadialGradient(
            cx, cy, size * 0.48f,
            intArrayOf(alpha(accent, 0.34f), alpha(accent, 0.14f), Color.TRANSPARENT),
            floatArrayOf(0f, 0.68f, 1f),
            Shader.TileMode.CLAMP,
        )
        arcPaint.shader = SweepGradient(
            cx, cy,
            intArrayOf(Color.TRANSPARENT, alpha(accent, 0.2f), accent, Color.TRANSPARENT),
            floatArrayOf(0f, 0.35f, ARC_TURN, 1f),
        )
    }

    override fun onDraw(canvas: Canvas) {
        val accent = activeAccent()
        val reduced = reducedMotion()

        // Ambient aura
        if (mode != Mode.IDLE) {
            val aura = when (mode) {
                Mode.LISTENING -> if (reduced) 0.45f else 0.32f + 0.68f * loud
                Mode.THINKING -> 0.42f
                Mode.READY -> 0.72f
                Mode.NOTICE -> 0.62f
                Mode.IDLE -> 0f
            }
            glow.alpha = (aura * 255f).toInt().coerceIn(0, 255)
            canvas.drawCircle(cx, cy, size * 0.48f, glow)
        }

        canvas.drawCircle(cx, cy + discR * 0.16f, discR * 1.28f, shadow)
        canvas.drawCircle(cx, cy, discR, body)

        // Keep the glass reflection behind the face.
        canvas.save()
        canvas.clipPath(discClip)
        canvas.drawPath(sheenClip, sheen)
        canvas.drawBitmap(portrait(), null, portraitDst, portraitPaint)
        if (mode == Mode.LISTENING) drawVoiceEyes(canvas, reduced)
        canvas.restore()

        // One rim carries the mode color and the processing arc.
        rim.color = when (mode) {
            Mode.IDLE -> alpha(Color.WHITE, 0.24f)
            Mode.LISTENING -> alpha(accent, 0.84f)
            Mode.THINKING -> alpha(accent, 0.48f)
            Mode.READY -> alpha(MINT, 0.92f)
            Mode.NOTICE -> alpha(AMBER, 0.90f)
        }
        canvas.drawCircle(cx, cy, discR - rim.strokeWidth / 2f, rim)

        if (mode == Mode.THINKING) drawOrbitalComet(canvas, reduced)
        if (mode != Mode.IDLE) {
            drawChinChip(canvas, accent, reduced)
        }
    }

    // Coordinates in the 192 px compact export. At rest only the two eyes
    // remain. The five new strokes open between them and out to the cheeks.
    private fun drawVoiceEyes(canvas: Canvas, reduced: Boolean) {
        val activity = if (reduced) 0f else ((max(loud, levels[2]) - 0.08f) / 0.32f).coerceIn(0f, 1f)
        val wave = activity * activity * (3f - 2f * activity)
        val scale = portraitDst.width() / 192f
        val y = portraitDst.top + 103f * scale
        for (i in -3..3) {
            val lane = kotlin.math.abs(i)
            val eye = lane == 2
            if (!eye && wave == 0f) continue
            val width = if (eye) 13f - 5f * wave else 8f
            val height = 9f + levels[lane] * PEAKS[lane]
            val span = (if (eye) 18f + (height - 18f) * wave else height) - width
            val x = cx + i * (11.5f + 1.5f * wave) * scale
            barPaint.color = if (lane == 3) COAT else LAMP
            if (!eye) barPaint.alpha = (255f * wave).toInt()
            barPaint.strokeWidth = width * scale
            val dy = span * scale / 2f
            canvas.drawLine(x, y - dy, x, y + dy, barPaint)
        }
    }

    private fun drawOrbitalComet(canvas: Canvas, reduced: Boolean) {
        val r = discR - arcPaint.strokeWidth / 2f
        arcBox.set(cx - r, cy - r, cx + r, cy + r)
        canvas.save()
        if (!reduced) {
            canvas.rotate(phase * 360f, cx, cy)
        } else {
            canvas.rotate(-90f, cx, cy)
        }
        canvas.drawArc(arcBox, 0f, ARC_TURN * 360f, false, arcPaint)
        canvas.restore()
    }

    private fun drawChinChip(canvas: Canvas, accent: Int, reduced: Boolean) {
        val chipH = (size * 0.22f).coerceIn(13f * density, 18f * density)
        val chipCy = (cy + discR + chipH * 0.24f).coerceAtMost(height - chipH / 2f - density)
        val timeText = formatTime(if (mode == Mode.LISTENING) elapsedMs else frozenElapsedMs)

        val chipW = when (mode) {
            Mode.READY, Mode.NOTICE -> chipH * 1.45f
            Mode.THINKING -> chipText.measureText(timeText) + chipH * 1.25f
            Mode.LISTENING -> chipText.measureText(timeText) + chipH * 0.78f
            Mode.IDLE -> return
        }.coerceAtMost(width - 2f * density)

        val halfW = chipW / 2f
        val halfH = chipH / 2f
        chipBox.set(cx - halfW, chipCy - halfH, cx + halfW, chipCy + halfH)

        chipFill.color = if (mode == Mode.NOTICE) NOTICE_CHIP_BG else CHIP_BG
        canvas.drawRoundRect(chipBox, halfH, halfH, chipFill)
        chipRim.color = when (mode) {
            Mode.READY -> alpha(MINT, 0.82f)
            Mode.NOTICE -> alpha(AMBER, 0.86f)
            Mode.THINKING -> alpha(accent, 0.45f)
            Mode.LISTENING -> alpha(accent, 0.58f)
            Mode.IDLE -> Color.TRANSPARENT
        }
        canvas.drawRoundRect(chipBox, halfH, halfH, chipRim)

        val textBaseline = chipCy - (chipText.descent() + chipText.ascent()) / 2f
        when (mode) {
            Mode.LISTENING -> {
                chipText.color = INK
                canvas.drawText(timeText, cx, textBaseline, chipText)
            }
            Mode.THINKING -> {
                val spinR = chipH * 0.24f
                val spinCx = chipBox.left + chipH * 0.52f
                spinBox.set(spinCx - spinR, chipCy - spinR, spinCx + spinR, chipCy + spinR)
                chipMark.color = accent
                val startAngle = if (reduced) -90f else (phase * 360f) % 360f
                canvas.drawArc(spinBox, startAngle, 230f, false, chipMark)
                chipText.color = alpha(INK, 0.84f)
                canvas.drawText(timeText, cx + spinR * 0.9f, textBaseline, chipText)
            }
            Mode.READY -> {
                val s = chipH * 0.24f
                checkPath.reset()
                checkPath.moveTo(cx - s * 1.05f, chipCy + s * 0.05f)
                checkPath.lineTo(cx - s * 0.22f, chipCy + s * 0.85f)
                checkPath.lineTo(cx + s * 1.12f, chipCy - s * 0.75f)
                chipMark.color = MINT
                canvas.drawPath(checkPath, chipMark)
            }
            Mode.NOTICE -> {
                val s = chipH * 0.24f
                chipMark.color = AMBER
                canvas.drawLine(cx, chipCy - s * 1.05f, cx, chipCy + s * 0.18f, chipMark)
                canvas.drawPoint(cx, chipCy + s * 0.95f, chipMark)
            }
            Mode.IDLE -> Unit
        }
    }

    private fun portrait(): Bitmap = portraits.getOrPut(mode) {
        val resource = when (mode) {
            Mode.IDLE -> R.drawable.caliope_idle
            Mode.LISTENING -> R.drawable.caliope_listening
            Mode.THINKING -> R.drawable.caliope_thinking
            Mode.NOTICE -> R.drawable.caliope_attention
            Mode.READY -> R.drawable.caliope_success
        }
        BitmapFactory.decodeResource(resources, resource)
    }

    private fun activeAccent(): Int = when (mode) {
        Mode.READY -> MINT
        Mode.NOTICE -> AMBER
        Mode.LISTENING, Mode.THINKING, Mode.IDLE -> if (raw) MARBLE else EMBER
    }

    private fun reducedMotion(): Boolean = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        !ValueAnimator.areAnimatorsEnabled()
    } else {
        Settings.Global.getFloat(
            context.contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        ) == 0f
    }

    private fun formatTime(ms: Long): String {
        val secs = (ms / 1000L).coerceAtLeast(0L)
        val m = secs / 60L
        val s = secs % 60L
        return "%02d:%02d".format(m, s)
    }

    private fun loudness(rms: Float) =
        ((20 * log10(max(rms, 1e-5f)) + 50f) / 35f).coerceIn(0f, 1f)

    private fun alpha(color: Int, alpha: Float) =
        (color and 0xFFFFFF) or ((alpha * 255f).toInt().coerceIn(0, 255) shl 24)

    companion object {
        private val PEAKS = floatArrayOf(32f, 10f, 24f, 6f)
        private val COAT = Color.parseColor("#FF9441")
        private val LAMP = Color.parseColor("#FFF4DC")
        private const val ARC_TURN = 0.68f
        private const val PERIOD_MS = 1_200L
        private const val FRAME_MS = 30L
        private const val REDUCED_TIMER_MS = 500L

        private val EMBER = Color.parseColor("#FF7A1A")
        private val MARBLE = Color.parseColor("#E9E6DF")
        private val MINT = Color.parseColor("#34D399")
        private val AMBER = Color.parseColor("#F59E0B")
        private val INK = Color.parseColor("#F2F2F3")
        private val CHIP_BG = Color.parseColor("#EB0E0E14")
        private val NOTICE_CHIP_BG = Color.parseColor("#F22A1E0C")
        private val BODY_HI = Color.parseColor("#E02C2C38")
        private val BODY_MID = Color.parseColor("#F0101016")
        private val BODY_EDGE = Color.parseColor("#F50C0C10")
    }
}
