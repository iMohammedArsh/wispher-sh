package com.wusla.hams.ui.screens

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.FilterInputStream

class ReadAtMostTest {
    private val bytes = ByteArray(200_000) { it.toByte() }

    /** Hands out a few bytes at a time, as a file from another app may. */
    private fun trickle() = object : FilterInputStream(ByteArrayInputStream(bytes)) {
        override fun read(b: ByteArray, off: Int, len: Int) = super.read(b, off, minOf(len, 7))
    }

    @Test
    fun readsAWholeFileThatArrivesInPieces() {
        assertArrayEquals(bytes, readAtMost(trickle(), 1_000_000))
    }

    @Test
    fun stopsAtTheLimit() {
        assertEquals(70_000, readAtMost(trickle(), 70_000).size)
    }
}
