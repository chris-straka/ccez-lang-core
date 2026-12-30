package uk.ccez.words.client

import org.json.JSONObject

/** One occurrence in the displayed text. start counts UTF-16 units in sentence. */
data class Selection(
    val lang: String,
    val term: String,
    val sentence: String,
    val start: Int,
    val translation: String? = null,
) {
    init {
        require(lang.isNotBlank() && term.isNotBlank() && term == term.trim())
        require(term.codePointsCount() <= 100 && term.none { it.isISOControl() || it in "【】" })
        require(sentence.codePointsCount() <= 1200 && (translation?.codePointsCount() ?: 0) <= 1200)
        require(start >= 0 && sentence.startsWith(term, start))
        require(!term.first().isLowSurrogate() && !term.last().isHighSurrogate())
    }

    /** Reuse this selection for a save. Never send a local guess as a reading. */
    fun request(status: String? = null, expected: Reading? = null, at: Long? = null): JSONObject {
        require(status != null || (expected == null && at == null))
        require(at == null || at > 0)
        return JSONObject().apply {
            put("lang", lang)
            put("term", term)
            put("sentence", sentence)
            put("start", start)
            if (!translation.isNullOrBlank()) put("translation", translation)
            if (status != null) put("status", checkedStatus(status))
            if (at != null) put("at", at)
            if (expected != null) {
                put("expectedWord", expected.word)
                put("expectedMeaning", expected.meaning)
            }
        }
    }

    companion object {
        /** A queue entry can have its own metadata. Only the explicit fields cross the wire. */
        fun parse(json: JSONObject): Selection {
            val start = json.get("start")
            require(start is Int || start is Long && start in 0..Int.MAX_VALUE.toLong())
            return Selection(json.text("lang"), json.text("term"), json.text("sentence"),
                (start as Number).toInt(), if (json.isNull("translation")) null else json.text("translation"))
        }
    }
}

/** The status can change independently of the interpretation. */
data class Reading(val word: String, val meaning: String, val status: String) {
    init {
        require(word.isNotBlank() && meaning.isNotBlank())
        checkedStatus(status)
    }

    fun json(): JSONObject = JSONObject().put("word", word).put("meaning", meaning).put("status", status)

    companion object {
        fun parse(json: JSONObject) = Reading(json.text("word"), json.text("meaning"), json.text("status"))

        fun expected(json: JSONObject): Reading? {
            if (!json.has("expectedWord") && !json.has("expectedMeaning")) return null
            return Reading(json.text("expectedWord"), json.text("expectedMeaning"), "new")
        }
    }
}

private fun JSONObject.text(key: String) = get(key) as? String ?: error("Missing Words field: $key")
private fun String.codePointsCount() = codePointCount(0, length)
private fun checkedStatus(s: String) = s.also { require(it == "new" || it == "known" || it == "learning") }

/** Call from the app's IO dispatcher. The transport owns pairing, auth and cancellation.
 * HTTP 409 means refresh the preview. Never retry that save without the expected pair.
 */
class WordsClient(private val post: (path: String, body: JSONObject) -> JSONObject) {
    fun preview(selection: Selection): Reading = Reading.parse(post(PATH, selection.request()))

    fun save(selection: Selection, status: String, expected: Reading? = null, at: Long? = null): Reading {
        val reading = Reading.parse(post(PATH, selection.request(status, expected, at)))
        check(expected == null || expected.word == reading.word && expected.meaning == reading.meaning) {
            "Words reading changed"
        }
        return reading
    }

    companion object {
        const val PATH = "/review/selection"
    }
}
