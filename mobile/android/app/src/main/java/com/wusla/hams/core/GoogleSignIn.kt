package com.wusla.hams.core

import android.content.Context
import android.util.Base64
import androidx.credentials.CredentialManager
import androidx.credentials.CustomCredential
import androidx.credentials.GetCredentialRequest
import com.google.android.libraries.identity.googleid.GetSignInWithGoogleOption
import com.google.android.libraries.identity.googleid.GoogleIdTokenCredential
import java.security.SecureRandom

/** What the account server needs: Google's ID token and the nonce it was asked with. */
data class GoogleToken(val idToken: String, val nonce: String)

/** Android's own "Sign in with Google" sheet. [activity] must be an Activity context. */
suspend fun askGoogle(activity: Context, clientId: String): GoogleToken {
    val random = ByteArray(24).also { SecureRandom().nextBytes(it) }
    val nonce = Base64.encodeToString(random, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    val option = GetSignInWithGoogleOption.Builder(clientId).setNonce(nonce).build()
    val response = CredentialManager.create(activity)
        .getCredential(activity, GetCredentialRequest.Builder().addCredentialOption(option).build())
    val credential = response.credential
    check(credential is CustomCredential && credential.type == GoogleIdTokenCredential.TYPE_GOOGLE_ID_TOKEN_CREDENTIAL) {
        "Google sign-in didn't work. Try again."
    }
    return GoogleToken(GoogleIdTokenCredential.createFrom(credential.data).idToken, nonce)
}
