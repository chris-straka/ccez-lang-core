package uk.ccez.words.client

import org.json.JSONObject

fun main() {
    val line = "🌱 Je me sens bien dans ce sens."
    val first = Selection("fr", "sens", line, 9, "I feel fine this way.")
    val last = first.copy(start = line.lastIndexOf("sens"))
    check(runCatching { first.copy(start = 8) }.isFailure)
    check(runCatching { first.copy(term = "sentir") }.isFailure)
    check(runCatching { first.copy(term = line.substring(1, 2), start = 1) }.isFailure)
    val preview = Reading("se sentir", "feel", "new")
    val other = Reading("sens", "meaning", "known")
    val requests = mutableListOf<JSONObject>()
    val client = WordsClient { path, body ->
        check(path == "/review/selection" && !body.has("lemma") && !body.has("word"))
        requests.add(body)
        val response = if (body.getInt("start") == first.start) preview else other
        response.copy(status = body.optString("status", response.status)).json()
    }
    check(client.preview(first) == preview)
    check(!requests.single().has("status") && Reading.expected(requests.single()) == null)
    check(client.preview(last) == other)
    val queued = first.request("learning", preview, 50).put("private", true)
    check(client.save(Selection.parse(queued), "learning", Reading.expected(queued), 50).status == "learning")
    val sent = requests.last()
    check(!sent.has("private") && sent.getLong("at") == 50L && Selection.parse(sent) == first)
    check(Reading.expected(sent) == preview)
    check(runCatching { Reading.expected(JSONObject().put("expectedWord", "sens")) }.isFailure)
    check(runCatching { first.request(expected = preview) }.isFailure)
    check(runCatching { first.request("unknown") }.isFailure)
    check(runCatching { client.save(first, "learning", other) }.isFailure)
    var calls = 0
    val conflict = WordsClient { _, _ -> calls++; error("409") }
    check(runCatching { conflict.save(last, "learning", other) }.isFailure && calls == 1)
}
