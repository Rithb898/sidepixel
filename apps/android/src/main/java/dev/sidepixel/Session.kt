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
    private val socket = Socket()

    val interactive = fields.first() == "SP2"

    init {
        require(fields.size == 5 && (interactive || fields[0] == "SP1"))
        val ip = fields[1].split('.')
        require(ip.size == 4 && ip.all { it.toIntOrNull() in 0..255 && it.length <= 3 })
        require(fields[2].toIntOrNull() in 1..65535)
        require(fields[3].matches(Regex("[0-9a-f]{64}")))
        require(fields[4].matches(Regex("[0-9a-f]{32}")))
    }

    private val pending = ArrayBlockingQueue<ByteArray>(128)
    @Volatile private var sender: Thread? = null

    fun send(packet: ByteArray) {
        // Never silently lose a release event or block the UI behind a stalled peer.
        if (sender != null && !pending.offer(packet)) close()
    }

    fun close() {
        sender?.interrupt()
        sender = null
        socket.close()
    }

    private fun startSender(output: DataOutputStream) {
        sender = thread(name = "sidepixel-controls", start = false) {
            try {
                while (!socket.isClosed) {
                    val packet = pending.take()
                    output.writeShort(packet.size)
                    output.write(packet)
                    output.flush()
                }
            } catch (_: InterruptedException) {
                // Session closed.
            } catch (_: IOException) {
                socket.close()
            }
        }.also { it.start() }
    }

    fun receive(onFrame: (ByteArray) -> Unit) {
        val pin = fields[3].chunked(2).map { it.toInt(16).toByte() }.toByteArray()
        val context = SSLContext.getInstance("TLS")
        context.init(null, arrayOf(PinnedCertificate(pin)), null)
        val port = fields[2].toInt()
        socket.connect(InetSocketAddress(fields[1], port), 6000)
        socket.soTimeout = 8000
        socket.tcpNoDelay = true
        (context.socketFactory.createSocket(socket, fields[1], port, true) as SSLSocket).use { tls ->
            tls.startHandshake()
            tls.outputStream.write(fields[4].toByteArray())
            tls.outputStream.flush()
            if (interactive) startSender(DataOutputStream(tls.outputStream.buffered()))
            val input = DataInputStream(tls.inputStream.buffered())
            while (!socket.isClosed) {
                val size = input.readInt()
                require(size in 1..4_194_304) { "Invalid video frame" }
                onFrame(ByteArray(size).also { input.readFully(it) })
            }
        }
    }
}
