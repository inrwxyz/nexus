package com.inex.nexuscompanion

import java.io.DataInputStream
import java.io.InputStream
import java.io.OutputStream
import java.math.BigInteger
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Cryptographic wire codec matching Rust `nexus_share.rs` (`NXSH` v1) byte-for-byte:
 * - Mutual token authentication via HMAC-SHA256
 * - Per-session forward secrecy via ECDH P-256 (`secp256r1`) + HKDF-SHA256
 * - Framed AES-256-GCM authenticated encryption with monotonic sequence AAD
 */
object ShareCrypto {
    val MAGIC = byteArrayOf('N'.code.toByte(), 'X'.code.toByte(), 'S'.code.toByte(), 'H'.code.toByte())
    const val PROTO_VER: Byte = 1
    const val DIR_PHONE_TO_PC: Byte = 1
    const val DIR_PC_TO_PHONE: Byte = 2

    const val PUB_KEY_LEN = 65
    const val SALT_LEN = 16
    const val MAC_LEN = 32
    const val CHUNK_SIZE = 512 * 1024
    const val MAX_FRAME_BYTES = 1024 * 1024 + 8192

    const val FRAME_MANIFEST: Byte = 0x01
    const val FRAME_FILE_START: Byte = 0x02
    const val FRAME_FILE_CHUNK: Byte = 0x03
    const val FRAME_FILE_END: Byte = 0x04
    const val FRAME_SESSION_END: Byte = 0x05
    const val FRAME_ACK: Byte = 0x06

    val PREFIX_C2S = byteArrayOf('C'.code.toByte(), '2'.code.toByte(), 'S'.code.toByte(), 1)
    val PREFIX_S2C = byteArrayOf('S'.code.toByte(), '2'.code.toByte(), 'C'.code.toByte(), 2)

    private val rng = SecureRandom()

    data class SessionKeys(
        val c2s: ByteArray,
        val s2c: ByteArray,
    )

    data class DecryptedFrame(
        val type: Byte,
        val payload: ByteArray,
    )

    fun generateEphemeralP256(): KeyPair {
        val gen = KeyPairGenerator.getInstance("EC")
        gen.initialize(ECGenParameterSpec("secp256r1"), rng)
        return gen.generateKeyPair()
    }

    fun randomSalt(): ByteArray = ByteArray(SALT_LEN).also { rng.nextBytes(it) }

    fun encodeUncompressedPub(pub: ECPublicKey): ByteArray {
        val out = ByteArray(PUB_KEY_LEN)
        out[0] = 0x04
        val x = toFixed32Unsigned(pub.w.affineX)
        val y = toFixed32Unsigned(pub.w.affineY)
        System.arraycopy(x, 0, out, 1, 32)
        System.arraycopy(y, 0, out, 33, 32)
        return out
    }

    fun decodeUncompressedPub(raw: ByteArray, templatePub: ECPublicKey): ECPublicKey {
        require(raw.size == PUB_KEY_LEN && raw[0] == 0x04.toByte()) { "Invalid P-256 uncompressed key" }
        val x = BigInteger(1, raw.copyOfRange(1, 33))
        val y = BigInteger(1, raw.copyOfRange(33, 65))
        val spec = ECPublicKeySpec(ECPoint(x, y), templatePub.params)
        return KeyFactory.getInstance("EC").generatePublic(spec) as ECPublicKey
    }

    fun computeEcdhSecret(priv: ECPrivateKey, peerPub: ECPublicKey): ByteArray {
        val ka = KeyAgreement.getInstance("ECDH")
        ka.init(priv)
        ka.doPhase(peerPub, true)
        val raw = ka.generateSecret()
        require(raw.size == 32) { "Unexpected ECDH secret size: ${raw.size}" }
        return raw
    }

    fun tokenSecretHash(authToken: String): ByteArray =
        MessageDigest.getInstance("SHA-256").digest(authToken.toByteArray(Charsets.UTF_8))

