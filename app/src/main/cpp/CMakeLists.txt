# Hiroi's on-device translation: slimt (GPL-2.0-or-later), which runs Firefox's translation models,
# with SentencePiece and ruy (Apache-2.0), and the JNI glue (slimt_jni.cpp). The sources are
# downloaded by app/build.gradle.kts's slimtSources task at fixed commits and passed in as
# SLIMT_SOURCE_DIR.
cmake_minimum_required(VERSION 3.22.1)

project(hiroi_translation CXX C)

# Optimized also in debug builds: unoptimized, translating takes seconds instead of milliseconds.
set(CMAKE_BUILD_TYPE Release CACHE STRING "" FORCE)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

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
