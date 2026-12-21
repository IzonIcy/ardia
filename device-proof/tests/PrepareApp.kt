package com.ardia.android.proof

import androidx.test.platform.app.InstrumentationRegistry
import com.ardia.android.ArdiaRustApp
import com.ardia.android.Launch
import com.ardia.mobile.SettingKey
import kotlinx.coroutines.flow.filterIsInstance
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Test

class PrepareApp {
    private fun set(key: SettingKey) {
        val app = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as ArdiaRustApp
        val ready = runBlocking { app.launch.filterIsInstance<Launch.Ready>().first() }
        InstrumentationRegistry.getInstrumentation().runOnMainSync { ready.browser.store.setFlag(key, true) }
        Thread.sleep(500)
    }

    @Test
    fun finishOnboarding() = set(SettingKey.FINISHED_ONBOARDING)

    @Test
    fun clearDataOnExit() = set(SettingKey.CLEAR_DATA_ON_EXIT)
}
