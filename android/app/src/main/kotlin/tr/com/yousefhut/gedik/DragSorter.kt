package tr.com.yousefhut.gedik

import android.annotation.SuppressLint
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup

/** Karttaki satırların tutamaktan sürüklenerek sıralanmasını sağlar; [onDrop] parmak kalkınca çağrılır. */
class DragSorter(private val rows: ViewGroup, private val onDrop: () -> Unit) {
    /** Parmağın satıra dokunduğu yükseklik. */
    private var grabbedAt = 0f

    /** Satırı, [handle] tutulunca sürüklenebilir yapar. */
    @SuppressLint("ClickableViewAccessibility") // Ekran okuyucu, satırın "yukarı/aşağı taşı" eylemlerini kullanır.
    fun attach(row: View, handle: View) {
        handle.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> grab(row, event.rawY)
                MotionEvent.ACTION_MOVE -> move(row, event.rawY)
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> drop(row)
            }
            true
        }
    }

    /** Satırı tutar ve diğerlerinin üstüne çıkarır. */
    private fun grab(row: View, y: Float) {
        grabbedAt = y
        rows.requestDisallowInterceptTouchEvent(true)
        row.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        row.setBackgroundResource(R.color.ink_hover)
        row.translationZ = LIFT
    }

    /** Satırı parmakla taşır; yarısını geçtiği komşusuyla yer değiştirir. */
    private fun move(row: View, y: Float) {
        val shift = y - grabbedAt
        val index = rows.indexOfChild(row)
        val target = if (shift > 0) index + 1 else index - 1
        val neighbour = rows.getChildAt(target)
        if (neighbour != null && kotlin.math.abs(shift) > neighbour.height / 2f) {
            val step = if (shift > 0) neighbour.height else -neighbour.height
            // Tutulan görünüm yerinde kalırsa dokunma kesilmez; bu yüzden komşu taşınır.
            rows.removeViewAt(target)
            rows.addView(neighbour, index)
            grabbedAt += step
            row.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        }
        val atTop = rows.indexOfChild(row) == 0
        val atBottom = rows.indexOfChild(row) == rows.childCount - 1
        val left = y - grabbedAt
        row.translationY = if (atTop && left < 0 || atBottom && left > 0) 0f else left
    }

    /** Satırı bırakır ve yeni sırayı bildirir. */
    private fun drop(row: View) {
        row.translationY = 0f
        row.translationZ = 0f
        row.background = null
        onDrop()
    }

    /** Sabit değerler. */
    private companion object {
        /** Sürüklenen satırın yüksekliği. */
        const val LIFT = 12f
    }
}
