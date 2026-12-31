package uk.ccez.words.client

import org.json.JSONObject

fun main() {
    changesTest()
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
    val marked = SelectionPrompt(first)
    check(marked.input().getString("marked") == "🌱 Je me 【sens】 bien dans ce sens.")
    check(SelectionPrompt(last).input().getString("marked") == "🌱 Je me sens bien dans ce 【sens】.")
    val request = marked.request()
    val messages = request.getJSONArray("messages")
    check(request.getString("model") == SelectionPrompt.MODEL && request.getInt("max_tokens") == 192)
    check(messages.getJSONObject(0).getString("role") == "system")
    check(JSONObject(messages.getJSONObject(1).getString("content")).getString("term") == "sens")
    check(marked.parse("""{"term":"sens","word":"se sentir","meaning":"feel"}""") == ResolvedMeaning("se sentir", "feel"))
    val answer = JSONObject().put("term", "sens").put("word", "l’e\u0301cole").put("meaning", "school")
    check(marked.parse(answer.toString()).word == "l'école")
    for (bad in listOf("unclear", "a; b", "a / b", " two", "unknown", "a，b", "a,b", "a|b")) {
        check(runCatching { marked.parse(answer.put("meaning", bad).toString()) }.exceptionOrNull() is IllegalArgumentException)
    }
    for (bad in listOf("not json", """{"term":"other","word":"se sentir","meaning":"feel"}""",
        """{"term":"sens","word":"word!","meaning":"feel"}""",
        """{"term":"sens","word":"sens","meaning":"meaning"} extra""")) {
        check(runCatching { marked.parse(bad) }.exceptionOrNull() is IllegalArgumentException)
    }
    check(runCatching { marked.parse("""{"uncertain":true}""") }.exceptionOrNull() is UncertainSelection)
    val quoted = Selection("fr-CA", "sens", "【Tu】 sens quoi ?", 5)
    check(SelectionPrompt(quoted).input().getString("marked") == "[Tu] 【sens】 quoi ?")
}

private fun changesTest() {
    val server = com.sun.net.httpserver.HttpServer.create(java.net.InetSocketAddress("127.0.0.1", 0), 0)
    val calls = java.util.concurrent.LinkedBlockingQueue<String>()
    val refreshes = java.util.concurrent.LinkedBlockingQueue<Boolean>()
    val a = "a".repeat(24)
    val b = "b".repeat(24)
    var requests = 0
    server.createContext("/words/changes") { exchange ->
        calls.add(exchange.requestURI.query)
        val next = if (++requests < 3) a else b
        val body = JSONObject().put("token", next).toString().toByteArray()
        exchange.sendResponseHeaders(200, body.size.toLong())
        exchange.responseBody.use { it.write(body) }
    }
    server.start()
    val watcher = WordChanges({ "http://127.0.0.1:${server.address.port}/" }) { refreshes.add(true) }
    val sec = java.util.concurrent.TimeUnit.SECONDS
    try {
        watcher.start()
        watcher.start()
        check(refreshes.poll(3, sec) == true)
        check(calls.poll(3, sec) == "after=")
        check(calls.poll(3, sec) == "after=$a")
        check(calls.poll(3, sec) == "after=$a")
        check(refreshes.poll(3, sec) == true)
        check(calls.poll(3, sec) == "after=$b")
        watcher.stop()
        check(refreshes.isEmpty())
        watcher.start()
        check(calls.poll(3, sec) == "after=$b")
    } finally {
        watcher.stop()
        server.stop(0)
    }
}
