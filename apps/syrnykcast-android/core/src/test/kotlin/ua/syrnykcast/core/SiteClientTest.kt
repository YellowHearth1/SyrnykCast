package ua.syrnykcast.core

import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

class SiteClientTest {
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    private val base get() = "http://127.0.0.1:${server.address.port}"
    private var agent = ""

    private fun answer(path: String, code: Int, body: String, location: String? = null) {
        server.createContext(path) { exchange ->
            agent = exchange.requestHeaders.getFirst("User-Agent").orEmpty()
            location?.let { exchange.responseHeaders.add("Location", it) }
            val bytes = body.toByteArray()
            exchange.sendResponseHeaders(code, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
    }

    @AfterTest
    fun stop() = server.stop(0)

    @Test
    fun aStatusAndANameAreRead() {
        answer("/api/v1/status", 200, """{"live": true, "title": "Етер", "viewers": 7}""")
        answer("/api/v1/channel", 200, """{"site_name": "Канал Олени"}""")
        answer(
            "/api/v1/look",
            200,
            """{"version": 1, "channel": {"palette": {"light": true, "bg": "#ffffff", "panel": "#f4f4f5", "raised": "#e8e8ea",
               "line": "#d0d0d4", "text": "#111114", "muted": "#4a4a52", "accent": "#7a4f00", "danger": "#b00020",
               "ok": "#1b6e3a", "live": "#c00000"}, "layout": {"text_scale": 110}}}""",
        )
        server.start()
        val client = SiteClient("SyrnykCast-Android/test")
        assertEquals(StreamState(live = true, title = "Етер", viewers = 7), client.status(base))
        assertEquals("SyrnykCast-Android/test", agent)
        assertEquals("Канал Олени", client.channel(base)?.name)
        val look = client.look(base)
        assertEquals(110, look?.layout?.textScale)
        assertEquals(look?.palette, look?.usablePalette)
    }

    @Test
    fun redirectsErrorsAndHugeAnswersAreRefused() {
        answer("/api/v1/status", 302, "", location = "https://elsewhere.example/")
        answer("/api/v1/channel", 200, "x".repeat(64 * 1024 + 1))
        server.start()
        val client = SiteClient("test")
        assertEquals("сайт відповів кодом 302", assertFailsWith<SiteException> { client.status(base) }.message)
        assertEquals("відповідь завелика", assertFailsWith<SiteException> { client.channel(base) }.message)
        server.stop(0)
        assertTrue(assertFailsWith<SiteException> { client.status(base) }.message!!.isNotEmpty())
    }
}
