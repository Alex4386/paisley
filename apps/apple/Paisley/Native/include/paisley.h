/* Paisley's native library (apps/apple/Paisley/Native): next to the emulator's C API (wince/ffi/include/wince.h)
 * it provides what the browser host gets from the web platform. */
#ifndef PAISLEY_H
#define PAISLEY_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* -- Archives (zip, 7z, tar, tar.gz) -------------------------------------------------------------------------- */

/* Extracted bytes so far and the total (0 = unknown). */
typedef void (*CenProgressFn)(void *user, uint64_t done, uint64_t total);

/* Extracts the archive at archive_path into the folder dest_dir (created if needed), writing at most max_bytes
 * (0 = no limit: zip and 7z fail before writing anything when their size is over it). Entry names that would leave
 * dest_dir are skipped. Returns 1, or 0 with a NUL-terminated message in err. */
int32_t paisley_archive_extract(const char *archive_path, const char *dest_dir, uint64_t max_bytes, CenProgressFn progress,
                            void *user, char *err, size_t err_cap);

/* -- Device profiles ------------------------------------------------------------------------------------------- */

/* Reads a device profile with the emulator's own parser (wince_hle::device_profile). json: the profile document
 * (a profile script's default export as JSON); base_dir: the profile file's folder (hostDir and host DLL "path"s are
 * relative to it). Writes UTF-8 JSON {"name","screenWidth","screenHeight","mounts":[{"cePath","hostDir" (absolute) |
 * null,"url"|null}],"autorun":{"exe","args"}|null,"config":<document for wce_emu_new, host DLL paths inlined>} and
 * returns its length (copied only if it fits in cap), or -1 with a message in err. */
int32_t paisley_profile_load(const uint8_t *json, size_t len, const char *base_dir, uint8_t *out, size_t cap, char *err,
                         size_t err_cap);

/* -- WebAssembly host DLL plugins ----------------------------------------------------------------------------- */

typedef struct CenWasmPlugin CenWasmPlugin;
typedef void (*CenLogFn)(void *user, const char *text, size_t len);

/* Compiles and instantiates a plugin module. name: the DLL's file name (for log lines); data: the entry's "data"
 * as UTF-8 (what data_size / data_read return). Returns NULL with a message in err on failure. */
CenWasmPlugin *paisley_wasm_new(const uint8_t *module, size_t module_len, const char *name, const uint8_t *data,
                            size_t data_len, CenLogFn log, void *user, char *err, size_t err_cap);

/* The exported function names as a UTF-8 JSON array: returns the length needed (copied only if it fits), -1 on
 * error. */
int32_t paisley_wasm_exports(const CenWasmPlugin *plugin, uint8_t *out, size_t cap);

/* Runs an export with WCE_HOST_CALL_ARGS argument words; writes out[0] (and out[1]) and returns WCE_HOST_CALL_*.
 * Call it from inside a host_call callback: the plugin reaches guest memory through wce_guest_read/write. */
int32_t paisley_wasm_call(CenWasmPlugin *plugin, const char *name, size_t name_len, const uint32_t *args, uint32_t *out);

void paisley_wasm_free(CenWasmPlugin *plugin);

/* -- Emulator configs ---------------------------------------------------------------------------------------- */

/* Checks an emulator config (wince.h's EmulatorConfig JSON) with the emulator's own parser. Returns 1 if valid; else 0
 * with a NUL-terminated reason in err. */
int32_t paisley_config_check(const uint8_t *json, size_t len, char *err, size_t err_cap);

#ifdef __cplusplus
}
#endif

#endif /* PAISLEY_H */
