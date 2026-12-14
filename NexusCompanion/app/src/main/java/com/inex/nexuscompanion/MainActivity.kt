package com.inex.nexuscompanion

import android.graphics.Color
import android.media.AudioManager
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.lifecycleScope
import com.inex.nexuscompanion.ui.NexusApp
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val net = Net()
    private lateinit var store: Store

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
        )
        store = Store(this)

        volumeControlStream = AudioManager.STREAM_MUSIC

        setContent {
            NexusTheme {
                NexusApp(store, net)
            }
        }
    }

    override fun onDestroy() {
        if (!store.isPaired) {
            ShareTransport.stopReceiver()
        }
        super.onDestroy()
    }

    override fun onResume() {
        super.onResume()
        val online = net.capabilities.value.online
        CompanionNotification.update(applicationContext, store, online)
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && store.isPaired) {
            net.configure(store.ip, store.port, store.token, store.udpPort)
            lifecycleScope.launch {
                val st = net.status()
                val isOnline = st != PcState.Offline
                ShareReceiverService.sync(applicationContext, store, isOnline)
                if (isOnline && store.clipboardSync) {
                    ClipboardSyncHelper.syncClipboardNow(applicationContext, store, net)
                }
                if (isOnline && store.shareWallpaper) {
                    WallpaperSyncHelper.syncIfEnabled(applicationContext, store, net)
                }
            }
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (store.isPaired) {
            when (keyCode) {
                KeyEvent.KEYCODE_VOLUME_UP -> { net.volumeUp(); return true }
                KeyEvent.KEYCODE_VOLUME_DOWN -> { net.volumeDown(); return true }
            }
        }
        return super.onKeyDown(keyCode, event)
    }
}
