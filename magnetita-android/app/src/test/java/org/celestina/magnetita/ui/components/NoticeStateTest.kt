// The in-app notice: a second one replaces the first, and only the showing one clears itself.
package org.celestina.magnetita.ui.components

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class NoticeStateTest {
    @Test
    fun aSecondNoticeReplacesTheFirst() {
        val state = NoticeState()
        state.show("uno")
        val first = state.current!!
        state.show("dos")
        assertEquals("dos", state.current?.text)
        state.clear(first)
        assertEquals("dos", state.current?.text)
    }

    @Test
    fun theSameTextShownAgainIsANewNotice() {
        val state = NoticeState()
        state.show("hecho")
        val first = state.current!!
        state.show("hecho")
        assertEquals(false, first == state.current)
        state.clear(state.current!!)
        assertNull(state.current)
    }
}
