package com.inex.nexuscompanion

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AppUpdaterTest {
    @Test
    fun semverComparisonHandlesVPrefix() {
        assertTrue(AppUpdater.isNewer("v2.2.0", "2.0.8"))
        assertTrue(AppUpdater.isNewer("2.1.0", "2.0.8"))
        assertFalse(AppUpdater.isNewer("2.0.8", "v2.0.8"))
        assertFalse(AppUpdater.isNewer("1.9.9", "2.0.8"))
    }

    @Test
    fun allowsOnlyTrustedHttpsGithubHosts() {
        assertTrue(AppUpdater.isAllowedDownloadUrl("https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLinkCompanion.apk"))
        assertTrue(AppUpdater.isAllowedDownloadUrl("https://objects.githubusercontent.com/pkg/app.apk"))
        assertTrue(AppUpdater.isAllowedDownloadUrl("https://release-assets.githubusercontent.com/pkg/app.apk"))
        assertFalse(AppUpdater.isAllowedDownloadUrl("http://github.com/pkg/app.apk"))
        assertFalse(AppUpdater.isAllowedDownloadUrl("https://evil.example.com/app.apk"))
    }

    @Test
    fun extractsSha256AndSanitizesApkName() {
        val hex = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        assertEquals(hex, AppUpdater.extractSha256Hex("sha256:$hex"))
        assertNull(AppUpdater.extractSha256Hex("md5:1234"))
        assertEquals("InexLinkCompanion.apk", AppUpdater.sanitizeApkName("InexLink/Companion.apk", "2.2.0"))
        assertEquals("InexLinkCompanion-2.2.0.apk", AppUpdater.sanitizeApkName("bad", "2.2.0"))
    }

    @Test
    fun selectsPreferredInexLinkApkAsset() {
        val assets = listOf(
            ApkAsset("InexLink-2.2.0-Setup.exe", "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLink-2.2.0-Setup.exe", null, 10),
            ApkAsset("other.apk", "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/other.apk", null, 20),
            ApkAsset("InexLinkCompanion.apk", "https://github.com/inrwxyz/inex-link/releases/download/v2.2.0/InexLinkCompanion.apk", null, 30),
        )
        assertEquals("InexLinkCompanion.apk", AppUpdater.selectApkAsset(assets)?.name)
    }
}
