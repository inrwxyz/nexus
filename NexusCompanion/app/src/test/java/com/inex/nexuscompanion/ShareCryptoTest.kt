package com.inex.nexuscompanion

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.security.MessageDigest
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey

class ShareCryptoTest {

    @Test
    fun ecdhHkdfAndAeadFramesRoundtripAndRejectTamper() {
        val clientKp = ShareCrypto.generateEphemeralP256()
        val serverKp = ShareCrypto.generateEphemeralP256()
        val clientPubRaw = ShareCrypto.encodeUncompressedPub(clientKp.public as ECPublicKey)
        val serverPubRaw = ShareCrypto.encodeUncompressedPub(serverKp.public as ECPublicKey)
        assertEquals(65, clientPubRaw.size)
        assertEquals(0x04.toByte(), clientPubRaw[0])

        val decodedServerPub = ShareCrypto.decodeUncompressedPub(serverPubRaw, clientKp.public as ECPublicKey)
        val decodedClientPub = ShareCrypto.decodeUncompressedPub(clientPubRaw, serverKp.public as ECPublicKey)

        val secretA = ShareCrypto.computeEcdhSecret(clientKp.private as ECPrivateKey, decodedServerPub)
        val secretB = ShareCrypto.computeEcdhSecret(serverKp.private as ECPrivateKey, decodedClientPub)
        assertArrayEquals(secretA, secretB)

        val tokHash = ShareCrypto.tokenSecretHash("pairing-token-12345")
        val cSalt = ShareCrypto.randomSalt()
        val sSalt = ShareCrypto.randomSalt()

        val cMac = ShareCrypto.clientProof(tokHash, clientPubRaw, cSalt)
        val badMac = ShareCrypto.clientProof(ShareCrypto.tokenSecretHash("wrong-token"), clientPubRaw, cSalt)
        assertFalse(MessageDigest.isEqual(cMac, badMac))

        val keysA = ShareCrypto.deriveSessionKeys(secretA, tokHash, cSalt, sSalt)
        val keysB = ShareCrypto.deriveSessionKeys(secretB, tokHash, cSalt, sSalt)
        assertArrayEquals(keysA.c2s, keysB.c2s)
        assertArrayEquals(keysA.s2c, keysB.s2c)

        val payload = "encrypted video stream frame".toByteArray()
        val wireOut = ByteArrayOutputStream()
        val nextSeq = ShareCrypto.writeEncryptedFrame(
            wireOut,
            keysA.c2s,
            ShareCrypto.PREFIX_C2S,
            0L,
            ShareCrypto.FRAME_FILE_CHUNK,
            payload,
        )
        assertEquals(1L, nextSeq)

        val wireBytes = wireOut.toByteArray()
        val (decoded, rxNext) = ShareCrypto.readEncryptedFrame(
            ByteArrayInputStream(wireBytes),
            keysB.c2s,
            ShareCrypto.PREFIX_C2S,
            0L,
        )
        assertEquals(1L, rxNext)
        assertEquals(ShareCrypto.FRAME_FILE_CHUNK, decoded.type)
        assertArrayEquals(payload, decoded.payload)

        // Tamper ciphertext -> AEAD must reject.
        val tampered = wireBytes.clone()
        tampered[tampered.size - 1] = (tampered[tampered.size - 1].toInt() xor 0xFF).toByte()
        assertThrows(Exception::class.java) {
            ShareCrypto.readEncryptedFrame(ByteArrayInputStream(tampered), keysB.c2s, ShareCrypto.PREFIX_C2S, 0L)
        }

        // Wrong sequence number -> AAD/nonce mismatch must reject.
        assertThrows(Exception::class.java) {
            ShareCrypto.readEncryptedFrame(ByteArrayInputStream(wireBytes), keysB.c2s, ShareCrypto.PREFIX_C2S, 1L)
        }
    }

    @Test
    fun frameSessionCodecStreamsMultiChunk960KbRoundtrip() {
        val key = ByteArray(32) { (it * 7 + 3).toByte() }
        val total = ShareCrypto.CHUNK_SIZE * 2 + 12345
        val source = ByteArray(total) { i -> ((i * 31) and 0xFF).toByte() }

        val wireOut = ByteArrayOutputStream()
        val tx = ShareCrypto.FrameSessionCodec(key, ShareCrypto.PREFIX_C2S)
        var seq = 0L
        var offset = 0
        while (offset < total) {
            val len = minOf(ShareCrypto.CHUNK_SIZE, total - offset)
            val slice = source.copyOfRange(offset, offset + len)
            seq = tx.encryptAndWrite(wireOut, seq, ShareCrypto.FRAME_FILE_CHUNK, slice, len)
            offset += len
        }
        assertEquals(3L, seq)

        val din = java.io.DataInputStream(ByteArrayInputStream(wireOut.toByteArray()))
        val rx = ShareCrypto.FrameSessionCodec(key, ShareCrypto.PREFIX_C2S)
        val reconstructed = ByteArrayOutputStream(total)
        var rxSeq = 0L
        repeat(3) {
            val (ft, plainLen, nextSeq) = rx.readAndDecryptInto(din, rxSeq)
            assertEquals(ShareCrypto.FRAME_FILE_CHUNK, ft)
            reconstructed.write(rx.lastPlainBuffer(), 0, plainLen)
            rxSeq = nextSeq
        }
        assertArrayEquals(source, reconstructed.toByteArray())
    }

    @Test
    fun sanitizeFilenameStripsPathTraversalAndControls() {
        assertEquals("evil.exe", ShareCrypto.sanitizeFilename("../../secret/evil.exe"))
        assertEquals("photo.png", ShareCrypto.sanitizeFilename("dir\\sub\\photo.png"))
        assertEquals("nexus-file", ShareCrypto.sanitizeFilename(".."))
        assertEquals("a_b_c.mp4", ShareCrypto.sanitizeFilename("a:b?c.mp4"))
    }
}
