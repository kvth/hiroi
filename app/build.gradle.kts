import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

/**
 * The commit the APK is built from and its date, for the About page: from podman-build-apk.sh
 * (the build container has no .git), else from git itself (a build on the computer).
 */
fun git(vararg args: String): String? = runCatching {
    val process = ProcessBuilder("git", *args).directory(rootDir).redirectErrorStream(true).start()
    process.inputStream.bufferedReader().readText().trim().takeIf { process.waitFor() == 0 && it.isNotEmpty() }
}.getOrNull()

val gitCommit = System.getenv("GIT_COMMIT")?.takeIf { it.isNotEmpty() }
    ?: git("rev-parse", "--short", "HEAD")?.let { if (git("status", "--porcelain") != null) "$it-dirty" else it }
    ?: "unknown"
val gitDate = System.getenv("GIT_DATE")?.takeIf { it.isNotEmpty() } ?: git("log", "-1", "--format=%cs").orEmpty()

/**
 * Hiroi's version is CHANGELOG.md's newest, its first "## X.Y.Z" heading, so the two can't differ.
 * Android's version code follows from it (1.2.3 is 1002003), so every new version installs over
 * the one before. The headings are checked as the app reads them (core's Changelog): versions
 * only, newest first.
 */
val versions = rootProject.file("CHANGELOG.md").readLines().filter { it.startsWith("## ") }.map { heading ->
    val numbers = Regex("""## (\d+)\.(\d+)\.(\d+)""").matchEntire(heading.trimEnd())?.groupValues?.drop(1)?.map(String::toInt)
    require(numbers != null && numbers[0] <= 2_000 && numbers[1] < 1_000 && numbers[2] < 1_000) {
        "CHANGELOG.md: \"$heading\" isn't a version, ## X.Y.Z (minor and patch under 1000)"
    }
    numbers[0] * 1_000_000 + numbers[1] * 1_000 + numbers[2] to heading.removePrefix("## ").trim()
}
require(versions.isNotEmpty()) { "CHANGELOG.md has no version (## X.Y.Z)" }
require(versions.zipWithNext().all { (newer, older) -> newer.first > older.first }) { "CHANGELOG.md: versions aren't newest first" }
val (hiroiVersionCode, hiroiVersionName) = versions.first()

/** Puts CHANGELOG.md in the APK's assets, for What's new */
abstract class ChangelogAsset : DefaultTask() {
    @get:InputFile
    abstract val changelog: RegularFileProperty

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @TaskAction
    fun copy() {
        changelog.get().asFile.copyTo(output.get().file("CHANGELOG.md").asFile, overwrite = true)
    }
}

/** Puts the OCR models the root build downloads (its ocrModels task) in the APK's assets, under ocr/ */
abstract class OcrAssets : DefaultTask() {
    @get:InputDirectory
    abstract val models: DirectoryProperty

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @TaskAction
    fun copy() {
        models.get().asFile.copyRecursively(output.get().asFile, overwrite = true)
    }
}

android {
    namespace = "io.github.kvth.hiroi"
    compileSdk = 35

    buildFeatures {
        buildConfig = true
    }

    defaultConfig {
        applicationId = "io.github.kvth.hiroi"
        minSdk = 30
        targetSdk = 35
        versionCode = hiroiVersionCode
        versionName = hiroiVersionName
        buildConfigField("String", "GIT_COMMIT", "\"$gitCommit\"")
        buildConfigField("String", "GIT_DATE", "\"$gitDate\"")
        // Instrumented tests (scripts/emulator.sh ocr-test): OCR on saved screens
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // ONNX Runtime and ML Kit come with native code; only phones (arm64) and the emulator
        // (x86_64).
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Signed with the debug key (podman-build-apk.sh keeps it in a cache mount), so it
            // installs over a debug build and keeps its data. Not a key to publish with.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    // The saved screens core's tests read (core/src/test/resources/captures), for the OCR test on a phone
    sourceSets.getByName("androidTest").assets.srcDir(rootProject.file("core/src/test/resources"))

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

androidComponents {
    onVariants { variant ->
        val task = tasks.register<ChangelogAsset>("${variant.name}ChangelogAsset") {
            changelog.set(rootProject.layout.projectDirectory.file("CHANGELOG.md"))
        }
        variant.sources.assets?.addGeneratedSourceDirectory(task, ChangelogAsset::output)
        val ocr = tasks.register<OcrAssets>("${variant.name}OcrAssets") {
            dependsOn(":ocrModels")
            models.set(rootProject.layout.buildDirectory.dir("ocr-models"))
        }
        variant.sources.assets?.addGeneratedSourceDirectory(ocr, OcrAssets::output)
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    implementation(project(":core"))
    // OCR: PaddleOCR's models (in the assets, the root build.gradle.kts) run with ONNX Runtime.
    // Both open source (Apache-2.0, MIT).
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.32.0")
    // On-device translation; its models (about 30 MB per language) are downloaded from Google on
    // first use. Closed source (Google APIs Terms of Service): fine for building it yourself, but
    // see the README before distributing APKs.
    implementation("com.google.mlkit:translate:17.0.3")
    // On-device handwriting recognition for the search page's pad; its Japanese model is
    // downloaded from Google on first use. Closed source too.
    implementation("com.google.mlkit:digital-ink-recognition:19.0.0")
    // The camera page: CameraX (Apache-2.0), at the newest that builds with compileSdk 35. The page
    // is a plain Activity with a lifecycle of its own (LifecycleRegistry) for it.
    implementation("androidx.camera:camera-camera2:1.5.3")
    implementation("androidx.camera:camera-view:1.5.3")
    implementation("androidx.lifecycle:lifecycle-runtime:2.8.7")
    testImplementation("junit:junit:4.13.2")
    // android.jar only has stubs of org.json; unit tests need the real thing.
    testImplementation("org.json:json:20240303")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
}
