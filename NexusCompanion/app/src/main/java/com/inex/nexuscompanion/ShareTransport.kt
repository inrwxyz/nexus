package com.inex.nexuscompanion

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.DataInputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

data class ShareProgress(
    val dir: String,
    val fileName: String,
    val pct: Int,
    val mbps: Double,
    val bytesDone: Long,
    val totalBytes: Long,
)

data class ShareRecord(
    val dir: String,
    val name: String,
    val sizeBytes: Long,
    val ok: Boolean,
    val detail: String,
)

private data class ResolvedUri(
    val uri: Uri,
    val name: String,
    val size: Long,
    val mime: String,
)

/**
 * Encrypted local Wi-Fi transfer engine for Nexus Companion (`NXSH` v1):
 * - Outgoing (`Phone -> PC`): connects directly to PC's `:41782`, authenticates via QR token, streams encrypted chunks.
 * - Incoming (`PC -> Phone`): event-driven blocking `ServerSocket(41783)` (`0%` idle CPU), saves directly to `Download/Nexus Share`.
 */
object ShareTransport {
    const val PHONE_SHARE_PORT = 41783
    private const val IO_BUF_BYTES = 2 * 1024 * 1024
    private const val PIPELINE_SLOTS = 4
    private const val SHARE_CHANNEL_ID = "nexus_share_files"
    private val rxRunning = AtomicBoolean(false)
    @Volatile private var rxSocket: ServerSocket? = null
    private val notifSeq = AtomicInteger(2100)

    private sealed class PipeMsg {
        class FileStart(val idx: Int, val item: ResolvedUri) : PipeMsg()
        class Chunk(val buf: ByteArray, val len: Int, val name: String) : PipeMsg()
        class FileEnd(val digest: ByteArray) : PipeMsg()
        data object StreamDone : PipeMsg()
        class StreamError(val err: Throwable) : PipeMsg()
    }

    private val _activeProgress = MutableStateFlow<ShareProgress?>(null)
    val activeProgress: StateFlow<ShareProgress?> = _activeProgress

    private val _recentHistory = MutableStateFlow<List<ShareRecord>>(emptyList())
    val recentHistory: StateFlow<List<ShareRecord>> = _recentHistory

    @Volatile var onIncomingSaved: ((ShareRecord) -> Unit)? = null

    fun recordHistory(rec: ShareRecord) {
        synchronized(_recentHistory) {
            _recentHistory.value = (listOf(rec) + _recentHistory.value).take(12)
        }
    }

    private fun tuneSocket(sock: Socket) {
        runCatching { sock.tcpNoDelay = true }
        runCatching { sock.trafficClass = 0x08 }
        runCatching { sock.sendBufferSize = IO_BUF_BYTES }
        runCatching { sock.receiveBufferSize = IO_BUF_BYTES }
        sock.soTimeout = 30_000
    }

