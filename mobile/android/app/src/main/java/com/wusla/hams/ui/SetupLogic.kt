package com.wusla.hams.ui

/** Where the microphone prompt stands during setup. */
enum class MicAsk {
    /** Not refused yet. */
    Fresh,

    /** Refused once; Android will show the prompt again. */
    Retry,

    /** Refused for good ("Don't ask again", or twice): only the app's settings can turn it on. */
    Blocked,
}

/**
 * The state after the user refused the prompt. `showRationale` is
 * `shouldShowRequestPermissionRationale` read right after the refusal: true
 * means Android will still ask (the first refusal), false means it won't. It
 * must not be read before the first prompt, when it is also false.
 */
fun micAskAfterRefusal(showRationale: Boolean): MicAsk = if (showRationale) MicAsk.Retry else MicAsk.Blocked

enum class DownloadCheck {
    Ok,

    /** Metered network (mobile data or a hotspot): ask first. */
    MobileData,

    /** Not enough free space: refuse, and say how much is needed. */
    NoSpace,
}

/** Free space wanted on top of the file itself (the `.part` is renamed when done, not copied). */
private const val SPACE_MARGIN_MB = 100

/** Is it fine to start a `sizeMb` download now? Space comes first: no choice helps without it. */
fun downloadCheck(sizeMb: Int, freeBytes: Long, onMeteredNetwork: Boolean): DownloadCheck = when {
    freeBytes < (sizeMb + SPACE_MARGIN_MB) * 1_048_576L -> DownloadCheck.NoSpace
    onMeteredNetwork -> DownloadCheck.MobileData
    else -> DownloadCheck.Ok
}

/**
 * First run: should the speech pack start downloading right after the languages are saved,
 * so it is usually there by the time the keyboard steps are done? Only for speech on the
 * phone (not Hams cloud or a server), only when no pack is ready yet, and only when the
 * engine has named one. The download itself still asks first on mobile data.
 */
fun shouldPrefetchPack(speechEngine: String, speechReady: Boolean, model: String): Boolean =
    !speechReady && model.isNotBlank() && speechEngine != "cloud" && speechEngine != "remote"

/** What a tap on "Notifications allowed" does. */
enum class NotificationAsk {
    /** Android will show its prompt (never asked, or refused once). */
    Prompt,

    /** Refused for good: only the app's notification settings can turn it on. */
    Settings,
}

/**
 * `asked` is whether we showed the prompt before; `showRationale` is
 * `shouldShowRequestPermissionRationale` now. Asked before and no rationale means
 * "Don't allow" was chosen twice, so the prompt will not come back.
 */
fun notificationAsk(asked: Boolean, showRationale: Boolean): NotificationAsk =
    if (asked && !showRationale) NotificationAsk.Settings else NotificationAsk.Prompt
