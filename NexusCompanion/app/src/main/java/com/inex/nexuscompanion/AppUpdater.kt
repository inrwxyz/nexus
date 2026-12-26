package com.inex.nexuscompanion

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale

data class ApkAsset(
    val name: String,
    val url: String,
    val sha256: String?,
    val sizeBytes: Long,
)

data class AppUpdateInfo(
    val available: Boolean,
    val currentVersion: String,
    val latestVersion: String,
    val releaseUrl: String,
    val asset: ApkAsset?,
    val error: String? = null,
    val httpCode: Int? = null,
)

object AppUpdater {
    const val RELEASES_URL = "https://github.com/inrwxyz/inex-link/releases"
    private const val LATEST_API_URL = "https://api.github.com/repos/inrwxyz/inex-link/releases/latest"
    private const val MAX_REDIRECTS = 5

    private val ALLOWED_HOSTS = setOf(
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
    )

    private val _latestState = MutableStateFlow<AppUpdateInfo?>(null)
    val latestState: StateFlow<AppUpdateInfo?> = _latestState

    fun currentVersion(ctx: Context): String = runCatching {
        @Suppress("DEPRECATION")
        ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName.orEmpty()
    }.getOrDefault("0.0.0").ifBlank { "0.0.0" }

    internal fun parseSemver(raw: String): Triple<Long, Long, Long> {
        val clean = raw.trim().trimStart('v', 'V')
        val core = clean.substringBefore('-').substringBefore('+')
        val parts = core.split('.')
        fun p(i: Int): Long = parts.getOrNull(i)?.toLongOrNull() ?: 0L
        return Triple(p(0), p(1), p(2))
    }

    internal fun isNewer(latest: String, current: String): Boolean {
        val (la, lb, lc) = parseSemver(latest)
        val (ca, cb, cc) = parseSemver(current)
        if (la != ca) return la > ca
        if (lb != cb) return lb > cb
        return lc > cc
    }

    internal fun isAllowedDownloadUrl(raw: String): Boolean {
        if (!raw.startsWith("https://")) return false
        val rest = raw.removePrefix("https://")
        val authority = rest.substringBefore('/').substringBefore('?').substringBefore('#')
        val host = authority.substringBefore(':').lowercase(Locale.US)
        return host in ALLOWED_HOSTS
    }

    internal fun extractSha256Hex(rawDigest: String?): String? {
        val trimmed = rawDigest?.trim().orEmpty()
        val hex = when {
            trimmed.startsWith("sha256:") -> trimmed.removePrefix("sha256:")
            trimmed.startsWith("SHA256:") -> trimmed.removePrefix("SHA256:")
            else -> return null
        }
        return if (hex.length == 64 && hex.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
            hex.lowercase(Locale.US)
        } else {
            null
        }
    }

    internal fun sanitizeApkName(raw: String?, version: String): String {
        val fallback = "InexLinkCompanion-$version.apk"
        val clean = raw.orEmpty().filter {
            it.isLetterOrDigit() || it == '.' || it == '-' || it == '_'
        }
        return if (clean.lowercase(Locale.US).endsWith(".apk") && clean.length >= 8) clean else fallback
    }

    internal fun selectApkAsset(assets: List<ApkAsset>): ApkAsset? {
        val preferred = assets.firstOrNull { a ->
            val n = a.name.lowercase(Locale.US)
            (n.startsWith("inexlink") || n.startsWith("inex-link")) && n.endsWith(".apk")
        }
        val fallback = assets.firstOrNull { it.name.lowercase(Locale.US).endsWith(".apk") }
        return (preferred ?: fallback)?.takeIf { isAllowedDownloadUrl(it.url) }
    }