    suspend fun sendUris(
        ctx: Context,
        store: Store,
        uris: List<Uri>,
        onProgress: (ShareProgress) -> Unit = {},
    ): Result<ShareRecord> = withContext(Dispatchers.IO) {
        if (!store.isPaired) {
            return@withContext Result.failure(IllegalStateException("Pair your phone with Nexus PC first."))
        }
        val resolved = resolveUris(ctx, uris)
        if (resolved.isEmpty()) {
            return@withContext Result.failure(IllegalArgumentException("No readable files selected."))
        }

        val totalBytes = resolved.sumOf { it.size }
        val host = store.ip
        val port = store.sharePort
        val token = store.token

        try {
            Socket().use { sock ->
                sock.connect(InetSocketAddress(host, port), 5000)
                tuneSocket(sock)
                val keys = clientHandshake(sock.getInputStream(), sock.getOutputStream(), token)
                val out = BufferedOutputStream(sock.getOutputStream(), IO_BUF_BYTES)
                val txCodec = ShareCrypto.FrameSessionCodec(keys.c2s, ShareCrypto.PREFIX_C2S)
                var txSeq = 0L

                val filesJson = JSONArray()
                for (item in resolved) {
                    filesJson.put(
                        JSONObject()
                            .put("name", item.name)
                            .put("size", item.size)
                            .put("mime", item.mime)
                    )
                }
                val manifest = JSONObject()
                    .put("device", Build.MODEL ?: "Android Device")
                    .put("total_bytes", totalBytes)
                    .put("files", filesJson)
                    .toString()
                    .toByteArray(Charsets.UTF_8)

                txSeq = txCodec.encryptAndWrite(
                    out, txSeq, ShareCrypto.FRAME_MANIFEST, manifest,
                )

                val startedNs = System.nanoTime()
                var sentTotal = 0L
                var lastEmitNs = 0L
                var lastPct = -1
                val firstProgress = ShareProgress("tx", resolved[0].name, 0, 0.0, 0L, totalBytes)
                _activeProgress.value = firstProgress
                onProgress(firstProgress)

                // Pipelined producer-consumer: overlaps flash storage IO + SHA-256 with AES-GCM + Wi-Fi TX.
                val emptyPool = ArrayBlockingQueue<ByteArray>(PIPELINE_SLOTS).apply {
                    repeat(PIPELINE_SLOTS) { add(ByteArray(ShareCrypto.CHUNK_SIZE)) }
                }
                val readyQueue = ArrayBlockingQueue<PipeMsg>(PIPELINE_SLOTS * 2 + 4)
                val stopped = AtomicBoolean(false)
                val readerThread = Thread({
                    try {
                        resolved.forEachIndexed { idx, item ->
                            if (stopped.get()) return@Thread
                            readyQueue.put(PipeMsg.FileStart(idx, item))
                            val digest = MessageDigest.getInstance("SHA-256")
                            val stream = ctx.contentResolver.openInputStream(item.uri)
                                ?: throw IllegalStateException("Cannot read ${item.name}")
                            BufferedInputStream(stream, IO_BUF_BYTES).use { bin ->
                                while (!stopped.get()) {
                                    val buf = emptyPool.take()
                                    if (stopped.get()) break
                                    var filled = 0
                                    while (filled < buf.size && !stopped.get()) {
                                        val n = bin.read(buf, filled, buf.size - filled)
                                        if (n <= 0) break
                                        filled += n
                                    }
                                    if (filled <= 0) {
                                        emptyPool.offer(buf)
                                        break
                                    }
                                    digest.update(buf, 0, filled)
                                    readyQueue.put(PipeMsg.Chunk(buf, filled, item.name))
                                }
                            }
                            if (!stopped.get()) {
                                readyQueue.put(PipeMsg.FileEnd(digest.digest()))
                            }
                        }
                        if (!stopped.get()) readyQueue.put(PipeMsg.StreamDone)
                    } catch (t: Throwable) {
                        if (!stopped.get()) {
                            readyQueue.clear()
                            readyQueue.offer(PipeMsg.StreamError(t))
                        }
                    }
                }, "NexusShareDiskReader").apply {
                    isDaemon = true
                    start()
                }

                try {
                    loop@ while (true) {
                        currentCoroutineContext().ensureActive()
                        val msg = readyQueue.poll(150, TimeUnit.MILLISECONDS) ?: continue
                        when (msg) {
                            is PipeMsg.FileStart -> {
                                val startMeta = JSONObject()
                                    .put("index", msg.idx)
                                    .put("name", msg.item.name)
                                    .put("size", msg.item.size)
                                    .put("mime", msg.item.mime)
                                    .toString()
                                    .toByteArray(Charsets.UTF_8)
                                txSeq = txCodec.encryptAndWrite(
                                    out, txSeq, ShareCrypto.FRAME_FILE_START, startMeta,
                                )
                            }
                            is PipeMsg.Chunk -> {
                                txSeq = try {
                                    txCodec.encryptAndWrite(
                                        out, txSeq, ShareCrypto.FRAME_FILE_CHUNK, msg.buf, msg.len,
                                    )
                                } finally {
                                    emptyPool.offer(msg.buf)
                                }
                                sentTotal += msg.len
                                val pct = if (totalBytes > 0) ((sentTotal.coerceAtMost(totalBytes) * 100) / totalBytes).toInt() else 100
                                val nowNs = System.nanoTime()
                                if (pct >= lastPct + 2 || (nowNs - lastEmitNs) >= 180_000_000L || sentTotal >= totalBytes) {
                                    lastPct = pct
                                    lastEmitNs = nowNs
                                    val elapsedSec = (nowNs - startedNs) / 1_000_000_000.0
                                    val mbps = if (elapsedSec > 0.001) (sentTotal / (1024.0 * 1024.0)) / elapsedSec else 0.0
                                    val prog = ShareProgress("tx", msg.name, pct, mbps, sentTotal, totalBytes)
                                    _activeProgress.value = prog
                                    onProgress(prog)
                                }
                            }
                            is PipeMsg.FileEnd -> {
                                txSeq = txCodec.encryptAndWrite(
                                    out, txSeq, ShareCrypto.FRAME_FILE_END, msg.digest,
                                )
                            }
                            is PipeMsg.StreamDone -> break@loop
                            is PipeMsg.StreamError -> throw msg.err
                        }
                    }
                } finally {
                    stopped.set(true)
                    readerThread.interrupt()
                    emptyPool.offer(ByteArray(0))
                    readyQueue.clear()
                    runCatching { readerThread.join(1000) }
                }

                txCodec.encryptAndWrite(
                    out, txSeq, ShareCrypto.FRAME_SESSION_END, ByteArray(0),
                )
                out.flush()

                val ackCodec = ShareCrypto.FrameSessionCodec(keys.s2c, ShareCrypto.PREFIX_S2C)
                val (ack, _) = ackCodec.readAndDecrypt(DataInputStream(sock.getInputStream()), 0L)
                if (ack.type != ShareCrypto.FRAME_ACK || !ack.payload.contentEquals("OK".toByteArray(Charsets.US_ASCII))) {
                    throw IllegalStateException("PC did not confirm file receipt")
                }

                val totalSec = ((System.nanoTime() - startedNs) / 1_000_000_000.0).coerceAtLeast(0.001)
                val avgMbps = (sentTotal / (1024.0 * 1024.0)) / totalSec
                val label = if (resolved.size == 1) resolved[0].name else "${resolved.size} files (${resolved[0].name})"
                val detail = String.format(java.util.Locale.US, "Synced to %s · %.1f MB/s", store.pcName, avgMbps)
                val rec = ShareRecord("tx", label, sentTotal, true, detail)
                recordHistory(rec)
                Result.success(rec)
            }
        } catch (ce: CancellationException) {
            throw ce
        } catch (e: Exception) {
            recordHistory(ShareRecord("tx", "Transfer failed", 0L, false, e.message ?: "Error"))
            Result.failure(e)
        } finally {
            _activeProgress.value = null
        }
    }

