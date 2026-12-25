// SPDX-License-Identifier: MIT
// gd_vhid_internal.h — internal helpers shared by vhid client modules.

#ifndef GD_VHID_INTERNAL_H
#define GD_VHID_INTERNAL_H

#include "goldendive_vhid_proto.h"

#include <stddef.h>
#include <stdint.h>

#define GD_VHID_PATH_MAX_BYTES 1024

int gd_vhid_read_private_file(const char *path, char *out, size_t cap, int max_bytes);
int gd_vhid_load_token(const char *token_file, uint8_t out[SD_BRIDGE_AUTH_TOKEN_BYTES]);

#endif // GD_VHID_INTERNAL_H
