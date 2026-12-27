# Hiroi's on-device translation for the Linux app, built by build.rs (the cmake crate): the C
# shims in app/src/main/cpp (hiroi_translation.h, slimt_c.cpp, llm_c.cpp, beside the Android app's
# JNI glue) over slimt, which runs Firefox's translation models, with SentencePiece and ruy
# (HIROI_SLIMT), and over llama.cpp, which runs LFM2 (HIROI_LFM2), all static, the CPU's code
# chosen as it runs (ruy's and, with HIROI_GGML_VARIANTS, ggml's); build.rs puts every static
# library made here into one for Rust to link. The sources are build.rs's, at the Android build's
# commits: SLIMT_SOURCE_DIR, LLAMA_SOURCE_DIR.
cmake_minimum_required(VERSION 3.22)

project(hiroi_translation_c CXX C)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
# Linked into a position-independent executable
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

# Only what the shims use ends up in the program
set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} -ffunction-sections -fdata-sections -fvisibility=hidden")
set(CMAKE_CXX_FLAGS "${CMAKE_CXX_FLAGS} -ffunction-sections -fdata-sections -fvisibility=hidden -fvisibility-inlines-hidden")

add_library(hiroi_translation_c STATIC)
target_include_directories(hiroi_translation_c PRIVATE ${HIROI_SHIMS_DIR})

if(HIROI_SLIMT)
  foreach(option WITH_TESTS BUILD_SHARED BUILD_PYTHON BUILD_JNI SPM_ENABLE_SHARED SPM_ENABLE_TCMALLOC)
    set(${option} OFF CACHE BOOL "" FORCE)
  endforeach()
  foreach(option BUILD_STATIC USE_BUILTIN_SENTENCEPIECE)
    set(${option} ON CACHE BOOL "" FORCE)
  endforeach()
  # slimt's sources include "slimt/*.hh" from its root and its generated headers from its build directory
  include_directories(${SLIMT_SOURCE_DIR} ${CMAKE_BINARY_DIR}/slimt)
  add_subdirectory(${SLIMT_SOURCE_DIR} slimt EXCLUDE_FROM_ALL)
  # slimt builds with -Werror, for its own compiler: not every GCC's warnings are its
  target_compile_options(slimt-static PRIVATE -Wno-error)
  target_sources(hiroi_translation_c PRIVATE ${HIROI_SHIMS_DIR}/slimt_c.cpp)
  target_include_directories(hiroi_translation_c PRIVATE ${SLIMT_SOURCE_DIR})
  target_link_libraries(hiroi_translation_c PRIVATE slimt-static)
endif()

if(HIROI_LFM2)
  # For the CPU only. GGML_NATIVE off: the program runs on other computers than the one it's built
  # on. Either for x86-64 with AVX and F16C (2011's Sandy Bridge and Bulldozer on; with
  # HIROI_GGML_V3, build.rs adds ggml's CPU backend for x86-64-v3, chosen as it runs), or, with
  # HIROI_GGML_VARIANTS, ggml's CPU backend once per processor family, the best one chosen as it
  # runs (libraries of their own, so llama.cpp is shared libraries then too).
  foreach(option LLAMA_BUILD_COMMON LLAMA_BUILD_TESTS LLAMA_BUILD_TOOLS LLAMA_BUILD_EXAMPLES LLAMA_BUILD_SERVER LLAMA_BUILD_APP LLAMA_OPENSSL LLAMA_CURL GGML_NATIVE GGML_OPENMP GGML_CPU_KLEIDIAI)
    set(${option} OFF CACHE BOOL "" FORCE)
  endforeach()
  if(HIROI_GGML_VARIANTS)
    foreach(option BUILD_SHARED_LIBS GGML_BACKEND_DL GGML_CPU_ALL_VARIANTS)
      set(${option} ON CACHE BOOL "" FORCE)
    endforeach()
  else()
    set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
    foreach(option GGML_AVX GGML_F16C)
      set(${option} ON CACHE BOOL "" FORCE)
    endforeach()
    foreach(option GGML_AVX2 GGML_FMA GGML_BMI2 GGML_AVX512 GGML_AVX_VNNI)
      set(${option} OFF CACHE BOOL "" FORCE)
    endforeach()
  endif()
  add_subdirectory(${LLAMA_SOURCE_DIR} llama EXCLUDE_FROM_ALL)
  target_sources(hiroi_translation_c PRIVATE ${HIROI_SHIMS_DIR}/llm_c.cpp)
  if(HIROI_GGML_V3)
    # ggml's CPU backend is linked twice, for AVX and F16C and for x86-64-v3 (build.rs): this chooses one
    target_sources(hiroi_translation_c PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/ggml_cpu_choice.c)
  endif()
  # (with HIROI_GGML_VARIANTS, ggml depends on every variant, so they're all built with it)
  target_link_libraries(hiroi_translation_c PRIVATE llama)
endif()
