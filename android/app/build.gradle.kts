import java.time.LocalDate
import java.time.format.DateTimeFormatter

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.diffplug.spotless")
}

spotless {
    kotlin {
        target("src/**/*.kt")
        targetExclude("**/build/**", "**/generated/**")
        ktlint("1.5.0")
    }
    kotlinGradle {
        target("*.gradle.kts")
        ktlint("1.5.0")
    }
}

val buildDate: String = LocalDate.now().format(DateTimeFormatter.ofPattern("yyyyMMdd"))

android {
    namespace = "com.siansiansu.taigikeyboard"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.siansiansu.taigikeyboard"
        // Android 9+, so Android 9 users can still install from Play. Was 30
        // from 2026-08-17 (#532) to 2026-09-19, lowered back after an Android 9
        // user could no longer install. User-data SQL is the engine's bundled
        // SQLite, not the OS one (docs/contributing/android-guidelines.md §8a).
        minSdk = 28
        targetSdk = 36
        // Both written by `make version-mobile x.y.z` (tools/release_notes.py).
        // versionCode is a literal (epoch minutes at the stamp), so the Play
        // bundle and the GitHub APK of one commit carry the same code. Play
        // refuses a code it has seen: run the command again for a new one.
        versionCode = 29968698
        versionName = "3.11.0"

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            debugSymbolLevel = "FULL"
            // v3.5.7 — Rust shared-core ships arm64-v8a + armeabi-v7a;
            // recovers 3,806 32-bit ARM devices flagged by Play Console
            // after the D9.2 arm64-only cut. Play 64-bit policy met.
            abiFilters += listOf("arm64-v8a", "armeabi-v7a")
        }
    }

    buildFeatures {
        viewBinding = true
        buildConfig = true
        compose = true
    }

    // The in-app display-language picker is independent of the device locale. Keep every native
    // language resource in the base APK so English/Japanese remain available offline instead of
    // falling back to the default Hanji resources when Google Play omits their language splits.
    // ABI and density splitting retain their App Bundle defaults.
    bundle {
        language {
            enableSplit = false
        }
    }

    // Bundle the shared emoji set straight from the in-repo emoji/ data pipeline.
    // $rootDir = android/ ; the data lives at the repo root → ../emoji/dist/emoji.json
    // lands at the assets root. Single source of truth, no copied file to drift.
    sourceSets["main"].assets.srcDir(file("$rootDir/../emoji/dist"))

    // The typefaces, from the repo-root directory the other three platforms
    // package out of too. Their names are Android resource names precisely so
    // this needs no build-time copy or rename; `assets/fonts/font/` merges with this
    // module's own res/font/, which keeps `jf_openhuninn.xml` — a font-family
    // declaration, not a typeface — in the module.
    sourceSets["main"].res.srcDir(file("$rootDir/../assets/fonts"))

    // The four dictionary artifacts, from the repo-root directory the other
    // three platforms package out of too. `srcDir` appends, so this module's
    // own assets/ (english_freq.txt, ime/, the two i18n symlinks) is untouched,
    // and an asset key is relative to its source dir — `dictionary.fst` lands at
    // the assets root, exactly where TaigiKeyboardApplication opens it.
    sourceSets["main"].assets.srcDir(file("$rootDir/../assets/dictionaries"))

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            // Full native symbols so Google Play can symbolicate release crashes
            ndk {
                debugSymbolLevel = "FULL"
            }
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    testOptions {
        unitTests.isReturnDefaultValues = true
    }

    lint {
        disable += "MissingTranslation"
        disable += "UnusedResources"
        disable += "GradleDependency"
        disable += "OldTargetApi"
        disable += "AndroidGradlePluginVersion"
        // Skip lint on src/test/ + src/androidTest/. CI Android job otherwise
        // spends ~2 min lint-analyzing test code (lintAnalyzeDebugUnitTest +
        // lintAnalyzeDebugAndroidTest); main-source lint covers production code.
        ignoreTestSources = true
    }
}

