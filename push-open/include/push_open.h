// push-open: the C ABI of the iOS notification extension's game push open
// (referee-game-push design D11). Used as the extension's bridging header.
#ifndef PUSH_OPEN_H
#define PUSH_OPEN_H

#include <stdint.h>

#define VYAJENA_PUSH_OK 0
#define VYAJENA_PUSH_BAD_ARGUMENT 1
#define VYAJENA_PUSH_UNKNOWN_KEY 2
#define VYAJENA_PUSH_NOT_OPENED 3
#define VYAJENA_PUSH_KEYCHAIN 4

typedef struct {
  // 1 your turn, 2 new move, 3 game over.
  int32_t kind;
  uint32_t group_id_len;
  uint8_t group_id[64];
  // NUL-terminated UTF-8, at most 64 bytes.
  char room[65];
} VyajenaGamePush;

// Opens the push with base64url key id `k` and ciphertext `e`, the key read from
// the shared keychain group. Writes `out` only on VYAJENA_PUSH_OK.
int32_t vyajena_open_game_push(const char *k, const char *e, VyajenaGamePush *out);

#endif
