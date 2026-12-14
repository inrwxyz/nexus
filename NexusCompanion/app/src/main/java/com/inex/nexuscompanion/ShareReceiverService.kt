package com.inex.nexuscompanion

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ClipData
import android.content.ClipDescription
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.Uri
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import java.net.InetSocketAddress
import java.net.Socket
import java.util.Locale

/**
 * Unified foreground service for Nexus Companion:
 * 1) Maintains a single status notification ("Connected" / "Disconnected", hidden when unpaired)
 *    and keeps incoming Nexus Share listening ready as part of the paired Nexus link.
 * 2) Streams outgoing files (`ACTION_SEND_FILES`) with clean top-notification progress & Cancel.
 */
class ShareReceiverService : Service() {
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val sendQueue = ArrayDeque<List<Uri>>()
    private val queueLock = Any()

    @Volatile private var activeTxJob: Job? = null
    @Volatile private var txWorkerActive = false
    @Volatile private var lastKnownOnline = true
    private var networkCallback: ConnectivityManager.NetworkCallback? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        registerNetworkWatcher()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureChannels()
        val store = Store(this)

        when (intent?.action) {
            ACTION_CANCEL_SEND -> {
                synchronized(queueLock) { sendQueue.clear() }
                activeTxJob?.cancel()
                return if (store.isPaired) START_STICKY else START_NOT_STICKY
            }

            ACTION_SEND_FILES -> {
                val uris = extractSendUris(intent)
                val initialTitle = if (uris.size <= 1) "Sending file…" else "Sending ${uris.size} files…"
                promoteForeground(NOTIF_TX_ID, buildTxProgressNotification(initialTitle, "0%", 0, indeterminate = true))

                if (uris.isEmpty() || !store.isPaired) {
                    finishIdleState(store)
                    return if (store.isPaired) START_STICKY else START_NOT_STICKY
                }

                synchronized(queueLock) {
                    sendQueue.addLast(uris)
                    if (!txWorkerActive) {
                        txWorkerActive = true
                        launchTxWorker()
                    }
                }
                return START_STICKY
            }

            else -> {
                if (intent?.hasExtra(EXTRA_ONLINE) == true) {
                    lastKnownOnline = intent.getBooleanExtra(EXTRA_ONLINE, true)
                }
                if (!store.isPaired) {
                    ShareTransport.stopReceiver()
                    CompanionNotification.cancel(this)
                    if (!txWorkerActive) {
                        stopForeground(STOP_FOREGROUND_REMOVE)
                        stopSelf()
                    }
                    return START_NOT_STICKY
                }
                if (!txWorkerActive) {
                    promoteForeground(CompanionNotification.NOTIF_ID, CompanionNotification.build(this, store, lastKnownOnline))
                }
                ShareTransport.ensureReceiverRunning(applicationContext, store)
                if (intent?.hasExtra(EXTRA_ONLINE) != true) {
                    probeOnlineAsync(store)
                }
                return START_STICKY
            }
        }
    }

    private fun launchTxWorker() {
        val job = serviceScope.launch {
            val nm = getSystemService(NotificationManager::class.java)
            var lastPushMs = 0L
            var lastPct = -1
            try {
                while (true) {
                    val nextUris = synchronized(queueLock) {
                        if (sendQueue.isEmpty()) {
                            txWorkerActive = false
                            null
                        } else {
                            sendQueue.removeFirst()
                        }
                    } ?: break

                    val store = Store(this@ShareReceiverService)
                    val targetName = store.pcName.ifEmpty { "Nexus PC" }
                    lastPct = -1
                    lastPushMs = 0L

                    val result = try {
                        ShareTransport.sendUris(this@ShareReceiverService, store, nextUris) { p ->
                            val now = android.os.SystemClock.elapsedRealtime()
                            if (p.pct >= lastPct + 3 || (now - lastPushMs) >= 240L || p.pct >= 100) {
                                lastPct = p.pct
                                lastPushMs = now
                                val speedLine = if (p.mbps > 0.1) {
                                    String.format(Locale.US, "%d%% · %.1f MB/s", p.pct, p.mbps)
                                } else {
                                    "${p.pct}%"
                                }
                                nm?.notify(
                                    NOTIF_TX_ID,
                                    buildTxProgressNotification(shortDisplayName(p.fileName), speedLine, p.pct, indeterminate = p.pct == 0),
                                )
                            }
                        }
                    } catch (ce: CancellationException) {
                        ShareTransport.recordHistory(ShareRecord("tx", "Cancelled", 0L, false, "Cancelled"))
                        postOutcomeNotification("Transfer cancelled", shortDisplayName(nextUris.firstOrNull()?.lastPathSegment ?: "Transfer"))
                        throw ce
                    }

                    result.onSuccess { rec ->
                        postOutcomeNotification(shortDisplayName(rec.name), "Sent · ${formatTransferSize(rec.sizeBytes)}")
                    }.onFailure { err ->
                        postOutcomeNotification("Transfer failed", err.message ?: "Error")
                    }
                }
            } finally {
                synchronized(queueLock) { txWorkerActive = false }
                activeTxJob = null
                finishIdleState(Store(this@ShareReceiverService))
            }
        }
        activeTxJob = job
    }

    private fun registerNetworkWatcher() {
        val cm = getSystemService(ConnectivityManager::class.java) ?: return
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                val store = Store(this@ShareReceiverService)
                if (store.isPaired) probeOnlineAsync(store)
            }

            override fun onLost(network: Network) {
                val store = Store(this@ShareReceiverService)
                if (!store.isPaired) return
                val caps = cm.activeNetwork?.let { cm.getNetworkCapabilities(it) }
                val hasWifi = caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true ||
                    caps?.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) == true
                if (!hasWifi) {
                    lastKnownOnline = false
                    if (!txWorkerActive) CompanionNotification.update(this@ShareReceiverService, store, false)
                } else {
                    probeOnlineAsync(store)
                }
            }
        }
        networkCallback = cb
        val req = NetworkRequest.Builder()
            .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET)
            .build()
        runCatching { cm.registerNetworkCallback(req, cb) }
    }

    private fun probeOnlineAsync(store: Store) {
        if (!store.isPaired) return
        serviceScope.launch {
            val reachable = try {
                Socket().use { s ->
                    s.connect(InetSocketAddress(store.ip, store.port), 1800)
                    true
                }
            } catch (_: Exception) {
                false
            }
            lastKnownOnline = reachable
            if (!txWorkerActive && Store(this@ShareReceiverService).isPaired) {
                CompanionNotification.update(this@ShareReceiverService, store, reachable)
            }
        }
    }

    private fun finishIdleState(store: Store) {
        val nm = getSystemService(NotificationManager::class.java)
        if (store.isPaired) {
            promoteForeground(CompanionNotification.NOTIF_ID, CompanionNotification.build(this, store, lastKnownOnline))
            nm?.cancel(NOTIF_TX_ID)
            ShareTransport.ensureReceiverRunning(applicationContext, store)
            probeOnlineAsync(store)
        } else {
            nm?.cancel(NOTIF_TX_ID)
            CompanionNotification.cancel(this)
            ShareTransport.stopReceiver()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private fun promoteForeground(notifId: Int, notif: Notification) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(notifId, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(notifId, notif)
        }
    }

    private fun ensureChannels() {
        CompanionNotification.ensureChannel(this)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = getSystemService(NotificationManager::class.java) ?: return
        nm.createNotificationChannel(
            NotificationChannel(
                CHANNEL_TX_ID,
                "Nexus Share Transfer Progress",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                setShowBadge(false)
                description = "Live encrypted transfer speed and progress"
            },
        )
        nm.createNotificationChannel(
            NotificationChannel(
                CHANNEL_STATUS_ID,
                "Nexus Share Results",
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply {
                description = "Completion alerts for files sent to Nexus PC"
            },
        )
    }

    private fun buildTxProgressNotification(
        title: String,
        detail: String,
        pct: Int,
        indeterminate: Boolean,
    ): Notification {
        val openPi = PendingIntent.getActivity(
            this,
            10,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val cancelIntent = Intent(this, ShareReceiverService::class.java).setAction(ACTION_CANCEL_SEND)
        val cancelPi = PendingIntent.getService(
            this,
            11,
            cancelIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, CHANNEL_TX_ID)
            .setSmallIcon(R.drawable.ic_nexus_share_notif)
            .setContentTitle(title)
            .setContentText(detail)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setProgress(100, pct.coerceIn(0, 100), indeterminate)
            .setContentIntent(openPi)
            .addAction(0, "Cancel", cancelPi)
            .build()
    }

    private fun postOutcomeNotification(title: String, body: String) {
        val nm = getSystemService(NotificationManager::class.java) ?: return
        val openPi = PendingIntent.getActivity(
            this,
            12,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val n = NotificationCompat.Builder(this, CHANNEL_STATUS_ID)
            .setSmallIcon(R.drawable.ic_nexus_share_notif)
            .setContentTitle(title)
            .setContentText(body)
            .setAutoCancel(true)
            .setContentIntent(openPi)
            .build()
        nm.notify(NOTIF_DONE_ID, n)
    }

    private fun extractSendUris(intent: Intent): List<Uri> {
        val set = LinkedHashSet<Uri>()
        @Suppress("DEPRECATION")
        val extras: ArrayList<Uri>? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableArrayListExtra(EXTRA_URIS, Uri::class.java)
        } else {
            intent.getParcelableArrayListExtra(EXTRA_URIS)
        }
        if (extras != null) set.addAll(extras)
        intent.clipData?.let { clip ->
            for (i in 0 until clip.itemCount) {
                clip.getItemAt(i).uri?.let { set += it }
            }
        }
        return set.toList()
    }

    override fun onDestroy() {
        networkCallback?.let { cb ->
            runCatching { getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(cb) }
        }
        networkCallback = null
        activeTxJob?.cancel()
        serviceScope.cancel()
        val store = Store(this)
        if (!store.isPaired) {
            ShareTransport.stopReceiver()
            CompanionNotification.cancel(this)
        }
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL_TX_ID = "nexus_share_tx"
        private const val CHANNEL_STATUS_ID = "nexus_share_status"
        private const val NOTIF_TX_ID = 43
        private const val NOTIF_DONE_ID = 44

        const val ACTION_SEND_FILES = "com.inex.nexuscompanion.ACTION_SEND_FILES"
        const val ACTION_CANCEL_SEND = "com.inex.nexuscompanion.ACTION_CANCEL_SEND"
        private const val EXTRA_URIS = "extra_uris"
        private const val EXTRA_ONLINE = "extra_online"

        fun startSend(ctx: Context, uris: List<Uri>) {
            if (uris.isEmpty()) return
            val intent = Intent(ctx, ShareReceiverService::class.java).apply {
                action = ACTION_SEND_FILES
                putParcelableArrayListExtra(EXTRA_URIS, ArrayList(uris))
                val clip = ClipData(
                    ClipDescription("nexus-share", arrayOf("*/*")),
                    ClipData.Item(uris[0]),
                )
                for (i in 1 until uris.size) {
                    clip.addItem(ClipData.Item(uris[i]))
                }
                clipData = clip
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            ContextCompat.startForegroundService(ctx, intent)
        }

        fun sync(ctx: Context, store: Store, online: Boolean? = null) {
            val intent = Intent(ctx, ShareReceiverService::class.java)
            if (online != null) intent.putExtra(EXTRA_ONLINE, online)
            if (store.isPaired) {
                ContextCompat.startForegroundService(ctx, intent)
            } else {
                CompanionNotification.cancel(ctx)
                ctx.stopService(intent)
            }
        }

        private fun shortDisplayName(raw: String, maxLen: Int = 28): String {
            val clean = raw.substringAfterLast('/').substringAfterLast('\\').trim().ifEmpty { "File" }
            if (clean.length <= maxLen) return clean
            val head = clean.take(16).trimEnd()
            val tail = clean.takeLast(9).trimStart()
            return "$head…$tail"
        }

        private fun formatTransferSize(bytes: Long): String {
            if (bytes >= 1024L * 1024L * 1024L) {
                return String.format(Locale.US, "%.1f GB", bytes / (1024.0 * 1024.0 * 1024.0))
            }
            if (bytes >= 1024L * 1024L) {
                return String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
            }
            if (bytes >= 1024L) return "${bytes / 1024L} KB"
            return "$bytes B"
        }
    }
}