    fun ensureReceiverRunning(ctx: Context, store: Store) {
        if (!store.isPaired) return
        if (!rxRunning.compareAndSet(false, true)) return
        val appCtx = ctx.applicationContext
        Thread({
            try {
                val srv = ServerSocket()
                srv.reuseAddress = true
                srv.bind(InetSocketAddress(PHONE_SHARE_PORT))
                rxSocket = srv
                while (rxRunning.get() && !srv.isClosed) {
                    val client = try {
                        srv.accept()
                    } catch (_: Exception) {
                        break
                    }
                    Thread({
                        handleIncomingFromPc(appCtx, store, client)
                    }, "NexusShareRxWorker").start()
                }
            } catch (_: Exception) {
                // Port bind error exits cleanly without busy loops.
            } finally {
                rxRunning.set(false)
                try { rxSocket?.close() } catch (_: Exception) {}
                rxSocket = null
            }
        }, "NexusShareRxAccept").start()
    }

    fun stopReceiver() {
        rxRunning.set(false)
        try { rxSocket?.close() } catch (_: Exception) {}
        rxSocket = null
    }

    private fun handleIncomingFromPc(ctx: Context, store: Store, sock: Socket) {
        sock.use { s ->
            try {
                tuneSocket(s)
                val token = store.token
                if (!store.isPaired || token.isEmpty()) {
                    s.getOutputStream().write(byteArrayOf(2))
                    return
                }
                val keys = serverHandshake(s.getInputStream(), s.getOutputStream(), token)
                val din = DataInputStream(BufferedInputStream(s.getInputStream(), IO_BUF_BYTES))
                val rxCodec = ShareCrypto.FrameSessionCodec(keys.c2s, ShareCrypto.PREFIX_C2S)
                val plainBuf = rxCodec.lastPlainBuffer()
                var rxSeq = 0L

                val (mType, mLen, seq1) = rxCodec.readAndDecryptInto(din, rxSeq)
                rxSeq = seq1
                if (mType != ShareCrypto.FRAME_MANIFEST) return
                val manifest = JSONObject(String(plainBuf, 0, mLen, Charsets.UTF_8))
                val filesArr = manifest.optJSONArray("files") ?: return
                val count = filesArr.length()
                if (count <= 0) return

                var firstName = ""
                var firstSavedUri: Uri? = null
                var totalBytes = 0L

                for (i in 0 until count) {
                    val (sType, sLen, seq2) = rxCodec.readAndDecryptInto(din, rxSeq)
                    rxSeq = seq2
                    if (sType != ShareCrypto.FRAME_FILE_START) return
                    val meta = JSONObject(String(plainBuf, 0, sLen, Charsets.UTF_8))
                    val safeName = ShareCrypto.sanitizeFilename(meta.optString("name", "nexus-file"))
                    val declaredSize = meta.optLong("size", 0L)
                    if (firstName.isEmpty()) firstName = safeName

                    val hasher = MessageDigest.getInstance("SHA-256")
                    var written = 0L
                    val target = openDownloadTarget(ctx, safeName)
                    try {
                        target.stream.use { destOut ->
                            while (true) {
                                val (pktType, pktLen, seqNext) = rxCodec.readAndDecryptInto(din, rxSeq)
                                rxSeq = seqNext
                                when (pktType) {
                                    ShareCrypto.FRAME_FILE_CHUNK -> {
                                        written += pktLen
                                        if (written > declaredSize) {
                                            throw IllegalStateException("File size overflow")
                                        }
                                        hasher.update(plainBuf, 0, pktLen)
                                        destOut.write(plainBuf, 0, pktLen)
                                    }
                                    ShareCrypto.FRAME_FILE_END -> {
                                        if (written != declaredSize) {
                                            throw IllegalStateException("Truncated file")
                                        }
                                        if (pktLen != 32 || !MessageDigest.isEqual(hasher.digest(), plainBuf.copyOf(pktLen))) {
                                            throw IllegalStateException("SHA-256 checksum mismatch")
                                        }
                                        destOut.flush()
                                        break
                                    }
                                    else -> throw IllegalStateException("Unexpected frame $pktType")
                                }
                            }
                        }
                        target.commit()
                        if (firstSavedUri == null) firstSavedUri = target.viewUri
                        totalBytes += written
                    } catch (err: Exception) {
                        target.abort()
                        throw err
                    }
                }

                val (endType, _, _) = rxCodec.readAndDecryptInto(din, rxSeq)
                if (endType != ShareCrypto.FRAME_SESSION_END) return

                val out = s.getOutputStream()
                ShareCrypto.writeEncryptedFrame(
                    out, keys.s2c, ShareCrypto.PREFIX_S2C, 0L, ShareCrypto.FRAME_ACK, "OK".toByteArray(Charsets.US_ASCII),
                )
                out.flush()

                val label = if (count == 1) firstName else "$count files ($firstName)"
                postSavedNotification(ctx, label, firstSavedUri)
                val rec = ShareRecord("rx", label, totalBytes, true, "Saved to Downloads/Nexus Share")
                recordHistory(rec)
                onIncomingSaved?.invoke(rec)
            } catch (_: Exception) {
                // Failed/rejected sessions drop cleanly.
            }
        }
    }

