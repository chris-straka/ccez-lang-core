package uk.ccez.words.client

import java.net.HttpURLConnection
import java.net.URL
import org.json.JSONObject

/**
 * One visible consumer. The token is a wake-up only, never the sync cursor.
 * Reuse across resumes. Both callbacks run on the worker, so dispatch UI
 * work as needed. No keys, words or device identifiers go on the wire.
 */
class WordChanges(
    private val server: () -> String?,
    private val refresh: () -> Unit,
) {
    private var origin = ""
    private var token = ""
    @Volatile private var worker: Thread? = null
    @Volatile private var active: HttpURLConnection? = null

    @Synchronized fun start() {
        if (worker != null) return
        val thread = Thread(::run, "WordChanges").apply { isDaemon = true }
        worker = thread
        thread.start()
    }

    @Synchronized fun stop() {
        val previous = worker ?: return
        worker = null
        previous.interrupt()
        // Android may do socket I/O in disconnect. Never wait on the UI.
        active?.let { connection ->
            active = null
            Thread({ runCatching { connection.disconnect() } }, "StopWordChanges").apply { isDaemon = true }.start()
        }
    }

    private fun endpoint() = server()?.trim()?.trimEnd('/').orEmpty()

    private fun run() {
        val self = Thread.currentThread()
        var backoff = 1_000L
        while (worker === self) {
            try {
                val base = endpoint()
                if (base.isEmpty()) {
                    Thread.sleep(5_000)
                    continue
                }
                val previous = synchronized(this) { if (base == origin) token else "" }
                val url = URL("$base/words/changes?after=$previous")
                val http = url.openConnection() as HttpURLConnection
                synchronized(this) {
                    if (worker !== self) return
                    active = http
                }
                val next = try {
                    http.instanceFollowRedirects = false
                    http.connectTimeout = 5_000
                    http.readTimeout = 26_000
                    http.useCaches = false
                    check(http.responseCode == 200)
                    val body = http.inputStream.bufferedReader().use { input ->
                        val data = CharArray(256)
                        var length = 0
                        while (length < data.size) {
                            val n = input.read(data, length, data.size - length)
                            if (n < 0) break
                            length += n
                        }
                        require(length < data.size)
                        String(data, 0, length)
                    }
                    JSONObject(body).getString("token").also { require(TOKEN.matches(it)) }
                } finally {
                    synchronized(this) { if (active === http) active = null }
                    http.disconnect()
                }
                if (worker !== self) return
                if (endpoint() != base) continue
                if (next != previous) {
                    refresh()
                    synchronized(this) {
                        if (worker !== self) return
                        origin = base
                        token = next
                    }
                }
                backoff = 1_000L
                Thread.sleep(250) // coalesce a burst of edits
            } catch (_: InterruptedException) {
                return
            } catch (_: Exception) {
                if (worker !== self) return
                try { Thread.sleep(backoff) } catch (_: InterruptedException) { return }
                backoff = minOf(backoff * 2, 60_000L)
            }
        }
    }

    private companion object {
        val TOKEN = Regex("[a-f0-9]{24}")
    }
}