// A debug build keeps the minute it was built as its versionCode:
// TaigiKeyboardApplication copies the bundled dictionaries again only when the
// code goes up, so a reinstall with a new dictionary needs a new code.
androidComponents {
    onVariants(selector().withBuildType("debug")) { variant ->
        variant.outputs.forEach { it.versionCode.set((System.currentTimeMillis() / 60_000L).toInt()) }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

// Output name: TaigiKeyboard-{versionName}-{versionCode}-{yyyyMMdd}, the
// literal versionCode above in a debug build's name too.
// Example: TaigiKeyboard-3.6.4-29637600-20260808-release.aab
base {
    archivesName.set(
        "TaigiKeyboard-${android.defaultConfig.versionName}-${android.defaultConfig.versionCode}-$buildDate",
    )
}

// The repository root: the i18n check and the layout geometry files live outside the Android project.
val repoRoot: File = rootProject.projectDir.parentFile

// Fail the build if committed i18n generated output (res/values/strings_i18n.xml + the
// i18n/generated Kotlin) is stale vs the i18n/*.json sources. A Make-only gate cannot protect
// Android Studio / archive / direct `assemble`, so this hooks into preBuild. Run `make i18n` to fix.
tasks.register<Exec>("checkI18nGenerated") {
    workingDir = repoRoot
    commandLine("python3", "tools/i18n/check.py")
    // Declare inputs/outputs so Gradle skips the python run on builds that touched neither the
    // i18n sources, the generator, nor the committed generated output (otherwise it runs every build).
    inputs.dir(repoRoot.resolve("i18n"))
    inputs.file(repoRoot.resolve("tools/i18n/check.py"))
    inputs.file(repoRoot.resolve("tools/i18n/i18n_lib.py"))
    inputs.dir(layout.projectDirectory.dir("src/main/java/com/siansiansu/taigikeyboard/i18n/generated"))
    inputs.file(layout.projectDirectory.file("src/main/res/values/strings_i18n.xml"))
    outputs.upToDateWhen { true }
}

tasks.named("preBuild") {
    dependsOn("checkI18nGenerated")
}

// LayoutGeometryTest compares the committed custom-layout geometry files with the tables; declared as
// inputs so an edit to them alone reruns the unit tests instead of reporting them up to date.
tasks.withType<Test>().configureEach {
    inputs
        .dir(repoRoot.resolve("tools/layouts/geometry"))
        .withPropertyName("layoutGeometry")
        .withPathSensitivity(PathSensitivity.RELATIVE)
}

tasks.register("printVersionCode") {
    doLast {
        val versionCode = android.defaultConfig.versionCode
        val versionName = android.defaultConfig.versionName
        println("==================================")
        println("Current versionCode: $versionCode")
        println("Current versionName: $versionName")
        println("==================================")
    }
}

dependencies {
    // core-ktx capped at 1.18.0: 1.19.0 declares minCompileSdk=37 (Android 17) in its
    // aar-metadata, which fails the build against this module's compileSdk 36. Raise the
    // cap only together with compileSdk.
    implementation("androidx.appcompat:appcompat:1.8.0")
    implementation("androidx.core:core-ktx:1.18.0")
    implementation("androidx.preference:preference-ktx:1.2.1")
    implementation("com.google.android.material:material:1.14.0")
    implementation("androidx.activity:activity-ktx:1.13.0")

    // Held at 2.10.0: lifecycle-runtime-compose 2.11.0 declares minCompileSdk=37, and the
    // lifecycle group publishes constraints that force every artifact in it to the same
    // version — so the whole group is capped by its strictest member.
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.10.0")
    implementation("androidx.lifecycle:lifecycle-viewmodel-ktx:2.10.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")

    // Capped at 2026.06.01 (compose-ui 1.11.4) for the same reason as core-ktx: the
    // 2026.08.00 BOM ships compose-ui 1.12.0 with minCompileSdk=37.
    val composeBom = platform("androidx.compose:compose-bom:2026.06.01")
    implementation(composeBom)

    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.compose.material:material-icons-core")

    // Observe FoldingFeature in InputMethodService for foldable split keyboard
    // (minCompileSdk=34 <= compileSdk 36).
    implementation("androidx.window:window:1.5.1")

    debugImplementation("androidx.compose.ui:ui-tooling")
    // PreviewAssetGeneratorTest renders KeyboardPreviewPanel with a Compose test rule.
    debugImplementation("androidx.compose.ui:ui-test-manifest")

    implementation("com.squareup.moshi:moshi-kotlin:1.15.2")

    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")

    implementation("androidx.datastore:datastore-preferences:1.3.0")

    testImplementation("junit:junit:4.13.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.11.0")
    // Real org.json for JVM unit tests — Android's bundled org.json is stubbed
    // (testOptions.unitTests.isReturnDefaultValues = true), so theme/color JSON
    // round-trip tests need the actual implementation on the test classpath.
    testImplementation("org.json:json:20260814")

    // D9.2 — Rust shared-core protobuf runtime + AndroidX test for FFI bridge.
    // Runtime must be >= the `protoc` that emitted the committed gencode; a
    // NEWER runtime over older gencode is supported, the reverse is not. Lite
    // gencode does not self-validate the runtime version, so a too-old runtime
    // surfaces as a compile error on symbols it lacks. 4.36.2 pairs with the
    // local `libprotoc 36.2` so the next proto regeneration lands on a
    // matching runtime — when regenerating with a newer protoc, bump this in
    // the same commit.
    implementation("com.google.protobuf:protobuf-javalite:4.36.2")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation(composeBom)
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
}