    private fun clientHandshake(input: InputStream, out: OutputStream, token: String): ShareCrypto.SessionKeys {
        val kp = ShareCrypto.generateEphemeralP256()
        val myPub = ShareCrypto.encodeUncompressedPub(kp.public as ECPublicKey)
        val cSalt = ShareCrypto.randomSalt()
        val tokHash = ShareCrypto.tokenSecretHash(token)
        val cMac = ShareCrypto.clientProof(tokHash, myPub, cSalt)

        out.write(ShareCrypto.MAGIC)
        out.write(byteArrayOf(ShareCrypto.PROTO_VER, ShareCrypto.DIR_PHONE_TO_PC))
        out.write(myPub)
        out.write(cSalt)
        out.write(cMac)
        out.flush()

        val din = DataInputStream(input)
        val status = din.readByte().toInt()
        if (status != 0) {
            throw SecurityException(
                when (status) {
                    1 -> "PC rejected authentication token (try re-pairing)"
                    2 -> "Phone Link is turned off on PC"
                    else -> "Handshake rejected ($status)"
                }
            )
        }

        val sPubRaw = ByteArray(ShareCrypto.PUB_KEY_LEN).also { din.readFully(it) }
        val sSalt = ByteArray(ShareCrypto.SALT_LEN).also { din.readFully(it) }
        val sMac = ByteArray(ShareCrypto.MAC_LEN).also { din.readFully(it) }

        val expectedSMac = ShareCrypto.serverProof(tokHash, myPub, sPubRaw, cSalt, sSalt)
        if (!MessageDigest.isEqual(expectedSMac, sMac)) {
            throw SecurityException("PC identity verification failed")
        }

        val peerPub = ShareCrypto.decodeUncompressedPub(sPubRaw, kp.public as ECPublicKey)
        val secret = ShareCrypto.computeEcdhSecret(kp.private as ECPrivateKey, peerPub)
        return ShareCrypto.deriveSessionKeys(secret, tokHash, cSalt, sSalt)
    }

