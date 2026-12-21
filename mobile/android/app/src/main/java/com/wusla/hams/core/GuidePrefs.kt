package com.wusla.hams.core

import android.content.Context

/**
 * What the "Learn Hams" guide remembers on this phone: whether a hands-free recording was
 * seen, and whether the person hid the guide. Plain flags in the app's own setup file;
 * nothing is sent anywhere.
 */
object GuidePrefs {
    private const val FILE = "hams_setup"
    private const val HANDS_FREE = "guide_hands_free"
    private const val HIDDEN = "guide_hidden"
    private const val STYLE_OFFER_HIDDEN = "style_offer_hidden"
    private const val STYLE_INTRO_SEEN = "style_intro_seen"
    private const val STYLE_READY_SEEN = "style_ready_seen"
    /** Raised when the app changes enough that everyone should be walked round it again. */
    private const val TOUR = 1
    private const val TOUR_SEEN = "tour_seen"
    private const val NEW_HERE = "tour_new_here"

    private fun prefs(context: Context) = context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    fun handsFreeSeen(context: Context): Boolean = prefs(context).getBoolean(HANDS_FREE, false)

    fun markHandsFreeSeen(context: Context) {
        val p = prefs(context)
        if (!p.getBoolean(HANDS_FREE, false)) p.edit().putBoolean(HANDS_FREE, true).apply()
    }

    fun hidden(context: Context): Boolean = prefs(context).getBoolean(HIDDEN, false)

    fun setHidden(context: Context, hidden: Boolean) {
        prefs(context).edit().putBoolean(HIDDEN, hidden).apply()
    }

    /** The person closed the "Your style is ready" card on Home. */
    fun styleOfferHidden(context: Context): Boolean = prefs(context).getBoolean(STYLE_OFFER_HIDDEN, false)

    fun hideStyleOffer(context: Context) {
        prefs(context).edit().putBoolean(STYLE_OFFER_HIDDEN, true).apply()
    }

    /** The "Hams can learn how you write" pop-up was shown once. */
    fun styleIntroSeen(context: Context): Boolean = prefs(context).getBoolean(STYLE_INTRO_SEEN, false)

    fun markStyleIntroSeen(context: Context) {
        prefs(context).edit().putBoolean(STYLE_INTRO_SEEN, true).apply()
    }

    /** The "Your style is ready" pop-up was shown once (the card on Home stays). */
    fun styleReadySeen(context: Context): Boolean = prefs(context).getBoolean(STYLE_READY_SEEN, false)

    fun markStyleReadySeen(context: Context) {
        prefs(context).edit().putBoolean(STYLE_READY_SEEN, true).apply()
    }

    /** The walk round the app (GuideScreen) has been finished or skipped on this phone. */
    fun tourSeen(context: Context): Boolean = prefs(context).getInt(TOUR_SEEN, 0) >= TOUR

    fun markTourSeen(context: Context) {
        prefs(context).edit().putInt(TOUR_SEEN, TOUR).apply()
    }

    /** True for someone who has just done setup: they get "you're set", not "new look". */
    fun newHere(context: Context): Boolean = prefs(context).getBoolean(NEW_HERE, false)

    fun markNewHere(context: Context) {
        prefs(context).edit().putBoolean(NEW_HERE, true).apply()
    }
}
