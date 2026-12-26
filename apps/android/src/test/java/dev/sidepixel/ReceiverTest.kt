package dev.sidepixel

import org.junit.Assert.*
import org.junit.Test
import java.nio.ByteBuffer

class ReceiverTest {
    @Test fun readsMixedStartCodesAndExcludesSlices() {
        val config = parameters(byteArrayOf(
            0, 0, 0, 1, 9, 16,
            0, 0, 1, 103, 100, 40,
            0, 0, 0, 1, 104, 12,
            0, 0, 1, 101, 23
        ))
        assertEquals(setOf(7, 8), config.keys)
        assertEquals(ByteBuffer.wrap(byteArrayOf(0, 0, 0, 1, 103, 100, 40)), config[7])
        assertEquals(ByteBuffer.wrap(byteArrayOf(0, 0, 0, 1, 104, 12)), config[8])
    }

    @Test fun validatesPairingBeforeConnecting() {
        val valid = "SP1 192.168.1.2 4000 " + "a".repeat(64) + " " + "b".repeat(32)
        Session(valid).also { assertFalse(it.interactive) }.close()
        Session(valid.replace("SP1", "SP2")).also { assertTrue(it.interactive) }.close()
        for (bad in listOf(valid.dropLast(1), valid.replace("SP1", "SP5"),
            valid.replace("4000", "65536"), valid.replace("192", "500"))) {
            assertThrows(IllegalArgumentException::class.java) { Session(bad) }
        }
    }

    @Test fun distinguishesSessionCapabilities() {
        for (version in 1..4) {
            val code = "SP$version 192.168.1.2 4000 " + "a".repeat(64) + " " + "b".repeat(32)
            val session = Session(code)
            assertEquals(version >= 3, session.resumable)
            assertEquals(version % 2 == 0, session.interactive)
            session.close()
            assertTrue(session.closed)
        }
    }

    @Test fun mapsTouchToUnsignedWireCoordinates() {
        assertArrayEquals(byteArrayOf(1, -128, 0, -1, -1), Packet.point(0.5f, 1f))
        assertArrayEquals(byteArrayOf(2, -1, -2, 0, 3), Packet.move(-2, 3))
    }

    @Test fun encodesKeyboardAsUtf8() {
        assertArrayEquals(byteArrayOf(7, -61, -87), Packet.text("é"))
        assertArrayEquals(byteArrayOf(8, 1), Packet.key(1))
    }
}
