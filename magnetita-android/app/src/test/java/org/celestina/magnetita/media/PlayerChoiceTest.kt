package org.celestina.magnetita.media

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Which of several phone players the desktop's card follows. */
class PlayerChoiceTest {
    private fun choose(players: List<String>, playing: Set<String>, previous: String?) =
        PlayerChoice.choose(players, previous) { it in playing }

    @Test
    fun aPlayingPlayerBeatsAPausedOneListedFirst() {
        assertEquals("video", choose(listOf("music", "video"), setOf("video"), null))
        assertEquals("video", choose(listOf("music", "video"), setOf("video"), "music"))
    }

    @Test
    fun theShownPlayerStaysWhileItPlays() {
        assertEquals("video", choose(listOf("music", "video"), setOf("music", "video"), "video"))
    }

    @Test
    fun pausingTheShownPlayerDoesNotJumpToAnotherPausedOne() {
        assertEquals("video", choose(listOf("music", "video"), emptySet(), "video"))
    }

    @Test
    fun withoutAShownPlayerTheFirstListedOne() {
        assertEquals("music", choose(listOf("music", "video"), emptySet(), null))
        assertEquals("music", choose(listOf("music"), emptySet(), "gone"))
        assertNull(choose(emptyList(), emptySet(), "gone"))
    }
}
