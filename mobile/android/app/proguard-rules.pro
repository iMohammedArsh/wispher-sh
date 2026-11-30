# JNA and the UniFFI bindings are called reflectively from native code.
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { public *; }
-keep class com.wusla.hams.core.** { *; }
-dontwarn java.awt.**
-dontwarn com.sun.jna.**

# Credential Manager finds its Google Play provider by name.
-if class androidx.credentials.CredentialManager
-keep class androidx.credentials.playservices.** { *; }
