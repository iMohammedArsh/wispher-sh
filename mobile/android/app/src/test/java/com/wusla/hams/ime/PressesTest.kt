package com.wusla.hams.ime

import org.junit.Assert.assertEquals
import org.junit.Test

class PressesTest {
    private val typed = StringBuilder()
    private val presses = Presses()

    @Test
    fun a_second_finger_types_the_first_key_so_the_order_holds() {
        val i = presses.down { typed.append('i') }
        val space = presses.down { typed.append(' ') }
        space.finish()
        i.finish()
        assertEquals("i ", typed.toString())
    }

    @Test
    fun a_space_held_to_talk_types_nothing_later() {
        val space = presses.down { typed.append(' ') }
        space.cancel()
        presses.flush()
        space.finish()
        assertEquals("", typed.toString())
    }
}