    fun hmacSha256(key: ByteArray, vararg parts: ByteArray): ByteArray {
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(key, "HmacSHA256"))
        for (p in parts) mac.update(p)
        return mac.doFinal()
    }

    fun clientProof(tokenHash: ByteArray, clientPub: ByteArray, clientSalt: ByteArray): ByteArray =
        hmacSha256(tokenHash, "NXSH1-CLIENT".toByteArray(Charsets.US_ASCII), clientPub, clientSalt)

    fun serverProof(
        tokenHash: ByteArray,
        clientPub: ByteArray,
        serverPub: ByteArray,
        clientSalt: ByteArray,
        serverSalt: ByteArray,
    ): ByteArray = hmacSha256(
        tokenHash,
        "NXSH1-SERVER".toByteArray(Charsets.US_ASCII),
        clientPub,
        serverPub,
        clientSalt,
        serverSalt,
    )

    fun deriveSessionKeys(
        sharedSecret: ByteArray,
        tokenHash: ByteArray,
        clientSalt: ByteArray,
        serverSalt: ByteArray,
    ): SessionKeys {
        val salt = tokenHash + clientSalt + serverSalt
        val prk = hmacSha256(salt, sharedSecret)
        val c2s = hkdfExpandBlock(prk, "nexus-share-c2s-v1".toByteArray(Charsets.US_ASCII))
        val s2c = hkdfExpandBlock(prk, "nexus-share-s2c-v1".toByteArray(Charsets.US_ASCII))
        return SessionKeys(c2s, s2c)
    }

    private fun hkdfExpandBlock(prk: ByteArray, info: ByteArray): ByteArray =
        hmacSha256(prk, info, byteArrayOf(0x01))

    fun buildNonce(prefix: ByteArray, seq: Long): ByteArray {
        val bb = ByteBuffer.allocate(12).order(ByteOrder.LITTLE_ENDIAN)
        bb.put(prefix, 0, 4)
        bb.putLong(seq)
        return bb.array()
    }

    fun buildAad(frameType: Byte, seq: Long): ByteArray {
        val bb = ByteBuffer.allocate(9).order(ByteOrder.LITTLE_ENDIAN)
        bb.put(frameType)
        bb.putLong(seq)
        return bb.array()
    }

    fun writeEncryptedFrame(
        out: OutputStream,
        key: ByteArray,
        prefix: ByteArray,
        seq: Long,
        frameType: Byte,
        plaintext: ByteArray,
        plaintextLen: Int = plaintext.size,
    ): Long {
        val codec = FrameSessionCodec(key, prefix)
        return codec.encryptAndWrite(out, seq, frameType, plaintext, plaintextLen)
    }

    fun readEncryptedFrame(
        input: InputStream,
        key: ByteArray,
        prefix: ByteArray,
        expectedSeq: Long,
    ): Pair<DecryptedFrame, Long> {
        val codec = FrameSessionCodec(key, prefix)
        return codec.readAndDecrypt(DataInputStream(input), expectedSeq)
    }

    /**
     * Stateful per-direction session cipher & reusable IO buffers so streaming 512 KB chunks
     * avoids per-chunk JCA lookups and large heap allocations.
     */
    class FrameSessionCodec(
        key: ByteArray,
        private val prefix: ByteArray,
    ) {
        private val secretKey = SecretKeySpec(key, "AES")
        private val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        private val nonce = ByteArray(12).apply { System.arraycopy(prefix, 0, this, 0, 4) }
        private val aad = ByteArray(9)
        private val txFrameBuf = ByteArray(5 + MAX_FRAME_BYTES)
        private val rxHdr = ByteArray(5)
        private val rxCipherBuf = ByteArray(MAX_FRAME_BYTES)
        private val rxPlainBuf = ByteArray(MAX_FRAME_BYTES)

        fun encryptAndWrite(
            out: OutputStream,
            seq: Long,
            frameType: Byte,
            plaintext: ByteArray,
            plaintextLen: Int = plaintext.size,
        ): Long {
            require(plaintextLen in 0..(MAX_FRAME_BYTES - 16)) {
                "Plaintext frame exceeds maximum size: $plaintextLen"
            }
            writeLongLe(nonce, 4, seq)
            aad[0] = frameType
            writeLongLe(aad, 1, seq)

            cipher.init(Cipher.ENCRYPT_MODE, secretKey, GCMParameterSpec(128, nonce))
            cipher.updateAAD(aad)
            val ctLen = cipher.doFinal(plaintext, 0, plaintextLen, txFrameBuf, 5)
            txFrameBuf[0] = frameType
            writeIntLe(txFrameBuf, 1, ctLen)
            out.write(txFrameBuf, 0, 5 + ctLen)
            return seq + 1L
        }

        fun readAndDecrypt(din: DataInputStream, expectedSeq: Long): Pair<DecryptedFrame, Long> {
            val (frameType, plainLen, nextSeq) = readAndDecryptInto(din, expectedSeq)
            return DecryptedFrame(frameType, rxPlainBuf.copyOf(plainLen)) to nextSeq
        }

        fun readAndDecryptInto(
            din: DataInputStream,
            expectedSeq: Long,
            onPlain: ((Byte, ByteArray, Int) -> Unit)? = null,
        ): Triple<Byte, Int, Long> {
            din.readFully(rxHdr)
            val frameType = rxHdr[0]
            val ctLen = readIntLe(rxHdr, 1)
            require(ctLen in 16..MAX_FRAME_BYTES) { "Invalid encrypted frame length: $ctLen" }
            din.readFully(rxCipherBuf, 0, ctLen)

            writeLongLe(nonce, 4, expectedSeq)
            aad[0] = frameType
            writeLongLe(aad, 1, expectedSeq)
            cipher.init(Cipher.DECRYPT_MODE, secretKey, GCMParameterSpec(128, nonce))
            cipher.updateAAD(aad)
            val plainLen = cipher.doFinal(rxCipherBuf, 0, ctLen, rxPlainBuf, 0)
            onPlain?.invoke(frameType, rxPlainBuf, plainLen)
            return Triple(frameType, plainLen, expectedSeq + 1L)
        }

        fun lastPlainBuffer(): ByteArray = rxPlainBuf

        private fun writeLongLe(dst: ByteArray, offset: Int, v: Long) {
            var x = v
            for (i in 0 until 8) {
                dst[offset + i] = (x and 0xFFL).toByte()
                x = x ushr 8
            }
        }

        private fun writeIntLe(dst: ByteArray, offset: Int, v: Int) {
            dst[offset] = (v and 0xFF).toByte()
            dst[offset + 1] = ((v ushr 8) and 0xFF).toByte()
            dst[offset + 2] = ((v ushr 16) and 0xFF).toByte()
            dst[offset + 3] = ((v ushr 24) and 0xFF).toByte()
        }

        private fun readIntLe(src: ByteArray, offset: Int): Int {
            return (src[offset].toInt() and 0xFF) or
                ((src[offset + 1].toInt() and 0xFF) shl 8) or
                ((src[offset + 2].toInt() and 0xFF) shl 16) or
                ((src[offset + 3].toInt() and 0xFF) shl 24)
        }
    }

    fun sanitizeFilename(raw: String): String {
        val leaf = raw.substringAfterLast('/').substringAfterLast('\\')
        val clean = buildString(leaf.length) {
            for (ch in leaf) {
                when {
                    ch in "<>:\"/\\|?*" -> append('_')
                    ch.code < 32 || ch.code == 127 -> append('_')
                    else -> append(ch)
                }
            }
        }.trim().trimEnd('.', ' ')
        return if (clean.isEmpty() || clean == "." || clean == "..") "nexus-file" else clean
    }

    private fun toFixed32Unsigned(v: BigInteger): ByteArray {
        val raw = v.toByteArray()
        val out = ByteArray(32)
        if (raw.size <= 32) {
            System.arraycopy(raw, 0, out, 32 - raw.size, raw.size)
        } else {
            // Strip leading sign zero byte from BigInteger two's complement representation.
            System.arraycopy(raw, raw.size - 32, out, 0, 32)
        }
        return out
    }
}
