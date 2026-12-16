package dev.pickforge.pickscribe

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Color
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.provider.Settings
import android.text.TextUtils
import android.view.Gravity
import android.view.WindowManager
import android.view.animation.PathInterpolator
import android.widget.TextView
import dev.pickforge.pickscribe.BubblePlacement.Area
import kotlin.math.ceil

/** One untouchable line of recent speech. Never takes focus from the input field. */
class Caption(private val context: Context, private val params: WindowManager.LayoutParams) {
    private val windows = context.getSystemService(WindowManager::class.java)
    private val density get() = context.resources.displayMetrics.density
    private var label: TextView? = null
    private var text = ""
    private var keyboardTop: Int? = null
    private lateinit var placement: CaptionPlacement
    private var animation: ValueAnimator? = null
    private var target = 0
    private var textWidth = 0

    init {
        params.gravity = Gravity.TOP or Gravity.START
        params.flags = params.flags or WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE
    }

    private fun dp(value: Int) = (value * density).toInt()
    private fun Rect.area() = Area(left, top, right, bottom)

    fun show(text: String, bubble: Rect, area: Rect, keyboardTop: Int?) {
        this.text = text.trim().replace(WHITESPACE, " ")
        this.keyboardTop = keyboardTop
        place(bubble, area)
    }

    fun keyboardChanged(top: Int?, bubble: Rect, area: Rect) {
        if (label == null || top == keyboardTop) return
        keyboardTop = top
        place(bubble, area)
    }

    fun place(bubble: Rect, area: Rect) {
        if (text.isEmpty()) {
            remove()
            return
        }
        val view = label ?: create()
        placement = CaptionPlacement(area.area(), bubble.area(), keyboardTop, dp(10))
        val limit = placement.limit(dp(280))
        textWidth = ceil(view.paint.measureText(text)).toInt()
        val natural = textWidth + view.paddingLeft + view.paddingRight
        val width = minOf(limit, natural)
        val start = captionStart(params.width, width, limit, reducedMotion())
        if (width == target && animation?.isRunning == true && start == params.width && start != width) {
            render(view, start)
            return
        }
        animation?.cancel()
        target = width
        render(view, start)
        if (start == width) return
        animation = ValueAnimator.ofInt(start, width).apply {
            duration = 360
            interpolator = PathInterpolator(0.28f, 0.76f, 0.24f, 1f)
            addUpdateListener { render(view, it.animatedValue as Int) }
            start()
        }
    }

    private fun reducedMotion() = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        !ValueAnimator.areAnimatorsEnabled()
    } else {
        Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
    }

    private fun render(view: TextView, width: Int) {
        val room = (width - view.paddingLeft - view.paddingRight).coerceAtLeast(0)
        val paint = view.paint
        val fits = if (textWidth <= room) text.length else
            paint.breakText(text, false, (room - paint.measureText("…")).coerceAtLeast(0f), null)
        val shown = captionTail(text, fits)
        if (view.text.toString() != shown) view.text = shown
        val height = view.lineHeight + view.paddingTop + view.paddingBottom
        val (x, y) = placement.position(width, height)
        params.width = width
        params.x = x
        params.y = y
        if (label == null) {
            windows.addView(view, params)
            label = view
        } else {
            windows.updateViewLayout(view, params)
        }
    }

    fun remove() {
        animation?.cancel()
        animation = null
        text = ""
        params.width = WindowManager.LayoutParams.WRAP_CONTENT
        label?.let(windows::removeView)
        label = null
    }

    private fun create() = TextView(context).apply {
        textSize = 14f
        setTextColor(TEXT)
        setPadding(dp(14), dp(9), dp(14), dp(9))
        includeFontPadding = false
        isSingleLine = true
        setHorizontallyScrolling(false)
        ellipsize = TextUtils.TruncateAt.START
        background = GradientDrawable().apply {
            cornerRadius = dp(20).toFloat()
            setColor(PANEL)
            setStroke(dp(1), BORDER)
        }
    }

    companion object {
        private val WHITESPACE = Regex("\\s+")
        private val TEXT = Color.parseColor("#F2F2F3")
        private val PANEL = Color.parseColor("#F2353538")
        private val BORDER = Color.parseColor("#1AFFFFFF")
    }
}
