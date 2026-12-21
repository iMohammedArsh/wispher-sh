package com.wusla.hams.ui.screens

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.credentials.exceptions.GetCredentialCancellationException
import com.wusla.hams.core.HamsEngine
import com.wusla.hams.core.askGoogle
import com.wusla.hams.core.io
import com.wusla.hams.ui.components.Field
import com.wusla.hams.ui.components.LinkButton
import com.wusla.hams.ui.components.Drawings
import com.wusla.hams.ui.components.Mark
import com.wusla.hams.ui.components.Sketch
import com.wusla.hams.ui.components.Muted
import com.wusla.hams.ui.components.PrimaryButton
import com.wusla.hams.ui.components.QuietButton
import com.wusla.hams.ui.components.ScreenTitle
import com.wusla.hams.ui.components.SwitchRow
import com.wusla.hams.ui.showKeyboardPicker
import com.wusla.hams.ui.theme.HamsType
import com.wusla.hams.ui.theme.Tokens
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private const val RESEND_AFTER = 60

private fun isCurrentKeyboard(context: Context): Boolean =
    Settings.Secure.getString(context.contentResolver, Settings.Secure.DEFAULT_INPUT_METHOD)
        ?.startsWith("${context.packageName}/") == true

/** Shown instead of the app until someone signs in. An email code, or Google. */
@Composable
fun SignInScreen() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val c = Tokens.colors
    var codeStep by rememberSaveable { mutableStateOf(false) }
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var news by rememberSaveable { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var wait by rememberSaveable { mutableIntStateOf(0) }
    var googleClient by remember { mutableStateOf("") }
    var hamsIsTheKeyboard by remember { mutableStateOf(isCurrentKeyboard(context)) }

    // The system's keyboard picker doesn't pause the activity, so watch the setting itself.
    DisposableEffect(context) {
        val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) {
                hamsIsTheKeyboard = isCurrentKeyboard(context)
            }
        }
        context.contentResolver.registerContentObserver(Settings.Secure.getUriFor(Settings.Secure.DEFAULT_INPUT_METHOD), false, observer)
        onDispose { context.contentResolver.unregisterContentObserver(observer) }
    }

    LaunchedEffect(Unit) { io { googleClientId() }.onSuccess { googleClient = it } }
    LaunchedEffect(wait) {
        if (wait > 0) {
            delay(1_000)
            wait -= 1
        }
    }

    fun attempt(action: suspend () -> Result<Unit>) {
        if (busy) return
        busy = true
        error = null
        scope.launch {
            action().onFailure { error = it.message }
            busy = false
        }
    }

    // One engine call, so the news choice is still saved after the screen has moved on.
    fun HamsEngine.saveNews() {
        if (news) runCatching { accountSetNews(true) }
    }

    fun sendCode() = attempt {
        io { accountEmailStart(email) }.onSuccess {
            codeStep = true
            code = ""
            wait = RESEND_AFTER
        }
    }

    fun verify() = attempt {
        io {
            accountEmailVerify(email, code)
            saveNews()
        }
    }

    fun google() = attempt {
        try {
            val token = askGoogle(context, googleClient)
            io {
                accountGoogle(token.idToken, token.nonce)
                saveNews()
            }
        } catch (_: GetCredentialCancellationException) {
            Result.success(Unit)
        } catch (e: Exception) {
            Result.failure(Exception("Google sign-in didn't work. Use an email code."))
        }
    }

    Column(
        Modifier
            .fillMaxSize()
            .windowInsetsPadding(WindowInsets.safeDrawing)
            .imePadding()
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
    ) {
        Sketch(Drawings.envelope, Modifier.fillMaxWidth().height(170.dp))
        Spacer(Modifier.height(8.dp))
        Mark(size = 36)
        Spacer(Modifier.height(12.dp))
        if (!codeStep) {
            ScreenTitle("Sign in to Hams", "New here? Signing in creates your account.")
            Field(email, { email = it }, "Email", keyboard = KeyboardType.Email, placeholder = "you@example.com")
            Spacer(Modifier.height(12.dp))
            PrimaryButton("Email me a code", { sendCode() }, Modifier.fillMaxWidth(), enabled = !busy && email.isNotBlank())
            if (googleClient.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                QuietButton("Continue with Google", { google() }, Modifier.fillMaxWidth(), enabled = !busy)
            }
            Spacer(Modifier.height(8.dp))
            SwitchRow("Email me about new features", null, news, { news = it })
        } else {
            ScreenTitle("Enter your code", "We emailed 6 digits to ${email.trim()}. It can take a minute; check spam too.")
            Field(
                code,
                { typed ->
                    code = typed.filter(Char::isDigit).take(6)
                    if (code.length == 6) verify()
                },
                "Code",
                keyboard = KeyboardType.Number,
            )
            Spacer(Modifier.height(12.dp))
            PrimaryButton("Sign in", { verify() }, Modifier.fillMaxWidth(), enabled = !busy && code.length == 6)
            Spacer(Modifier.height(12.dp))
            LinkButton("Use another email", { codeStep = false; error = null })
            LinkButton(if (wait > 0) "Send again in ${wait}s" else "Send again", { if (wait == 0) sendCode() })
        }
        error?.let {
            Spacer(Modifier.height(12.dp))
            Text(it, style = HamsType.body, color = c.negative)
        }
        // Hams has no letter keys: someone already using it needs another keyboard to type this.
        if (hamsIsTheKeyboard) {
            Spacer(Modifier.height(12.dp))
            QuietButton("Switch keyboard to type", { showKeyboardPicker(context) }, Modifier.fillMaxWidth())
        }
        Spacer(Modifier.height(24.dp))
        Muted("Your voice and what you dictate are never sent to your account. It holds your email and your signed-in devices. Once signed in, dictation works offline.")
    }
}
