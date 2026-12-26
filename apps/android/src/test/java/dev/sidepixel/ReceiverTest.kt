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
        Session(valid).close()
        for (bad in listOf(valid.dropLast(1), valid.replace("SP1", "SP2"),
            valid.replace("4000", "65536"), valid.replace("192", "500"))) {
            assertThrows(IllegalArgumentException::class.java) { Session(bad) }
        }
    }
}
