package org.celestina.magnetita.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The call state machine and the vCard the book writes. */
class PhoneTest {
    @Test
    fun ringingThenOffHookIsAnsweredRingingThenIdleIsMissedOffHookThenIdleIsEnded() {
        assertEquals(CallStateMachine.RINGING, CallStateMachine.transition(null, "RINGING"))
        assertEquals(CallStateMachine.ANSWERED, CallStateMachine.transition("RINGING", "OFFHOOK"))
        assertEquals(CallStateMachine.MISSED, CallStateMachine.transition("RINGING", "IDLE"))
        assertEquals(CallStateMachine.ENDED, CallStateMachine.transition("OFFHOOK", "IDLE"))
        assertNull("an outgoing call is not reported", CallStateMachine.transition("IDLE", "OFFHOOK"))
        assertNull(CallStateMachine.transition("IDLE", "IDLE"))
    }

    @Test
    fun theVcardCarriesTheNameAndTheNumbersOnly() {
        val card = PhoneBook.vcard("Ana, la de casa", listOf("+34 600 111 222", "912 345 678"))
        assertEquals("BEGIN:VCARD\r\nVERSION:4.0\r\nFN:Ana\\, la de casa\r\nTEL:+34600111222\r\nTEL:912345678\r\nEND:VCARD\r\n", card)
    }

    @Test
    fun thePhotoRidesAsBase64AndALargeOneIsDropped() {
        val card = PhoneBook.vcard("Ana", listOf("1"), byteArrayOf(1, 2, 3))
        assertTrue(card, card.contains("PHOTO:data:image/jpeg;base64,AQID\r\n"))
        val huge = PhoneBook.vcard("Ana", listOf("1"), ByteArray(PhoneBook.MAX_VCARD))
        assertEquals(PhoneBook.vcard("Ana", listOf("1")), huge)
    }

    @Test
    fun logRowsMapToWireKindsAndVoicemailIsSkipped() {
        assertEquals(0, CallRules.entry("1", null, 1, 5, 6)?.kind)
        assertEquals(1, CallRules.entry("1", null, 2, 5, 6)?.kind)
        assertEquals(2, CallRules.entry("1", null, 3, 5, 6)?.kind)
        assertEquals(3, CallRules.entry("1", null, 5, 5, 6)?.kind)
        assertEquals(3, CallRules.entry("1", null, 6, 5, 6)?.kind)
        assertNull(CallRules.entry("1", null, 4, 5, 6))
        assertEquals("", CallRules.entry("-2", null, 1, 5, 6, presentation = 2)!!.number)
        assertEquals("600", CallRules.entry("600", null, 1, 5, 6, presentation = 1)!!.number)
        val e = CallRules.entry(null, " ", 1, -3, 99_999_999_999)!!
        assertEquals("", e.number)
        assertNull(e.name)
        assertEquals(0L, e.startMs)
        assertEquals(Int.MAX_VALUE, e.durationS)
    }

    @Test
    fun longStringsAreClippedToTheWireBoundOnACharacterEdge() {
        val name = CallRules.entry("1", "é".repeat(100), 1, 1, 1)!!.name!!
        assertEquals(64, name.length)
        assertTrue(name.toByteArray().size <= 128)
        assertEquals(128, CallRules.clip("a".repeat(300)).length)
    }

    @Test
    fun dialRefusesBadNumbersAndMapsFailuresToReasons() {
        val placed = mutableListOf<String>()
        assertEquals(CallRules.INVALID, CallRules.dial("", true) { placed += it })
        assertEquals(CallRules.INVALID, CallRules.dial("12ab", true) { placed += it })
        assertEquals(CallRules.INVALID, CallRules.dial("1".repeat(129), true) { placed += it })
        assertEquals(CallRules.DENIED, CallRules.dial("123", false) { placed += it })
        assertTrue(placed.isEmpty())
        assertNull(CallRules.dial("+34 (600) 11-22.33", true) { placed += it })
        assertEquals(listOf("+34600112233"), placed)
        assertEquals(CallRules.DENIED, CallRules.dial("1", true) { throw SecurityException("no") })
        assertEquals(CallRules.REFUSED, CallRules.dial("1", true) { throw IllegalStateException("no telecom") })
    }
}
