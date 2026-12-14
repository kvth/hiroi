// Hiroi's Llm (translation/Llm.kt): LFM2 run by llama.cpp, one text at a time. Texts go in and out as
// UTF-8 bytes, as Java's own "modified UTF-8" would garble characters outside the BMP (𠮷).

#include <jni.h>
#include <unistd.h>

#include <algorithm>
#include <cstdio>
#include <exception>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>

#include "llama.h"

namespace {

struct Loaded {
  llama_model *model;
  llama_context *context;
};

void throw_java(JNIEnv *env, const char *what) {
  jclass error = env->FindClass("java/lang/RuntimeException");
  if (error != nullptr) env->ThrowNew(error, what);
}

std::string bytes_of(JNIEnv *env, jbyteArray array) {
  jsize length = env->GetArrayLength(array);
  std::string out(static_cast<size_t>(length), '\0');
  env->GetByteArrayRegion(array, 0, length, reinterpret_cast<jbyte *>(out.data()));
  return out;
}

// llama.cpp's own messages go nowhere: they're for its tools, and would slow it down
void quiet(ggml_log_level, const char *, void *) {}

constexpr int CONTEXT = 2048;

}  // namespace

extern "C" {

// The model at offset in the file fd is open on: in the APK, where it's stored uncompressed. Mapped
// into memory where its data is aligned as llama.cpp maps it (32 bytes), else read into it.
JNIEXPORT jlong JNICALL Java_io_github_kvth_hiroi_translation_Llm_load(JNIEnv *env, jobject, jint fd, jlong offset, jint threads) {
  static std::once_flag backend;
  std::call_once(backend, [] {
    llama_log_set(quiet, nullptr);
    llama_backend_init();
  });
  FILE *file = fdopen(dup(fd), "rb");
  if (file == nullptr || fseeko(file, static_cast<off_t>(offset), SEEK_SET) != 0) {
    if (file != nullptr) fclose(file);
    throw_java(env, "Couldn't open the model");
    return 0;
  }
  llama_model_params model_params = llama_model_default_params();
  model_params.load_mode = offset % 32 == 0 ? LLAMA_LOAD_MODE_MMAP : LLAMA_LOAD_MODE_NONE;
  llama_model *model = llama_model_load_from_file_ptr(file, model_params);
  // The model keeps its memory mapped, or what it read: the file isn't needed any more
  fclose(file);
  if (model == nullptr) {
    throw_java(env, "Couldn't load the model");
    return 0;
  }
  llama_context_params context_params = llama_context_default_params();
  context_params.n_ctx = CONTEXT;
  context_params.n_batch = CONTEXT;
  context_params.n_threads = threads;
  context_params.n_threads_batch = threads;
  llama_context *context = llama_init_from_model(model, context_params);
  if (context == nullptr) {
    llama_model_free(model);
    throw_java(env, "Couldn't start the model");
    return 0;
  }
  return reinterpret_cast<jlong>(new Loaded{model, context});
}

// The model's answer to system (LFM2-ENJP-MT's "Translate to English." or "Translate to Japanese.")
// and text, greedily, as Liquid's own settings but without chance: the same text, the same
// translation. At most max_tokens tokens.
JNIEXPORT jbyteArray JNICALL Java_io_github_kvth_hiroi_translation_Llm_generate(
    JNIEnv *env, jobject, jlong handle, jbyteArray system, jbyteArray text, jint max_tokens) {
  auto *loaded = reinterpret_cast<Loaded *>(handle);
  llama_sampler *sampler = nullptr;
  try {
    const llama_vocab *vocab = llama_model_get_vocab(loaded->model);
    std::string system_text = bytes_of(env, system);
    std::string user_text = bytes_of(env, text);
    llama_chat_message messages[] = {{"system", system_text.c_str()}, {"user", user_text.c_str()}};
    const char *chat_template = llama_model_chat_template(loaded->model, nullptr);
    std::vector<char> prompt(2 * (system_text.size() + user_text.size()) + 256);
    int32_t length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), static_cast<int32_t>(prompt.size()));
    if (length > static_cast<int32_t>(prompt.size())) {
      prompt.resize(static_cast<size_t>(length));
      length = llama_chat_apply_template(chat_template, messages, 2, true, prompt.data(), length);
    }
    if (length < 0) throw std::runtime_error("The model has no chat template");

    int32_t count = -llama_tokenize(vocab, prompt.data(), length, nullptr, 0, true, true);
    std::vector<llama_token> tokens(static_cast<size_t>(count));
    if (llama_tokenize(vocab, prompt.data(), length, tokens.data(), count, true, true) < 0) throw std::runtime_error("Couldn't read the text");
    int32_t budget = std::min(max_tokens, CONTEXT - count);
    if (budget <= 0) throw std::runtime_error("The text is too long");

    llama_memory_clear(llama_get_memory(loaded->context), true);
    if (llama_decode(loaded->context, llama_batch_get_one(tokens.data(), count)) != 0) throw std::runtime_error("Couldn't read the text");

    sampler = llama_sampler_chain_init(llama_sampler_chain_default_params());
    llama_sampler_chain_add(sampler, llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 64, 1.05F, 0.0F, 0.0F));
    llama_sampler_chain_add(sampler, llama_sampler_init_greedy());
    std::string out;
    char piece[256];
    for (int32_t i = 0; i < budget; ++i) {
      llama_token token = llama_sampler_sample(sampler, loaded->context, -1);
      if (llama_vocab_is_eog(vocab, token)) break;
      int32_t n = llama_token_to_piece(vocab, token, piece, sizeof(piece), 0, false);
      if (n > 0) out.append(piece, static_cast<size_t>(n));
      if (llama_decode(loaded->context, llama_batch_get_one(&token, 1)) != 0) throw std::runtime_error("Couldn't translate");
    }
    llama_sampler_free(sampler);
    jbyteArray result = env->NewByteArray(static_cast<jsize>(out.size()));
    env->SetByteArrayRegion(result, 0, static_cast<jsize>(out.size()), reinterpret_cast<const jbyte *>(out.data()));
    return result;
  } catch (const std::exception &e) {
    if (sampler != nullptr) llama_sampler_free(sampler);
    throw_java(env, e.what());
    return nullptr;
  }
}

}  // extern "C"
