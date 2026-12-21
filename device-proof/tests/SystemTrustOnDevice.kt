package com.ardia.android.proof

import android.os.Build
import android.util.Log
import com.ardia.browser.SystemTrust
import java.net.URL
import java.security.KeyStore
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SystemTrustOnDevice {
    @Test
    fun publicSitesStillLoad() {
        val began = System.nanoTime()
        val client = SystemTrust.client().build()
        val ours = (System.nanoTime() - began) / 1_000_000
        val again = System.nanoTime().let { at -> SystemTrust.client().build(); (System.nanoTime() - at) / 1_000_000 }
        val plain = System.nanoTime().let { at -> OkHttpClient(); (System.nanoTime() - at) / 1_000_000 }
        val all = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
        val people = all.aliases().toList().count { it.startsWith("user:") }
        Log.i("TRUSTPROOF", "api ${Build.VERSION.SDK_INT} first client $ours ms, next $again ms, plain $plain ms; ${SystemTrust.systemOnly(all).size()} system authorities, $people installed by a person")
        assertEquals(1, people)
        assertEquals(204, client.newCall(Request.Builder().url("https://www.google.com/generate_204").build()).execute().use { it.code })
        assertTrue(SystemTrust.open(URL("https://github.com/robots.txt")).responseCode == 200)
    }
}
