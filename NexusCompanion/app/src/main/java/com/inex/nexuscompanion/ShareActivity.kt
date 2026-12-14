package com.inex.nexuscompanion

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity

/**
 * Headless Share Sheet trampoline (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`):
 * Hands granted URIs straight to [ShareReceiverService] and finishes immediately so the
 * user stays in Gallery/Files while encrypted progress updates live in the top notification.
 */
class ShareActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val uris = extractUris(intent)
        val store = Store(this)

        if (uris.isEmpty()) {
            finish()
            return
        }
        if (!store.isPaired) {
            Toast.makeText(this, "Open Nexus Companion first to pair your PC via QR.", Toast.LENGTH_LONG).show()
            finish()
            return
        }

        ShareReceiverService.startSend(this, uris)
        finish()
    }

    private fun extractUris(intent: Intent?): List<Uri> {
        if (intent == null) return emptyList()
        val ordered = LinkedHashSet<Uri>()
        when (intent.action) {
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                val u: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                }
                if (u != null) ordered += u
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                @Suppress("DEPRECATION")
                val arr: ArrayList<Uri>? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                }
                if (arr != null) ordered.addAll(arr)
            }
        }
        intent.clipData?.let { clip ->
            for (i in 0 until clip.itemCount) {
                clip.getItemAt(i).uri?.let { ordered += it }
            }
        }
        return ordered.toList()
    }
}
