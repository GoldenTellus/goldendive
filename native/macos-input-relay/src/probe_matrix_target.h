// SPDX-License-Identifier: MIT
// probe_matrix_target.h — disposable target spawn/window discovery for matrix.

#ifndef GD_PROBE_MATRIX_TARGET_H
#define GD_PROBE_MATRIX_TARGET_H

#include "probe_matrix.h"

int matrix_prepare_target(matrix_ctx *ctx);
void matrix_cleanup_target(matrix_ctx *ctx);

#endif // GD_PROBE_MATRIX_TARGET_H
