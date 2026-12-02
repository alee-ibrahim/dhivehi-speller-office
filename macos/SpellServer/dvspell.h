// C ABI of macos/dvspell-ffi (Rust). UTF-16 text; offsets in UTF-16 units.
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

void dvs_init(void);
size_t dvs_load_words(const uint8_t *path, size_t path_len);
void dvs_learn(const uint16_t *word, size_t len, bool learn);
size_t dvs_issues(const uint16_t *text, size_t len, uint32_t *out, size_t max);
size_t dvs_suggest(const uint16_t *word, size_t len, uint16_t *buf, size_t cap);
