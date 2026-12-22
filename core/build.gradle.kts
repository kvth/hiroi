import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// Everything that doesn't need Android: dictionaries, lookups, Japanese, the results' HTML, Anki
// card formatting. Plain Kotlin on the JVM, so the app (and any later desktop app) shares it.
plugins {
    id("org.jetbrains.kotlin.jvm")
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

// Programs for the computer, never in the app: ImportDictionaries (scripts/emulator.sh)
val tools by sourceSets.creating {
    compileClasspath += sourceSets.main.get().output
    runtimeClasspath += sourceSets.main.get().output
}

dependencies {
    // Android has org.json built in, so core only compiles against it; whoever runs core elsewhere
    // brings an org.json of their own. This org.json has a few methods Android's lacks
    // (JSONArray isn't Iterable on Android, for one): stick to the ones Android documents.
    compileOnly("org.json:json:20240303")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    // PaddleOcr's tests run its models as the app does, with ONNX Runtime (here the JVM's), on
    // saved screens' screenshots (WebP, which the JVM can't read by itself)
    testImplementation("com.microsoft.onnxruntime:onnxruntime:1.32.0")
    testImplementation("com.twelvemonkeys.imageio:imageio-webp:3.12.0")
    "toolsImplementation"("org.json:json:20240303")
}

// Imports dictionaries as the app would, for the emulator (scripts/emulator.sh):
// -Pout=<empty folder> -Pdictionaries=<file listing the zips, a path a line, in their order>
tasks.register<JavaExec>("importDictionaries") {
    classpath = tools.runtimeClasspath
    mainClass.set("io.github.kvth.hiroi.tools.ImportDictionariesKt")
    maxHeapSize = "4g"
    val out = providers.gradleProperty("out")
    val list = providers.gradleProperty("dictionaries")
    argumentProviders.add(CommandLineArgumentProvider {
        listOf(out.get()) + file(list.get()).readLines().filter { it.isNotBlank() }
    })
}

// The OCR models (the root build.gradle.kts), for PaddleOcrModelsTest
tasks.test {
    dependsOn(":ocrModels")
    systemProperty("hiroi.ocrModels", rootProject.layout.buildDirectory.dir("ocr-models/ocr").get().asFile.absolutePath)
    // Files the tests read besides their classpath, and the variable that turns on the OCR sweep,
    // so that the build cache (gradle.properties) runs them again when these change
    inputs.dir(rootProject.layout.buildDirectory.dir("ocr-models")).withPropertyName("ocrModels").withPathSensitivity(PathSensitivity.RELATIVE)
    inputs.file(rootProject.file("CHANGELOG.md")).withPropertyName("changelog").withPathSensitivity(PathSensitivity.NONE)
    inputs.file(rootProject.file("app/src/main/assets/yomitan/markers.json")).withPropertyName("markers").withPathSensitivity(PathSensitivity.NONE)
    inputs.property("ocrSweep", providers.environmentVariable("HIROI_OCR_SWEEP").orElse(""))
    // The models and the screenshots they read take more than Gradle's default 512 MB
    maxHeapSize = "2g"
}
