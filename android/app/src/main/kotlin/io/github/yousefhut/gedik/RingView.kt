package io.github.yousefhut.gedik

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.AttributeSet
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Switch

/**
 * Halka G biçimindeki aç/kapa düğmesi.
 *
 * Kapalıyken halka bütündür. Açılınca sağında bir aralık oluşur ve içinden renkli bir çizgi çıkar.
 */
class RingView(context: Context, attributes: AttributeSet) : View(context, attributes) {
    /** Düğmenin gösterdiği hâl. */
    enum class Look {
        /** Kapalı. */
        CLOSED,

        /** Açık. */
        OPEN,

        /** Açık ama şifreli DNS'e ulaşılamıyor. */
        TROUBLE,
    }

    /** Halkanın kalemi. */
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }

    /** Çizginin kalemi. */
    private val bar = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }

    /** Halkanın çerçevesi. */
    private val bounds = RectF()

    /** Aralığın ne kadar açıldığı: 0 kapalı, 1 açık. */
    private var opening = 0f

    /** Süren açılma hareketi. */
    private var animation: ValueAnimator? = null

    /** Gösterilen hâl; değişince halka yumuşakça açılır veya kapanır. */
    var look = Look.CLOSED
        set(value) {
            if (field == value) return
            field = value
            animateTo(if (value == Look.CLOSED) 0f else 1f)
        }

    /** Halkayı ve açıksa çizgiyi çizer. */
    override fun onDraw(canvas: Canvas) {
        val unit = minOf(width, height) / 220f
        val (x, y) = width / 2f to height / 2f
        val radius = 76 * unit
        bounds.set(x - radius, y - radius, x + radius, y + radius)
        ring.strokeWidth = 30 * unit
        ring.color = context.getColor(if (look == Look.CLOSED) R.color.ring_off else R.color.ring_on)
        val gap = GAP_DEGREES * opening
        canvas.drawArc(bounds, gap / 2, 360 - gap, false, ring)
        if (opening > 0f) {
            bar.strokeWidth = 26 * unit
            bar.color = context.getColor(if (look == Look.TROUBLE) R.color.trouble else R.color.accent)
            canvas.drawLine(x - 4 * unit, y, x + (-4 + 90 * opening) * unit, y, bar)
        }
    }

    /** Ekran okuyuculara bunun bir anahtar olduğunu söyler. */
    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.className = Switch::class.java.name
        info.isCheckable = true
        info.isChecked = look != Look.CLOSED
    }

    /** Aralığı hedefe doğru kısa bir hareketle açar; sistemde hareketler kapalıysa hemen değişir. */
    private fun animateTo(target: Float) {
        animation?.cancel()
        animation = ValueAnimator.ofFloat(opening, target).apply {
            duration = 220
            addUpdateListener {
                opening = it.animatedValue as Float
                invalidate()
            }
            start()
        }
        invalidate()
    }

    /** Çizim ölçüleri. */
    private companion object {
        /** Tam açık aralığın açısı. */
        const val GAP_DEGREES = 88f
    }
}
