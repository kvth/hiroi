// Hiroi's Llm (translation/Llm.kt): LFM2 run by llama.cpp through llm_c.cpp (hiroi_translation.h),
// one text or several at once. Texts go in and out as UTF-8 bytes, as Java's own "modified UTF-8"
// would garble characters outside the BMP (𠮷).

#include <jni.h>

#include <string>
#include <vector>

#include "hiroi_translation.h"

namespace {

constexpr size_t ERROR_SIZE = 512;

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

jbyteArray array_of(JNIEnv *env, const std::string &bytes) {
  jbyteArray array = env->NewByteArray(static_cast<jsize>(bytes.size()));
  if (array != nullptr) env->SetByteArrayRegion(array, 0, static_cast<jsize>(bytes.size()), reinterpret_cast<const jbyte *>(bytes.data()));
  return array;
}

int append(void *user, const char *piece, size_t length) {
  static_cast<std::string *>(user)->append(piece, length);
  return 0;
}

// `bytes` up to its last whole character: a token may end within one
std::string whole(const std::string &bytes) {
  size_t start = bytes.size();
  while (start > 0 && bytes.size() - start < 4) {
    auto byte = static_cast<unsigned char>(bytes[--start]);
    if ((byte & 0xC0) == 0x80) continue;
    size_t length = byte < 0x80 ? 1 : byte < 0xE0 ? 2 : byte < 0xF0 ? 3 : 4;
    return bytes.substr(0, start + length <= bytes.size() ? bytes.size() : start);
  }
  return bytes;
}

// generateEach's texts, asked of Kotlin's Feed as there's room, and their answers as they grow,
// each handed back to it as it comes where it's waited for, and when it's complete
struct Each {
  JNIEnv *env;
  jobject feed;
  jmethodID next;
  jmethodID waited;
  jmethodID grown;
  jmethodID done;
  std::string text;
  std::vector<std::string> answers;
};

int next_of(void *user, int only_waited, const char **text, size_t *length) {
  auto *each = static_cast<Each *>(user);
  JNIEnv *env = each->env;
  if (env->ExceptionCheck()) return 0;
  auto bytes = static_cast<jbyteArray>(env->CallObjectMethod(each->feed, each->next, static_cast<jboolean>(only_waited != 0)));
  if (env->ExceptionCheck() || bytes == nullptr) return 0;
  each->text = bytes_of(env, bytes);
  env->DeleteLocalRef(bytes);
  each->answers.emplace_back();
  *text = each->text.data();
  *length = each->text.size();
  return 1;
}

int waited_of(void *user, size_t index) {
  auto *each = static_cast<Each *>(user);
  if (each->env->ExceptionCheck()) return 1;
  return each->env->CallBooleanMethod(each->feed, each->waited, static_cast<jint>(index)) ? 1 : 0;
}

int append_of(void *user, size_t index, const char *piece, size_t length) {
  auto *each = static_cast<Each *>(user);
  each->answers[index].append(piece, length);
  if (waited_of(user, index) == 0 || each->env->ExceptionCheck()) return 0;
  jbyteArray answer = array_of(each->env, whole(each->answers[index]));
  if (answer == nullptr) return 0;
  each->env->CallVoidMethod(each->feed, each->grown, static_cast<jint>(index), answer);
  each->env->DeleteLocalRef(answer);
  return 0;
}

int end_of(void *user, size_t index, const char *error) {
  auto *each = static_cast<Each *>(user);
  JNIEnv *env = each->env;
  if (env->ExceptionCheck()) return 1;
  jbyteArray answer = error == nullptr ? array_of(env, each->answers[index]) : nullptr;
  jstring why = error == nullptr ? nullptr : env->NewStringUTF(error);
  jboolean more = env->CallBooleanMethod(each->feed, each->done, static_cast<jint>(index), answer, why);
  if (answer != nullptr) env->DeleteLocalRef(answer);
  if (why != nullptr) env->DeleteLocalRef(why);
  std::string().swap(each->answers[index]);
  // An exception in Kotlin stops them all, and is thrown once back there
  return env->ExceptionCheck() || !more ? 1 : 0;
}

}  // namespace

extern "C" {

// The model at offset in the file fd is open on: in the APK, where it's stored uncompressed. Mapped
// into memory where its data is aligned as llama.cpp maps it (32 bytes), else read into it.
JNIEXPORT jlong JNICALL Java_io_github_kvth_hiroi_translation_Llm_load(JNIEnv *env, jobject, jint fd, jlong offset, jint threads, jint at_once) {
  hiroi_llm_init(nullptr);
  char error[ERROR_SIZE] = {};
  hiroi_llm *llm = hiroi_llm_load_fd(fd, offset, threads, at_once, error, sizeof error);
  if (llm == nullptr) throw_java(env, error);
  return reinterpret_cast<jlong>(llm);
}

// The model's answer to system (LFM2-ENJP-MT's "Translate to English." or "Translate to Japanese.")
// and text, greedily, as Liquid's own settings but without chance: the same text, the same
// translation. At most max_tokens tokens.
JNIEXPORT jbyteArray JNICALL Java_io_github_kvth_hiroi_translation_Llm_generate(
    JNIEnv *env, jobject, jlong handle, jbyteArray system, jbyteArray text, jint max_tokens) {
  std::string system_text = bytes_of(env, system);
  std::string user_text = bytes_of(env, text);
  std::string out;
  char error[ERROR_SIZE] = {};
  if (hiroi_llm_generate(reinterpret_cast<hiroi_llm *>(handle), system_text.data(), system_text.size(), user_text.data(),
                         user_text.size(), max_tokens, append, &out, error, sizeof error) != 0) {
    throw_java(env, error);
    return nullptr;
  }
  return array_of(env, out);
}

// The answers to system and each text feed.next(onlyWaited) gives (null for none now), as generate's,
// up to load's at_once at a time: next is asked whenever there's room for a text, so one it has later
// joins those being translated. While feed.waited(index) is true of any, the others stand still;
// feed.grown(index, answer) with the answer so far of one that's waited for. feed.done(index, answer,
// null) as each one is complete (numbered in the order they were given), feed.done(index, null, why)
// for one that can't be; done returning false stops them all. Returns once next has none and every
// text is done.
JNIEXPORT void JNICALL Java_io_github_kvth_hiroi_translation_Llm_generateEach(
    JNIEnv *env, jobject, jlong handle, jbyteArray system, jint max_tokens, jobject feed) {
  std::string system_text = bytes_of(env, system);
  jclass type = env->GetObjectClass(feed);
  jmethodID next = env->GetMethodID(type, "next", "(Z)[B");
  jmethodID waited = next == nullptr ? nullptr : env->GetMethodID(type, "waited", "(I)Z");
  jmethodID grown = waited == nullptr ? nullptr : env->GetMethodID(type, "grown", "(I[B)V");
  jmethodID done = grown == nullptr ? nullptr : env->GetMethodID(type, "done", "(I[BLjava/lang/String;)Z");
  env->DeleteLocalRef(type);
  if (done == nullptr) return;
  Each each{env, feed, next, waited, grown, done, {}, {}};
  char error[ERROR_SIZE] = {};
  if (hiroi_llm_generate_each(reinterpret_cast<hiroi_llm *>(handle), system_text.data(), system_text.size(), max_tokens,
                              next_of, waited_of, append_of, end_of, &each, error, sizeof error) != 0 &&
      !env->ExceptionCheck()) {
    throw_java(env, error);
  }
}

}  // extern "C"
