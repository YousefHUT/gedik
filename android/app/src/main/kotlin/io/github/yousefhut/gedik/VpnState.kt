package io.github.yousefhut.gedik

/** Gedik'in açık olup olmadığını ekrana ve hızlı ayarlar kutucuğuna duyurur. */
object VpnState {
    /** Değişikliği bekleyenler; yalnızca ana iş parçacığında kullanılır. */
    private val listeners = mutableSetOf<() -> Unit>()

    /** Gedik'in açık olup olmadığı. */
    var isOn = false
        set(value) {
            field = value
            listeners.toList().forEach { it() }
        }

    /** Değişiklikleri dinlemeye başlar. */
    fun listen(listener: () -> Unit) {
        listeners += listener
    }

    /** Dinlemeyi bırakır. */
    fun forget(listener: () -> Unit) {
        listeners -= listener
    }
}