    private fun openVerifiedGet(startUrl: String, accept: String?, readTimeoutMs: Int, userAgent: String): HttpURLConnection {
        var currentUrl = startUrl
        repeat(MAX_REDIRECTS + 1) {
            if (!isAllowedDownloadUrl(currentUrl) && currentUrl != LATEST_API_URL) {
                throw SecurityException("Untrusted update host")
            }
            val conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = false
                requestMethod = "GET"
                connectTimeout = 10_000
                readTimeout = readTimeoutMs
                setRequestProperty("User-Agent", userAgent)
                if (accept != null) setRequestProperty("Accept", accept)
            }
            val code = conn.responseCode
            if (code in setOf(301, 302, 303, 307, 308)) {
                val loc = conn.getHeaderField("Location").orEmpty()
                conn.disconnect()
                if (loc.isBlank()) throw IllegalStateException("Empty redirect")
                currentUrl = URL(URL(currentUrl), loc).toString()
                if (!isAllowedDownloadUrl(currentUrl)) {
                    throw SecurityException("Refusing redirect to untrusted host")
                }
            } else {
                return conn
            }
        }
        throw IllegalStateException("Too many redirects")
    }

    suspend fun checkLatestRelease(ctx: Context): AppUpdateInfo = withContext(Dispatchers.IO) {
        val current = currentVersion(ctx)
        val ua = "InexLinkAndroid/$current"
        var conn: HttpURLConnection? = null
        try {
            conn = openVerifiedGet(
                startUrl = LATEST_API_URL,
                accept = "application/vnd.github+json",
                readTimeoutMs = 10_000,
                userAgent = ua,
            )
            val code = conn.responseCode
            if (code != 200) {
                val info = AppUpdateInfo(
                    available = false,
                    currentVersion = current,
                    latestVersion = "",
                    releaseUrl = RELEASES_URL,
                    asset = null,
                    error = "HTTP $code",
                    httpCode = code,
                )
                _latestState.value = info
                return@withContext info
            }
            val raw = conn.inputStream.bufferedReader().use { it.readText() }
            val json = JSONObject(raw)
            val tag = json.optString("tag_name").trim()
            if (tag.isEmpty()) {
                val info = AppUpdateInfo(false, current, "", RELEASES_URL, null, "Empty release tag")
                _latestState.value = info
                return@withContext info
            }
            val cleanVer = tag.trimStart('v', 'V')
            val htmlUrl = json.optString("html_url").ifBlank { RELEASES_URL }
            val arr = json.optJSONArray("assets")
            val candidates = mutableListOf<ApkAsset>()
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val name = o.optString("name")
                    val url = o.optString("browser_download_url")
                    val sha = extractSha256Hex(o.optString("digest"))
                    val size = o.optLong("size", 0L)
                    if (name.isNotBlank() && url.isNotBlank()) {
                        candidates += ApkAsset(name, url, sha, size)
                    }
                }
            }
            val picked = selectApkAsset(candidates)
            val info = AppUpdateInfo(
                available = isNewer(cleanVer, current),
                currentVersion = current,
                latestVersion = cleanVer,
                releaseUrl = htmlUrl,
                asset = picked,
            )
            _latestState.value = info
            info
        } catch (e: Exception) {
            val info = AppUpdateInfo(
                available = false,
                currentVersion = current,
                latestVersion = "",
                releaseUrl = RELEASES_URL,
                asset = null,
                error = e.message?.take(80) ?: "Network error",
            )
            _latestState.value = info
            info
        } finally {
            conn?.disconnect()
        }
    }

    suspend fun downloadApk(
        ctx: Context,
        info: AppUpdateInfo,
        onProgress: (Int) -> Unit,
    ): Result<File> = withContext(Dispatchers.IO) {
        val asset = info.asset ?: return@withContext Result.failure(IllegalStateException("No APK asset found in this release."))
        if (!isAllowedDownloadUrl(asset.url)) {
            return@withContext Result.failure(SecurityException("Refusing to download from an untrusted URL."))
        }
        val dir = File(ctx.cacheDir, "updates").apply { mkdirs() }
        val fileName = sanitizeApkName(asset.name, info.latestVersion)
        val partFile = File(dir, "$fileName.part")
        val finalFile = File(dir, fileName)
        if (partFile.exists()) partFile.delete()

        var conn: HttpURLConnection? = null
        try {
            conn = openVerifiedGet(
                startUrl = asset.url,
                accept = "application/octet-stream",
                readTimeoutMs = 120_000,
                userAgent = "InexLinkAndroid/${info.currentVersion}",
            )
            val code = conn.responseCode
            if (code != 200) {
                return@withContext Result.failure(IllegalStateException("Download failed (HTTP $code)"))
            }
            val total = conn.contentLengthLong.takeIf { it > 0L } ?: asset.sizeBytes
            val md = MessageDigest.getInstance("SHA-256")
            var downloaded = 0L
            var lastPct = -1
            conn.inputStream.use { input ->
                FileOutputStream(partFile).use { out ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        md.update(buf, 0, n)
                        downloaded += n
                        if (total > 0L) {
                            val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
                            if (pct != lastPct) {
                                lastPct = pct
                                onProgress(pct)
                            }
                        }
                    }
                    out.flush()
                }
            }
            val expectedSha = asset.sha256
            if (expectedSha != null) {
                val actualSha = md.digest().joinToString("") { "%02x".format(it) }
                if (!actualSha.equals(expectedSha, ignoreCase = true)) {
                    partFile.delete()
                    return@withContext Result.failure(SecurityException("APK checksum mismatch (SHA-256)."))
                }
            }
            if (finalFile.exists()) finalFile.delete()
            if (!partFile.renameTo(finalFile)) {
                partFile.copyTo(finalFile, overwrite = true)
                partFile.delete()
            }
            Result.success(finalFile)
        } catch (e: Exception) {
            if (partFile.exists()) partFile.delete()
            Result.failure(e)
        } finally {
            conn?.disconnect()
        }
    }

    fun canInstallPackages(ctx: Context): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.O || ctx.packageManager.canRequestPackageInstalls()

    fun openInstallPermissionSettings(ctx: Context) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val intent = Intent(
                Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:${ctx.packageName}"),
            ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            runCatching { ctx.startActivity(intent) }
        }
    }

    fun launchInstaller(ctx: Context, apkFile: File): Boolean = runCatching {
        val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", apkFile)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
        true
    }.getOrDefault(false)
}
