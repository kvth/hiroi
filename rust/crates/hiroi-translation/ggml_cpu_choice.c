// ggml's CPU backend twice in one program (CMakeLists.txt, HIROI_GGML_V3): build.rs links two
// copies, one for x86-64 with AVX and F16C, one for x86-64-v3 (AVX2, FMA, F16C, BMI2), every
// symbol of each made local but its registration, renamed. ggml asks for the CPU backend by
// ggml_backend_cpu_reg(), which is this: the copy chosen before llama.cpp starts.

#include "ggml-backend.h"

ggml_backend_reg_t hiroi_ggml_backend_cpu_reg_base(void);
ggml_backend_reg_t hiroi_ggml_backend_cpu_reg_v3(void);

static int use_v3;

// Before hiroi_llm_init: nonzero for the x86-64-v3 copy (the processor has what it needs)
void hiroi_llm_use_x86_64_v3(int on) { use_v3 = on; }

ggml_backend_reg_t ggml_backend_cpu_reg(void) {
  return use_v3 ? hiroi_ggml_backend_cpu_reg_v3() : hiroi_ggml_backend_cpu_reg_base();
}
