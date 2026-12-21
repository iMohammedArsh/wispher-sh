package com.wusla.hams.ui.components

import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalView

/** True when the person turned system animations off: things then change without moving. */
@Composable
fun rememberReducedMotion(): Boolean {
    val resolver = LocalView.current.context.contentResolver
    return remember { Settings.Global.getFloat(resolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}
