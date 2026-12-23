plugins {
    id("com.android.application")
}

android {
    namespace = "app.clipbook"
    compileSdk = 37
    // Same version used by cargo-ndk (lets Gradle strip the debug symbols from the .so)
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "app.clipbook"
        minSdk = 26          // Android 8.0
        targetSdk = 37
        versionCode = 18
        versionName = "1.0.0"
        ndk {
            // Phones (arm64) and emulator (x86_64)
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Signed with the local debug key. Set up your own keystore (outside git) to publish.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // The Rust library (libclipbook.so) is built by scripts/compilar_apk.sh into src/main/jniLibs.
    sourceSets["main"].jniLibs.directories.add("src/main/jniLibs")

    packaging {
        jniLibs.useLegacyPackaging = false
    }
}

dependencies {
    // Version required by the android-activity 0.6.1 crate
    implementation("androidx.games:games-activity:4.4.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.core:core:1.17.0")
}
