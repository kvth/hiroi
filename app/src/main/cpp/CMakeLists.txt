# Hiroi's on-device translation: slimt (GPL-2.0-or-later), which runs Firefox's translation models,
# with SentencePiece and ruy (Apache-2.0), and its JNI glue (slimt_jni.cpp, hiroi_translation);
# with HIROI_LFM2 (unless -Phiroi.lfm2=false), llama.cpp (MIT), which runs LFM2, and its JNI glue
# (llm_jni.cpp, hiroi_llm). The sources are downloaded by app/build.gradle.kts's nativeSources task
# at fixed commits and passed in as SLIMT_SOURCE_DIR and LLAMA_SOURCE_DIR.
cmake_minimum_required(VERSION 3.22.1)

project(hiroi_translation CXX C)

# Optimized also in debug builds: unoptimized, translating takes seconds instead of milliseconds.
set(CMAKE_BUILD_TYPE Release CACHE STRING "" FORCE)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

# Static, slimt's libraries too (llama.cpp's are shared on phones, below: set again for it)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(WITH_TESTS OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED OFF CACHE BOOL "" FORCE)
set(BUILD_STATIC ON CACHE BOOL "" FORCE)
set(BUILD_PYTHON OFF CACHE BOOL "" FORCE)
set(BUILD_JNI OFF CACHE BOOL "" FORCE)
set(USE_BUILTIN_SENTENCEPIECE ON CACHE BOOL "" FORCE)
set(SPM_ENABLE_SHARED OFF CACHE BOOL "" FORCE)
set(SPM_ENABLE_TCMALLOC OFF CACHE BOOL "" FORCE)

# Only what the library uses ends up in it
set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -ffunction-sections -fdata-sections -fvisibility=hidden")
set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -ffunction-sections -fdata-sections -fvisibility=hidden -fvisibility-inlines-hidden")

# slimt's sources include "slimt/*.hh" from its root and its generated headers from its build directory
include_directories(${SLIMT_SOURCE_DIR} ${CMAKE_BINARY_DIR}/slimt)
add_subdirectory(${SLIMT_SOURCE_DIR} slimt EXCLUDE_FROM_ALL)

add_library(hiroi_translation SHARED slimt_jni.cpp)
target_include_directories(hiroi_translation PRIVATE ${SLIMT_SOURCE_DIR})
target_link_libraries(hiroi_translation PRIVATE slimt-static log)
target_link_options(hiroi_translation PRIVATE -Wl,--gc-sections)

if(HIROI_LFM2)
  # llama.cpp, for the CPU only, and hiroi_llm: its JNI glue over llm_c.cpp. On phones as shared
  # libraries with ggml's CPU backend once per processor family beside them (GGML_BACKEND_DL), of
  # which the APK has two and llm_c.cpp loads the better one the processor runs: for ARMv8.2 with
  # dot products and half floats (2018's Cortex-A55/A75 on), which Lfm2Translation checks for before
  # loading it, and for ARMv8.6 with 8-bit integer matrix multiplication too (i8mm, about 2022's
  # Cortex-A510/A710 on), which reads a prompt faster. On the emulator built in, with AVX and F16C,
  # which its virtual processor has (not AVX2 or FMA).
  foreach(option LLAMA_BUILD_COMMON LLAMA_BUILD_TESTS LLAMA_BUILD_TOOLS LLAMA_BUILD_EXAMPLES LLAMA_BUILD_SERVER LLAMA_BUILD_APP LLAMA_OPENSSL GGML_NATIVE GGML_OPENMP GGML_CPU_KLEIDIAI)
    set(${option} OFF CACHE BOOL "" FORCE)
  endforeach()
  if(ANDROID_ABI STREQUAL "arm64-v8a")
    foreach(option BUILD_SHARED_LIBS GGML_BACKEND_DL GGML_CPU_ALL_VARIANTS)
      set(${option} ON CACHE BOOL "" FORCE)
    endforeach()
    unset(GGML_CPU_ARM_ARCH CACHE)
  else()
    set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
    foreach(option GGML_AVX GGML_F16C)
      set(${option} ON CACHE BOOL "" FORCE)
    endforeach()
    foreach(option GGML_AVX2 GGML_FMA GGML_BMI2 GGML_AVX512)
      set(${option} OFF CACHE BOOL "" FORCE)
    endforeach()
  endif()
  add_subdirectory(${LLAMA_SOURCE_DIR} llama EXCLUDE_FROM_ALL)

  add_library(hiroi_llm SHARED llm_jni.cpp llm_c.cpp)
  target_link_libraries(hiroi_llm PRIVATE llama log)
  target_link_options(hiroi_llm PRIVATE -Wl,--gc-sections)
  if(ANDROID_ABI STREQUAL "arm64-v8a")
    target_compile_definitions(hiroi_llm PRIVATE HIROI_GGML_ANDROID_VARIANTS)
    # ggml makes every variant (they're all its dependencies): the two loaded go where the APK's
    # libraries are taken from, the rest elsewhere
    foreach(variant android_armv8.0_1 android_armv8.2_1 android_armv8.2_2 android_armv8.6_1 android_armv9.0_1 android_armv9.2_1 android_armv9.2_2)
      if(variant STREQUAL "android_armv8.2_2" OR variant STREQUAL "android_armv8.6_1")
        set_target_properties(ggml-cpu-${variant} PROPERTIES LIBRARY_OUTPUT_DIRECTORY ${CMAKE_LIBRARY_OUTPUT_DIRECTORY})
      else()
        set_target_properties(ggml-cpu-${variant} PROPERTIES LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/unused)
      endif()
    endforeach()
  endif()
endif()