    private fun serverHandshake(input: InputStream, out: OutputStream, token: String): ShareCrypto.SessionKeys {
        val din = DataInputStream(input)
        val header = ByteArray(4 + 1 + 1 + ShareCrypto.PUB_KEY_LEN + ShareCrypto.SALT_LEN + ShareCrypto.MAC_LEN)
        din.readFully(header)

        if (!header.copyOfRange(0, 4).contentEquals(ShareCrypto.MAGIC) ||
            header[4] != ShareCrypto.PROTO_VER ||
            header[5] != ShareCrypto.DIR_PC_TO_PHONE
        ) {
            out.write(byteArrayOf(1))
            throw SecurityException("Invalid Nexus Share header")
        }

        val cPubRaw = header.copyOfRange(6, 6 + ShareCrypto.PUB_KEY_LEN)
        val cSalt = header.copyOfRange(6 + ShareCrypto.PUB_KEY_LEN, 6 + ShareCrypto.PUB_KEY_LEN + ShareCrypto.SALT_LEN)
        val cMac = header.copyOfRange(6 + ShareCrypto.PUB_KEY_LEN + ShareCrypto.SALT_LEN, header.size)

        val tokHash = ShareCrypto.tokenSecretHash(token)
        val expectedCMac = ShareCrypto.clientProof(tokHash, cPubRaw, cSalt)
        if (!MessageDigest.isEqual(expectedCMac, cMac)) {
            out.write(byteArrayOf(1))
            throw SecurityException("Invalid client auth proof")
        }

        val kp = ShareCrypto.generateEphemeralP256()
        val sPub = ShareCrypto.encodeUncompressedPub(kp.public as ECPublicKey)
        val sSalt = ShareCrypto.randomSalt()
        val peerPub = ShareCrypto.decodeUncompressedPub(cPubRaw, kp.public as ECPublicKey)
        val secret = ShareCrypto.computeEcdhSecret(kp.private as ECPrivateKey, peerPub)
        val sMac = ShareCrypto.serverProof(tokHash, cPubRaw, sPub, cSalt, sSalt)

        out.write(byteArrayOf(0))
        out.write(sPub)
        out.write(sSalt)
        out.write(sMac)
        out.flush()

        return ShareCrypto.deriveSessionKeys(secret, tokHash, cSalt, sSalt)
    }

