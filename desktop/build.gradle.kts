import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// Hiroi on a Linux desktop: OCR of the screen (no accessibility), core's lookups and Anki through
// AnkiConnect, in a JavaFX window. `./gradlew --configure-on-demand :desktop:run`, or
// `:desktop:installDist` for build/install/hiroi/bin/hiroi.
plugins {
    id("org.jetbrains.kotlin.jvm")
    application
}

java {
    sourceCompatibility = JavaVersion.VERSION_21
    targetCompatibility = JavaVersion.VERSION_21
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_21)
    }
}

val javafx = "21.0.6"
val dbusJava = "5.1.0"

dependencies {
    implementation(project(":core"))
    implementation("org.json:json:20240303")
    implementation("com.microsoft.onnxruntime:onnxruntime:1.32.0")
    // Saved screens (.hiroi.webp) and WebP pictures opened
    implementation("com.twelvemonkeys.imageio:imageio-webp:3.12.0")
    for (module in listOf("base", "graphics", "controls", "web", "media", "swing")) {
        implementation("org.openjfx:javafx-$module:$javafx:linux")
    }
    // The screenshot portal (org.freedesktop.portal.Screenshot), which Wayland's desktops offer
    implementation("com.github.hypfvieh:dbus-java-core:$dbusJava")
    // junixsocket passes file descriptors, which KWin's screenshot interface writes into (KWinScreenshot)
    implementation("com.github.hypfvieh:dbus-java-transport-junixsocket:$dbusJava")
    runtimeOnly("org.slf4j:slf4j-nop:2.0.16")
    testImplementation("junit:junit:4.13.2")
}

application {
    mainClass.set("io.github.kvth.hiroi.desktop.MainKt")
    applicationName = "hiroi"
    // The models and a screen of 5K take more than the default heap
    // sun.nio.ch: a pipe's file descriptor for KWin's screenshots (KWinScreenshot)
    applicationDefaultJvmArgs = listOf("-Xmx2g", "--enable-native-access=ALL-UNNAMED", "--add-opens=java.base/sun.nio.ch=ALL-UNNAMED", "-Dhiroi.home=__APP_HOME__")
}

/**
 * ONNX Runtime's jar has its native libraries for every platform (macOS's debug symbols too, 160
 * MB); the app gets one with only this machine's Linux, under the same name, which the launcher's
 * class path names.
 */
val onnxArch = if (System.getProperty("os.arch") == "aarch64") "linux-aarch64" else "linux-x64"
val onnxRuntimeForLinux by tasks.registering(Jar::class) {
    val jar = configurations.runtimeClasspath.map { classpath -> classpath.single { it.name.startsWith("onnxruntime-") } }
    archiveFileName.set(jar.map { it.name })
    destinationDirectory.set(layout.buildDirectory.dir("onnxruntime"))
    from(jar.map { zipTree(it) }) {
        exclude { it.path.startsWith("ai/onnxruntime/native/") && !it.path.startsWith("ai/onnxruntime/native/$onnxArch") }
        exclude("META-INF/MANIFEST.MF")
    }
    manifest { attributes("Automatic-Module-Name" to "com.microsoft.onnxruntime", "Implementation-Title" to "onnxruntime") }
}

distributions {
    main {
        contents {
            // junixsocket's dependency comes as a pom, which isn't a jar for the app
            exclude("**/*.pom")
            exclude { it.name.startsWith("onnxruntime-") && it.file.parentFile?.name != "onnxruntime" }
            into("lib") { from(onnxRuntimeForLinux) }
        }
    }
}

// Where it's installed, for the shortcut's command the Screen page shows
tasks.startScripts {
    doLast { unixScript.writeText(unixScript.readText().replace("__APP_HOME__", "'\"\$APP_HOME\"'")) }
}

/** The version (CHANGELOG.md's newest heading, as the app's) and the commit, for About and {hiroi-version} */
val versionFile by tasks.registering {
    val changelog = rootProject.file("CHANGELOG.md")
    val out = layout.buildDirectory.dir("generated/version")
    inputs.file(changelog)
    outputs.dir(out)
    doLast {
        val version = changelog.readLines().first { it.startsWith("## ") }.removePrefix("## ").trim()
        val commit = runCatching {
            ProcessBuilder("git", "rev-parse", "--short", "HEAD").directory(rootDir).start().inputStream.bufferedReader().readText().trim()
        }.getOrDefault("")
        out.get().file("io/github/kvth/hiroi/desktop/version.txt").asFile.apply { parentFile.mkdirs() }.writeText("$version ($commit)")
    }
}

// Resources shared with the app: the OCR models (root build.gradle.kts), Yomitan's templates and
// the fallback sounds (the app's assets), the texts (the app's strings.xml)
sourceSets.main {
    resources.srcDir(rootProject.layout.buildDirectory.dir("ocr-models"))
    resources.srcDir(rootProject.file("app/src/main/assets"))
    resources.srcDir(versionFile)
}

tasks.processResources {
    dependsOn(":ocrModels")
    from(rootProject.file("app/src/main/res/values/strings.xml")) { into("io/github/kvth/hiroi/desktop") }
}

tasks.test {
    dependsOn(":ocrModels")
    maxHeapSize = "2g"
    // core's OCR test pages
    systemProperty("hiroi.ocrPages", rootProject.file("core/src/test/resources/ocr").absolutePath)
    systemProperty("hiroi.exampleDictionary", rootProject.file("scripts/example-dictionary.zip").absolutePath)
    // Settings and data of the tests' own, but for the tests run against Hiroi's data on purpose (AnkiIntegrationTest)
    if (System.getenv("HIROI_ANKI_TEST") == null && System.getenv("HIROI_SNAPSHOTS") == null) {
        val home = layout.buildDirectory.dir("test-home").get().asFile
        doFirst { home.deleteRecursively() }
        for (name in listOf("CONFIG", "DATA", "CACHE")) environment("XDG_${name}_HOME", File(home, name.lowercase()).path)
    }
}
