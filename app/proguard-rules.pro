# What R8 keeps in the release APK besides what the code uses and the libraries' own rules ask for.
# Native methods and @JavascriptInterface methods are kept by Android's proguard-android-optimize.txt.

# Names stay as they are: Hiroi is open source, and its error messages and stack traces name classes
-dontobfuscate

# The Rust core calls these by name and signature (rust/crates/hiroi-android/src/bridge.rs, ocr.rs),
# which R8 can't see: kept in the interfaces, they're kept in every class that has them
-keep interface io.github.kvth.hiroi.HiroiNative$Bridge { *; }
-keep interface io.github.kvth.hiroi.HiroiNative$BytesBridge { *; }
-keep interface io.github.kvth.hiroi.HiroiNative$OcrFound { *; }

# llm_jni.cpp calls Llm.Feed's next and done by name and signature (generateEach)
-keep interface io.github.kvth.hiroi.translation.Llm$Feed { *; }
