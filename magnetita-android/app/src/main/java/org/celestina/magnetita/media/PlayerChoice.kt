package org.celestina.magnetita.media

/** Which active media session the desktop sees. Pure, so the JVM tests pin it. */
object PlayerChoice {
    /**
     * Android's list order does not say which player sounds. A playing one
     * wins, the shown one first among them; with all paused the shown one
     * stays, so pausing it does not move the card to another player.
     */
    fun <T> choose(players: List<T>, previous: T?, isPlaying: (T) -> Boolean): T? {
        val shown = players.firstOrNull { it == previous }
        return shown?.takeIf(isPlaying)
            ?: players.firstOrNull(isPlaying)
            ?: shown
            ?: players.firstOrNull()
    }
}
