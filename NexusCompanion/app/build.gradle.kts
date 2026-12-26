import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val ksPropsFile = rootProject.file("keystore.properties")
val ksProps = Properties().apply {
    if (ksPropsFile.exists()) {
        ksPropsFile.inputStream().use { load(it) }
    }
}
val ksPath = System.getenv("NEXUS_ANDROID_KEYSTORE_PATH") ?: ksProps.getProperty("storeFile")
val ksPass = System.getenv("NEXUS_ANDROID_KEYSTORE_PASSWORD") ?: ksProps.getProperty("storePassword")
val ksAlias = System.getenv("NEXUS_ANDROID_KEY_ALIAS") ?: ksProps.getProperty("keyAlias")
val ksKeyPass = System.getenv("NEXUS_ANDROID_KEY_PASSWORD") ?: ksProps.getProperty("keyPassword")
val releaseKeystoreFile = ksPath?.takeIf { it.isNotBlank() }?.let { rootProject.file(it) }
val hasReleaseKeystore =
    releaseKeystoreFile?.exists() == true &&
    !ksPass.isNullOrBlank() &&
    !ksAlias.isNullOrBlank() &&
    !ksKeyPass.isNullOrBlank()

android {
    namespace = "com.inex.nexuscompanion"
    compileSdk = 34

    defaultConfig {
        applicationId = "com.inex.inexlink"
        minSdk = 26
        targetSdk = 34
        versionCode = 13
        versionName = "2.2.0"
    }
    signingConfigs {
        create("release") {
            if (hasReleaseKeystore) {
                storeFile = releaseKeystoreFile
                storePassword = ksPass
                keyAlias = ksAlias
                keyPassword = ksKeyPass
            }
            enableV1Signing = true
            enableV2Signing = true
            enableV3Signing = true
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = false
            val wantsRelease = gradle.startParameter.taskNames.any {
                it.contains("Release", ignoreCase = true)
            }
            if ((wantsRelease || System.getenv("NEXUS_REQUIRE_RELEASE_SIGNING") == "true") && !hasReleaseKeystore) {
                throw GradleException(
                    "Missing Android release keystore credentials; refusing to silently debug-sign a release APK."
                )
            }
            signingConfig = if (hasReleaseKeystore) signingConfigs.getByName("release") else null
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { compose = true }
    lint {
        abortOnError = true
        checkReleaseBuilds = true
        disable += setOf("LockedOrientationActivity", "DiscouragedApi")
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2024.09.03"))
    implementation("androidx.activity:activity-compose:1.9.2")
    implementation("androidx.fragment:fragment:1.3.6")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")
    testImplementation("junit:junit:4.13.2")
}
