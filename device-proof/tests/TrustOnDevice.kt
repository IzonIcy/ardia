package com.ardia.android.proof

import android.net.http.SslError
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.webkit.SslErrorHandler
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.test.platform.app.InstrumentationRegistry
import com.ardia.android.chatgpt.ChatGPTHttp
import com.ardia.android.update.GitHubJsonAnswer
import com.ardia.android.update.ReleaseFetch
import com.ardia.blocking.HttpFilterListDownloader
import com.ardia.browser.HttpDownloadTransport
import com.ardia.design.HttpFaviconFetcher
import com.ardia.research.ResearchFetch
import com.ardia.sync.GoogleDriveClient
import com.ardia.talk.TalkVoiceHttp
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketAddress
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.net.SocketFactory
import kotlinx.coroutines.runBlocking
import okhttp3.Dns
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.Assert.assertEquals
import org.junit.Test

class TrustOnDevice {
    private val origin = "https://10.0.2.2:8443"
    private val named = "https://trust.example:8443/a.png"
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val expected = InstrumentationRegistry.getArguments().getString("expect")
    private val publicAddress = InetAddress.getByAddress(byteArrayOf(93, 184.toByte(), 216.toByte(), 34))
    private val names = object : Dns { override fun lookup(hostname: String) = listOf(publicAddress) }
    private val sockets = object : SocketFactory() {
        override fun createSocket(): Socket = object : Socket() {
            override fun connect(endpoint: SocketAddress, timeout: Int) = super.connect(InetSocketAddress("10.0.2.2", 8443), timeout)
        }
        override fun createSocket(host: String, port: Int): Socket = throw UnsupportedOperationException()
        override fun createSocket(host: String, port: Int, localHost: InetAddress, localPort: Int): Socket = throw UnsupportedOperationException()
        override fun createSocket(host: InetAddress, port: Int): Socket = throw UnsupportedOperationException()
        override fun createSocket(address: InetAddress, port: Int, localAddress: InetAddress, localPort: Int): Socket = throw UnsupportedOperationException()
    }

    private fun say(line: String) = Log.i("TRUSTPROOF", "api ${Build.VERSION.SDK_INT} $line")

    @Test
    fun aPageLoads() {
        val outcome = LinkedBlockingQueue<String>()
        instrumentation.runOnMainSync {
            val web = WebView(instrumentation.targetContext)
            web.webViewClient = object : WebViewClient() {
                override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
                    handler.cancel()
                    outcome += "refused"
                }
                override fun onPageFinished(view: WebView, url: String) { outcome += "accepted, title ${view.title}" }
            }
            web.loadUrl("$origin/page")
        }
        val said = outcome.poll(30, TimeUnit.SECONDS)
        say("page load: $said")
        assertEquals("accepted, title trusted", said)
    }

    @Test
    fun nativeClients() {
        val clients = linkedMapOf<String, suspend () -> Any?>(
            "filter lists" to { HttpFilterListDownloader(timeoutMillis = 8_000).fetch("$origin/list", null, null, true).status },
            "icons and artwork" to { HttpFaviconFetcher(names = names, sockets = sockets).fetch(named)?.size ?: error("nothing fetched") },
            "Reader and Browse for Me" to { ResearchFetch(names, sockets).exchange(Request.Builder().url(named).build(), 8_000, { true }) { it.code } },
            "page downloads" to { HttpDownloadTransport(8_000).run { open("$origin/file", emptyMap(), newCall(null)) } },
            "update check" to { ReleaseFetch().gitHubJson("$origin/json", SystemClock.elapsedRealtime() + 8_000).also { check(it is GitHubJsonAnswer.Json) { "$it" } } },
            "voice download" to { TalkVoiceHttp.get("$origin/voice").status },
            "ChatGPT" to { ChatGPTHttp.send(Request.Builder().url("$origin/json").build(), 8).second },
            "Drive sync" to { GoogleDriveClient({ "token" }, origin = "$origin/".toHttpUrl()).accountId() },
        )
        val outcomes = clients.mapValues { (name, fetch) ->
            val failure = runCatching { runBlocking { fetch() } }.exceptionOrNull()
            val outcome = if (failure == null) "accepted" else "refused"
            say("$name: $outcome${failure?.let { " (${it.javaClass.simpleName}: ${it.message?.take(90)})" }.orEmpty()}")
            outcome
        }
        val plain = runCatching { OkHttpClient().newCall(Request.Builder().url("$origin/json").build()).execute().use { it.code } }
        say("a plain OkHttpClient in this app: ${plain.getOrElse { it.javaClass.simpleName }}")
        assertEquals(clients.keys.associateWith { expected }, outcomes)
    }
}
