package io.github.kvth.hiroi.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ProfilesTest {
    private val profiles = Profiles(MemoryStore())

    @Test
    fun theSettingsFromBeforeProfilesAreTheFirstOnes() {
        assertEquals(listOf(Profile(0, "Default")), profiles.list())
        assertEquals(0, profiles.default)
        assertEquals(0, profiles.edited)
        // Profile 0's files have their own names, so the settings before profiles are its.
        assertEquals("anki", Profiles.file("anki", 0))
        assertEquals("anki.profile3", Profiles.file("anki", 3))
    }

    @Test
    fun appsChooseTheirProfile() {
        val games = profiles.add("Games")
        val reading = profiles.add("Reading")
        profiles.setApps(games.id, setOf("com.game", "com.browser"))
        profiles.setApps(reading.id, setOf("com.browser", "com.books"))
        assertEquals(games.id, profiles.forApp("com.game"))
        // An app is in one profile at most: the one it was listed in last
        assertEquals(reading.id, profiles.forApp("com.browser"))
        assertEquals(setOf("com.game"), profiles.get(games.id)!!.apps)
        // Other apps use the default one
        assertEquals(0, profiles.forApp("com.other"))
        assertEquals(0, profiles.forApp(null))
        profiles.default = reading.id
        assertEquals(reading.id, profiles.forApp("com.other"))
    }

    @Test
    fun namesAreUnique() {
        assertEquals("Default 2", profiles.add("Default").name)
        val games = profiles.add(" Games ")
        assertEquals("Games", games.name)
        profiles.rename(games.id, "Default")
        assertEquals("Default 3", profiles.get(games.id)!!.name)
        profiles.rename(games.id, "  ")
        assertEquals("Default 3", profiles.get(games.id)!!.name)
    }

    @Test
    fun removingOne() {
        val games = profiles.add("Games")
        profiles.default = games.id
        profiles.edited = games.id
        assertTrue(profiles.remove(games.id))
        assertEquals(0, profiles.default)
        assertEquals(0, profiles.edited)
        // The last one stays
        assertFalse(profiles.remove(0))
        // Ids aren't given out again: a new profile's settings files start empty
        assertTrue(profiles.add("Games").id > games.id)
    }

    @Test
    fun theFirstCanGoToo() {
        val games = profiles.add("Games")
        assertTrue(profiles.remove(0))
        assertEquals(listOf(games), profiles.list())
        assertEquals(games.id, profiles.default)
    }

    @Test
    fun theProfileInUse() {
        assertEquals(0, ActiveProfile.current { 0 })
        val settings = ActiveProfile.use(1)
        val overlay = ActiveProfile.use(2)
        assertEquals(2, ActiveProfile.current { 0 })
        // The settings pages are in front again
        settings.resume()
        assertEquals(1, ActiveProfile.current { 0 })
        overlay.release()
        assertEquals(1, ActiveProfile.current { 0 })
        // Hidden, then shown again
        settings.release()
        assertEquals(5, ActiveProfile.current { 5 })
        settings.resume()
        assertEquals(1, ActiveProfile.current { 0 })
        settings.release()
    }
}
