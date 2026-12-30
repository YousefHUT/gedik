package tr.com.yousefhut.gedik

import android.content.Context
import java.io.File

/** Çekirdeğin dosyalarda tuttuğu ayarlar; her değişiklik çalışan Gedik'e hemen uygulanır. */
class CoreSettings(context: Context) {
    /** Bir seçeneğin saklanan değeri ve ekranda görünen adı. */
    class Option(val value: String, val label: String)

    /** Otomatik DNS sırasındaki bir sunucu. */
    class Server(val id: String, val label: String, val isUsed: Boolean)

    /** Ayar dosyalarının klasörü. */
    val folder: String = File(context.filesDir, "settings").path

    /** İndirilen reklam listelerinin klasörü. */
    val cache: String = File(context.cacheDir, "lists").path

    /** Reklam süzgecinin açık olup olmadığı. */
    val isFilterOn get() = read("filter") == "true"

    /** Sorulan adların kaydedilip kaydedilmediği. */
    val recordsQueries get() = read("record_queries") == "true"

    /** Listelerin sunulan güncelleme aralıkları. */
    val intervals get() = options("intervals")

    /** Hazır DNS sunucuları. */
    val providers get() = options("providers")

    /** Otomatik DNS sırası; önce denenenler gelir. */
    val order get() = rows("order").map { Server(it[0], it[1], it[2] == "1") }

    /** Ayarın metin hâlini okur. */
    fun read(key: String): String = Core.read(folder, key)

    /** Ayarı kaydeder; kabul edilmezse nedenini, edilirse boş metin döner. */
    fun write(key: String, value: String): String = Core.write(folder, key, value)

    /** Seçenek listesini okur. */
    private fun options(key: String) = rows(key).map { Option(it[0], it[1]) }

    /** Sekmeyle ayrılmış satırları okur. */
    private fun rows(key: String) = read(key).lines().filter { it.isNotEmpty() }.map { it.split('\t') }
}
