// SPDX-License-Identifier: MIT
// gd_vhid_client.h — GoldendiveHIDBridge client (manifest endpoint/token,
// AUTH-first 76/32-byte IPC) for the input-relay probe and relay runtime.
//
// Wire ABI is defined in ../vhid-bridge/include/goldendive_vhid_proto.h.
// Modifications Copyright (c) 2026 goldendive contributors.

#ifndef GD_VHID_CLIENT_H
#define GD_VHID_CLIENT_H

#include "goldendive_vhid_proto.h"

#include <stddef.h>
#include <stdint.h>

#define GD_VHID_MANIFEST_DEFAULT "/Library/Preferences/com.goldendive.app.plist"

typedef struct {
    int fd;
    int authenticated;
    char sock_path[128];
    uint8_t token[SD_BRIDGE_AUTH_TOKEN_BYTES];
    SDBridgeReply last_reply;
} gd_vhid_client;

// Read SDInstallEndpointFile / SDInstallTokenFile from the install manifest.
// Returns 0 on success. Paths are copied verbatim (validated on open).
int gd_vhid_manifest_paths(const char *manifest_path,
                           char *endpoint_file, size_t endpoint_cap,
                           char *token_file, size_t token_cap);

// Open + authenticate a bridge connection. `allow_same_uid` is only for local
// mock-socket tests; production requires the root LaunchDaemon peer uid.
// If `override_endpoint_file` is non-NULL it is used instead of the manifest.
int gd_vhid_client_open(gd_vhid_client *c, const char *manifest_path,
                        const char *override_endpoint_file,
                        const char *override_token_file, int allow_same_uid);

// Send one request (AUTH must already have succeeded) and read the reply.
int gd_vhid_client_request(gd_vhid_client *c, const SDBridgeRequest *req,
                           SDBridgeReply *out_reply);

int gd_vhid_client_status(gd_vhid_client *c, SDBridgeReply *out_reply);
int gd_vhid_client_pointing(gd_vhid_client *c, uint32_t buttons, int8_t dx,
                            int8_t dy, int8_t wheel_y, int8_t wheel_x,
                            SDBridgeReply *out_reply);
int gd_vhid_client_keyboard(gd_vhid_client *c, uint8_t modifiers,
                            const uint8_t keys6[6], SDBridgeReply *out_reply);
int gd_vhid_client_reset(gd_vhid_client *c, SDBridgeReply *out_reply);
void gd_vhid_client_close(gd_vhid_client *c);

#endif // GD_VHID_CLIENT_H
