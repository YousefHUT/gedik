package tr.com.yousefhut.gedik

import android.annotation.SuppressLint
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import kotlin.math.max
import kotlin.math.min

/**
 * Karttaki satırların tutamaktan sürüklenerek sıralanmasını sağlar.
 *
 * Sürüklerken satırlar yalnızca görüntüde kayar; parmak kalkınca [onDrop] eski ve yeni sırayla çağrılır.
 */
class DragSorter(private val rows: ViewGroup, private val onDrop: (from: Int, to: Int) -> Unit) {
    /** Parmağın ekrana dokunduğu yükseklik. */
    private var grabbedAt = 0f

    /** Satırın bırakılırsa geçeceği sıra. */
    private var target = 0

    /** Satırı, [handle] tutulunca sürüklenebilir yapar. */
    @SuppressLint("ClickableViewAccessibility") // Ekran okuyucu, satırın "yukarı/aşağı taşı" eylemlerini kullanır.
    fun attach(row: View, handle: View) {
        handle.setOnTouchListener { _, event ->
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> grab(row, event.rawY)
                MotionEvent.ACTION_MOVE -> move(row, event.rawY)
                MotionEvent.ACTION_UP -> drop(row, target)
                MotionEvent.ACTION_CANCEL -> drop(row, rows.indexOfChild(row))
            }
            true
        }
    }

    /** Satırı tutar ve diğerlerinin üstüne çıkarır. */
    private fun grab(row: View, y: Float) {
        grabbedAt = y
        target = rows.indexOfChild(row)
        rows.requestDisallowInterceptTouchEvent(true)
        row.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        row.setBackgroundResource(R.color.ink_hover)
        row.translationZ = LIFT
    }

    /** Satırı parmakla taşır; yarısını geçtiği satırlar ona yer açar. */
    private fun move(row: View, y: Float) {
        val from = rows.indexOfChild(row)
        val last = rows.getChildAt(rows.childCount - 1)
        val shift = max(-row.top.toFloat(), min(y - grabbedAt, (last.bottom - row.bottom).toFloat()))
        row.translationY = shift
        val center = row.top + row.height / 2f + shift
        val others = (0 until rows.childCount).filter { it != from }.map { rows.getChildAt(it) }
        val passed = others.count { it.top + it.height / 2f < center }
        if (passed == target) return
        target = passed
        row.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        others.forEachIndexed { index, other ->
            // Satır, tutulanın eski ve yeni yerinin arasındaysa bir sıra kayar.
            val offset = when (index) {
                in from until target -> -row.height
                in target until from -> row.height
                else -> 0
            }
            other.animate().translationY(offset.toFloat()).setDuration(SLIDE_TIME).start()
        }
    }

    /** Satırı bırakır; sıra değiştiyse dokunma bittikten sonra bildirir. */
    private fun drop(row: View, to: Int) {
        val from = rows.indexOfChild(row)
        row.translationZ = 0f
        row.setBackgroundResource(0)
        if (from == to) {
            for (index in 0 until rows.childCount) {
                rows.getChildAt(index).animate().translationY(0f).setDuration(SLIDE_TIME).start()
            }
        } else {
            rows.post { onDrop(from, to) }
        }
    }

    /** Sabit değerler. */
    private companion object {
        /** Sürüklenen satırın yüksekliği. */
        const val LIFT = 12f

        /** Satırların yer açma süresi (milisaniye). */
        const val SLIDE_TIME = 120L
    }
}
