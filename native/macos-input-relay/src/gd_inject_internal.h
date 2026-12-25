// SPDX-License-Identifier: MIT
// gd_inject_internal.h — shared helpers for probe injection paths.

#ifndef GD_INJECT_INTERNAL_H
#define GD_INJECT_INTERNAL_H

#include "gd_inject.h"

CGEventSourceRef gd_inj_source(int kind);
void gd_inj_apply_fields(CGEventRef ev, const gd_inject_spec *s);
CGEventRef gd_inj_make_key(const gd_inject_spec *s, int down);
CGEventRef gd_inj_make_mouse(const gd_inject_spec *s, int32_t type);
CGEventRef gd_inj_make_scroll(const gd_inject_spec *s);
int gd_inj_post(const gd_inject_spec *s, CGEventRef ev, int post_location);
void gd_inj_set_error(gd_inject_result *r, const char *status, const char *detail);
void gd_inj_set_unavailable(gd_inject_result *r, const char *detail);
int gd_inj_run_vhid(const gd_inject_spec *s, gd_inject_result *r);
int gd_inj_run_skylight(const gd_inject_spec *s, gd_inject_result *r);
int gd_inj_run_slps(const gd_inject_spec *s, gd_inject_result *r);

#endif // GD_INJECT_INTERNAL_H