    private fun resolveUris(ctx: Context, uris: List<Uri>): List<ResolvedUri> {
        val cr = ctx.contentResolver
        return uris.mapNotNull { uri ->
            var name: String? = null
            var size = -1L
            cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val ni = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    val si = c.getColumnIndex(OpenableColumns.SIZE)
                    if (ni >= 0) name = c.getString(ni)
                    if (si >= 0 && !c.isNull(si)) size = c.getLong(si)
                }
            }
            if (size < 0) {
                size = runCatching {
                    cr.openAssetFileDescriptor(uri, "r")?.use { it.length } ?: -1L
                }.getOrDefault(-1L)
            }
            if (size < 0) {
                size = runCatching {
                    cr.openInputStream(uri)?.use { inp ->
                        var total = 0L
                        val skipBuf = ByteArray(16384)
                        while (true) {
                            val r = inp.read(skipBuf)
                            if (r <= 0) break
                            total += r
                        }
                        total
                    } ?: -1L
                }.getOrDefault(-1L)
            }
            if (size < 0) return@mapNotNull null
            val mime = cr.getType(uri) ?: "application/octet-stream"
            val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime)
            val fallbackName = "shared-${System.currentTimeMillis()}" + (if (!ext.isNullOrBlank()) ".$ext" else "")
            val safeName = ShareCrypto.sanitizeFilename(name ?: fallbackName)
            ResolvedUri(uri, safeName, size, mime)
        }
    }

    private interface DownloadTarget {
        val stream: OutputStream
        val viewUri: Uri?
        fun commit()
        fun abort()
    }

    private fun openDownloadTarget(ctx: Context, safeName: String): DownloadTarget {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val cr = ctx.contentResolver
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, safeName)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Nexus Share")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val uri = cr.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("MediaStore Downloads insert failed")
            val os = cr.openOutputStream(uri) ?: run {
                cr.delete(uri, null, null)
                throw IllegalStateException("MediaStore output stream failed")
            }
            return object : DownloadTarget {
                override val stream = BufferedOutputStream(os, IO_BUF_BYTES)
                override val viewUri = uri
                override fun commit() {
                    val done = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
                    cr.update(uri, done, null, null)
                }
                override fun abort() {
                    runCatching { cr.delete(uri, null, null) }
                }
            }
        } else {
            @Suppress("DEPRECATION")
            val dir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "Nexus Share")
            dir.mkdirs()
            val file = uniqueFile(dir, safeName)
            val part = File(dir, "${file.name}.nxpart")
            return object : DownloadTarget {
                override val stream = BufferedOutputStream(FileOutputStream(part), IO_BUF_BYTES)
                override val viewUri: Uri? = null
                override fun commit() {
                    if (!part.renameTo(file)) throw IllegalStateException("Rename failed")
                }
                override fun abort() {
                    runCatching { part.delete() }
                }
            }
        }
    }

    private fun uniqueFile(dir: File, name: String): File {
        val f = File(dir, name)
        if (!f.exists()) return f
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        for (i in 1..999) {
            val cand = File(dir, "$stem ($i)$ext")
            if (!cand.exists()) return cand
        }
        return File(dir, "${stem}-${System.currentTimeMillis()}$ext")
    }

    private fun postSavedNotification(ctx: Context, label: String, viewUri: Uri?) {
        val nm = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val ch = NotificationChannel(
                SHARE_CHANNEL_ID,
                "Nexus Share Transfers",
                NotificationManager.IMPORTANCE_HIGH,
            ).apply {
                description = "Received files saved directly from your Nexus PC"
            }
            nm.createNotificationChannel(ch)
        }
        val tapIntent = if (viewUri != null) {
            Intent(Intent.ACTION_VIEW).setData(viewUri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        } else {
            Intent(ctx, MainActivity::class.java)
        }
        val pi = PendingIntent.getActivity(
            ctx,
            notifSeq.get(),
            tapIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val n = NotificationCompat.Builder(ctx, SHARE_CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_nexus_share_notif)
            .setContentTitle("Saved from Nexus PC")
            .setContentText("$label → Downloads/Nexus Share")
            .setAutoCancel(true)
            .setContentIntent(pi)
            .build()
        nm.notify(notifSeq.incrementAndGet(), n)
    }
}
