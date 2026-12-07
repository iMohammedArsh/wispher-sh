package com.wusla.hams.ui.theme

import android.content.Context
import android.content.SharedPreferences
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * The colour the user picked. It is a look, not a dictation setting, so it lives in
 * its own preferences file on this phone and never goes near the engine. The app
 * and the keyboard run in one process, so both see a change at once.
 */
object AppearanceStore {
    private val current = MutableStateFlow(Appearance())
    val state: StateFlow<Appearance> = current

    private var prefs: SharedPreferences? = null

    fun init(context: Context) {
        val p = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)
        prefs = p
        current.value = decode(p.getInt(HUE, NONE), p.getInt(VIVID, Appearance.DEFAULT_VIVID), p.getInt(VOICE, NONE), p.getString(MODE, null))
    }

    fun set(appearance: Appearance) {
        current.value = appearance
        prefs?.edit()
            ?.putInt(HUE, appearance.hue ?: NONE)
            ?.putInt(VIVID, appearance.vivid)
            ?.putInt(VOICE, appearance.voiceHue ?: NONE)
            ?.putString(MODE, appearance.mode.name)
            ?.apply()
    }

    /** What was stored, with anything out of range or unknown falling back to the default look. */
    internal fun decode(hue: Int, vivid: Int, voice: Int, mode: String?): Appearance = Appearance(
        hue = hue.takeIf { it in 0..359 },
        vivid = vivid.coerceIn(0, 100),
        voiceHue = voice.takeIf { it in 0..359 },
        mode = ColourMode.entries.firstOrNull { it.name == mode } ?: ColourMode.AUTO,
    )

    private const val FILE = "hams_appearance"
    private const val HUE = "hue"
    private const val VIVID = "vivid"
    private const val VOICE = "voice"
    private const val MODE = "mode"
    private const val NONE = -1
}
