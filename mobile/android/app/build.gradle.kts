import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Release signing: put storeFile/storePassword/keyAlias/keyPassword in
// mobile/android/keystore.properties (git-ignored). To ship as an update to the
// existing Play listing, applicationId and the upload key must match it.
val keystoreProps = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

android {
    namespace = "com.wusla.hams"
    compileSdk = 36

    defaultConfig {
        // Matches the existing Play Store listing (Play App Signing; Google holds the app signing key).
        applicationId = "com.wusla.hams"
        minSdk = 26
        targetSdk = 36
        versionCode = 13
        versionName = "0.0.12"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        if (keystoreProps.isNotEmpty()) {
            create("release") {
                storeFile = rootProject.file(keystoreProps.getProperty("storeFile"))
                storePassword = keystoreProps.getProperty("storePassword")
                keyAlias = keystoreProps.getProperty("keyAlias")
                keyPassword = keystoreProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Never fall back to the debug key: without keystore.properties the release build
            // stays unsigned, which Play and the installer both refuse.
            signingConfig = signingConfigs.findByName("release")
        }
    }

    // A test copy that installs NEXT TO the Play version (own package, own data, own name):
    //   ./gradlew assembleSideload  ->  app/build/outputs/apk/sideload/app-sideload.apk
    // It is built like the release, signed with the debug key, and is never uploaded to Play.
    buildTypes.create("sideload") {
        initWith(buildTypes.getByName("release"))
        applicationIdSuffix = ".test"
        signingConfig = signingConfigs.getByName("debug")
        matchingFallbacks += listOf("release")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    packaging {
        jniLibs { useLegacyPackaging = false }
    }
    testOptions { unitTests.isReturnDefaultValues = true }
}

kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

// The engine (.so files + Kotlin bindings) is built from crates/hams-mobile.
// Build it automatically on a fresh checkout; run scripts/build-mobile-core.sh
// yourself after changing Rust code.
val buildMobileCore by tasks.registering(Exec::class) {
    val repo = rootProject.projectDir.resolve("../..")
    workingDir = repo
    commandLine("bash", "scripts/build-mobile-core.sh")
    onlyIf { !file("src/main/jniLibs/arm64-v8a/libhams_mobile.so").exists() }
}
tasks.named("preBuild") { dependsOn(buildMobileCore) }

dependencies {
    // "Sign in with Google" for the account.
    implementation("androidx.credentials:credentials:1.5.0")
    implementation("androidx.credentials:credentials-play-services-auth:1.5.0")
    implementation("com.google.android.libraries.identity.googleid:googleid:1.1.1")
    val composeBom = platform("androidx.compose:compose-bom:2026.06.01")
    implementation(composeBom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")

    implementation("androidx.core:core-ktx:1.18.0")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.10.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.10.0")
    implementation("androidx.savedstate:savedstate-ktx:1.4.0")
    // Google's own emoji panel (categories, skin tones, only what this phone can draw).
    implementation("androidx.emoji2:emoji2-emojipicker:1.6.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")
    // UniFFI's generated Kotlin talks to the .so through JNA.
    implementation("net.java.dev.jna:jna:5.17.0@aar")

    testImplementation("junit:junit:4.13.2")
    // The real org.json: the Android jar's copy only has stubs that return defaults.
    testImplementation("org.json:json:20240303")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}
