package dev.sidepixel

import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.IOException
import java.util.concurrent.ArrayBlockingQueue
import kotlin.concurrent.thread
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

/** The QR code supplies the entire trust anchor for this one connection. */
private class PinnedCertificate(private val pin: ByteArray) : X509TrustManager {
    override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
    override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) {
        throw CertificateException("Client certificates are unsupported")
    }

    override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
        val leaf = chain.firstOrNull() ?: throw CertificateException("Missing server certificate")
        val digest = MessageDigest.getInstance("SHA-256").digest(leaf.encoded)
        if (!MessageDigest.isEqual(pin, digest)) throw CertificateException("Desktop identity changed")
    }
}

internal class Session(code: String) {
    private val fields = code.split(' ')
    val interactive = fields.first() in setOf("SP2", "SP4")
    val resumable = fields.first() in setOf("SP3", "SP4")

    init {
        require(fields.size == 5 && (interactive || resumable || fields.first() == "SP1"))
        val ip = fields[1].split('.')
        require(ip.size == 4 && ip.all { it.toIntOrNull() in 0..255 && it.length <= 3 })
        require(fields[2].toIntOrNull() in 1..65535)
        require(fields[3].matches(Regex("[0-9a-f]{64}")))
        require(fields[4].matches(Regex("[0-9a-f]{32}")))
    }

    private val resumeKey = ByteArray(32).also { java.security.SecureRandom().nextBytes(it) }
    private var paired = false
    @Volatile private var socket: Socket? = null
    @Volatile private var pending: ArrayBlockingQueue<ByteArray>? = null
    @Volatile var closed = false
        private set

    fun send(packet: ByteArray) {
        val queue = pending ?: return
        if (!closed && interactive && !queue.offer(packet)) socket?.close()
    }

    fun close() {
        if (closed) return
        closed = true
        val active = socket ?: return
        val queue = pending
        if (!resumable || queue == null) {
            active.close()
            return
        }
        queue.clear()
        queue.offer(ByteArray(0))
        // Give the sender time to deliver the explicit end message, even on Back.
        thread(name = "sidepixel-close") {
            Thread.sleep(350)
            active.close()
        }
    }

    private fun startSender(active: Socket, queue: ArrayBlockingQueue<ByteArray>, output: DataOutputStream) =
        thread(name = "sidepixel-controls") {
            try {
                while (!active.isClosed) {
                    val packet = queue.take()
                    output.writeShort(packet.size)
                    output.write(packet)
                    output.flush()
                    if (packet.isEmpty()) return@thread
                }
            } catch (_: InterruptedException) {
                // The next connection gets a fresh queue, never stale gestures.
            } catch (_: IOException) {
                active.close()
            }
        }

    fun receive(onFrame: (ByteArray) -> Unit) {
        val pin = fields[3].chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        val context = SSLContext.getInstance("TLS")
        context.init(null, arrayOf(PinnedCertificate(pin)), null)
        val port = fields[2].toInt()
        Socket().use { active ->
            socket = active
            if (closed) return
            active.connect(InetSocketAddress(fields[1], port), 2500)
            active.soTimeout = 4000
            active.tcpNoDelay = true
            (context.socketFactory.createSocket(active, fields[1], port, true) as SSLSocket).use { tls ->
                tls.startHandshake()
                val output = DataOutputStream(tls.outputStream.buffered())
                output.write(if (paired) resumeKey else fields[4].toByteArray())
                if (!paired && resumable) output.write(resumeKey)
                output.flush()
                paired = resumable
                val queue = ArrayBlockingQueue<ByteArray>(128)
                val sender = startSender(active, queue, output)
                try {
                    val input = DataInputStream(tls.inputStream.buffered())
                    // Keep reading until the server sees the end packet or the
                    // close timer expires. Dropping unread video can reset TCP.
                    while (!active.isClosed) {
                        val size = input.readInt()
                        require(size in 1..4_194_304) { "Invalid video frame" }
                        val frame = ByteArray(size).also { input.readFully(it) }
                        if (closed) continue
                        pending = queue
                        onFrame(frame)
                    }
                } finally {
                    pending = null
                    if (closed) sender.join(150)
                    sender.interrupt()
                }
            }
        }
    }
}
