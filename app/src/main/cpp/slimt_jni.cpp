// Hiroi's Slimt (translation/Slimt.kt): Firefox's translation models run by slimt. Texts go in and
// out as UTF-8 bytes, as Java's own "modified UTF-8" would garble characters outside the BMP (𠮷).

#include <jni.h>

#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include "slimt/Io.hh"
#include "slimt/slimt.hh"

namespace {

using slimt::Blocking;
using slimt::Model;

void throw_java(JNIEnv *env, const char *what) {
  jclass error = env->FindClass("java/lang/RuntimeException");
  if (error != nullptr) env->ThrowNew(error, what);
}

std::string string_of(JNIEnv *env, jstring value) {
  if (value == nullptr) return {};
  const char *chars = env->GetStringUTFChars(value, nullptr);
  std::string out(chars);
  env->ReleaseStringUTFChars(value, chars);
  return out;
}

// Firefox's models differ in their number of layers (its "base" ones have more than the tiny
// ones slimt was made for): counted from the names of the model's parameters, encoder_l6_…
void count_layers(const std::string &path, size_t &encoder, size_t &decoder) {
  slimt::io::MmapFile file(path);
  for (const auto &item : slimt::io::load_items(file.data())) {
    auto count = [&](const char *prefix, size_t &out) {
      size_t length = std::strlen(prefix);
      if (item.name.compare(0, length, prefix) != 0) return;
      size_t layer = 0;
      size_t i = length;
      while (i < item.name.size() && item.name[i] >= '0' && item.name[i] <= '9') {
        layer = layer * 10 + static_cast<size_t>(item.name[i] - '0');
        ++i;
      }
      if (i > length && layer > out) out = layer;
    };
    count("encoder_l", encoder);
    count("decoder_l", decoder);
  }
}

}  // namespace

extern "C" {

JNIEXPORT jlong JNICALL Java_io_github_kvth_hiroi_translation_Slimt_newService(JNIEnv *env, jobject) {
  try {
    slimt::Config config;
    config.workers = 1;
    config.cache_size = 0;  // Hiroi keeps translations itself
    return reinterpret_cast<jlong>(new Blocking(config));
  } catch (const std::exception &e) {
    throw_java(env, e.what());
    return 0;
  }
}

JNIEXPORT void JNICALL Java_io_github_kvth_hiroi_translation_Slimt_freeService(JNIEnv *, jobject, jlong service) {
  delete reinterpret_cast<Blocking *>(service);
}

JNIEXPORT jlong JNICALL Java_io_github_kvth_hiroi_translation_Slimt_newModel(
    JNIEnv *env, jobject, jstring model, jstring vocabulary, jstring target_vocabulary, jstring shortlist) {
  try {
    slimt::Package<std::string> package{
        .model = string_of(env, model),
        .vocabulary = string_of(env, vocabulary),
        .target_vocabulary = string_of(env, target_vocabulary),
        .shortlist = string_of(env, shortlist),
        .ssplit = std::string(),
    };
    Model::Config config = slimt::preset::tiny();
    size_t encoder = 0;
    size_t decoder = 0;
    count_layers(package.model, encoder, decoder);
    if (encoder > 0) config.encoder_layers = encoder;
    if (decoder > 0) config.decoder_layers = decoder;
    return reinterpret_cast<jlong>(new std::shared_ptr<Model>(std::make_shared<Model>(config, package)));
  } catch (const std::exception &e) {
    throw_java(env, e.what());
    return 0;
  }
}

JNIEXPORT void JNICALL Java_io_github_kvth_hiroi_translation_Slimt_freeModel(JNIEnv *, jobject, jlong model) {
  delete reinterpret_cast<std::shared_ptr<Model> *>(model);
}

// Each of texts by model, or by model and then pivot (Japanese → English → German) when pivot isn't 0
JNIEXPORT jobjectArray JNICALL Java_io_github_kvth_hiroi_translation_Slimt_translate(
    JNIEnv *env, jobject, jlong service, jlong model, jlong pivot, jobjectArray texts) {
  try {
    jsize count = env->GetArrayLength(texts);
    std::vector<std::string> sources;
    sources.reserve(count);
    for (jsize i = 0; i < count; ++i) {
      auto bytes = static_cast<jbyteArray>(env->GetObjectArrayElement(texts, i));
      jsize length = env->GetArrayLength(bytes);
      std::string text(static_cast<size_t>(length), '\0');
      env->GetByteArrayRegion(bytes, 0, length, reinterpret_cast<jbyte *>(text.data()));
      env->DeleteLocalRef(bytes);
      sources.push_back(std::move(text));
    }
    auto &blocking = *reinterpret_cast<Blocking *>(service);
    const auto &first = *reinterpret_cast<std::shared_ptr<Model> *>(model);
    slimt::Options options;
    std::vector<slimt::Response> responses =
        pivot == 0 ? blocking.translate(first, std::move(sources), options)
                   : blocking.pivot(first, *reinterpret_cast<std::shared_ptr<Model> *>(pivot), std::move(sources), options);
    jobjectArray out = env->NewObjectArray(static_cast<jsize>(responses.size()), env->FindClass("[B"), nullptr);
    for (size_t i = 0; i < responses.size(); ++i) {
      const std::string &text = responses[i].target.text;
      jbyteArray bytes = env->NewByteArray(static_cast<jsize>(text.size()));
      env->SetByteArrayRegion(bytes, 0, static_cast<jsize>(text.size()), reinterpret_cast<const jbyte *>(text.data()));
      env->SetObjectArrayElement(out, static_cast<jsize>(i), bytes);
      env->DeleteLocalRef(bytes);
    }
    return out;
  } catch (const std::exception &e) {
    throw_java(env, e.what());
    return nullptr;
  }
}

}  // extern "C"
