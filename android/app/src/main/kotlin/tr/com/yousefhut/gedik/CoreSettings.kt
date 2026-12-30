package tr.com.yousefhut.gedik

import android.content.Context
import java.io.File

/** Çekirdeğin dosyalarda tuttuğu ayarlar; her değişiklik çalışan Gedik'e hemen uygulanır. */
class CoreSettings(context: Context) {
    /** Bir seçeneğin saklanan değeri ve ekranda görünen adı. */
    class Option(val value: String, val label: String)

    /** DNS listesindeki bir sunucu. */
    class Server(
        val id: String,
        val label: String,
        val address: String,
        val isUsed: Boolean,
        val isCustom: Boolean,
    )

    /** Ayar dosyalarının klasörü. */
    val folder: String = File(context.filesDir, "settings").path

    /** İndirilen engelleme listelerinin klasörü. */
    val cache: String = File(context.cacheDir, "lists").path

    /** Adres engellemenin açık olup olmadığı. */
    val isBlocking get() = read("filter") == "true"

    /** Sorguların kaydedilip kaydedilmediği. */
    val recordsQueries get() = read("record_queries") == "true"

    /** Listelerin sunulan güncelleme aralıkları. */
    val intervals get() = rows("intervals").map { Option(it[0], it[1]) }

    /** DNS sunucuları, deneme sırasıyla. */
    val servers get() = rows("dns").map { Server(it[0], it[1], it[2], it[3] == "1", it[4] == "1") }

    /** Ayarın metin hâlini okur. */
    fun read(key: String): String = Core.read(folder, key)

    /** Satır satır saklanan listeyi okur. */
    fun items(key: String): List<String> = read(key).lines().filter { it.isNotEmpty() }

    /** Ayarı kaydeder; kabul edilmezse nedenini, edilirse boş metin döner. */
    fun write(key: String, value: String): String = Core.write(folder, key, value)

    /** Sekmeyle ayrılmış satırları okur. */
    private fun rows(key: String) = items(key).map { it.split('\t') }
}
