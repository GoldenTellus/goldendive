# SPDX-License-Identifier: MIT
# macos-input-relay build/test (arm64 macOS 14+).
# Ported/adapted from Skypro v0.0.6 (155208f) core tap/relay logic.
# Modifications Copyright (c) 2026 goldendive contributors.

CC        := /usr/bin/clang
AR        ?= /usr/bin/ar
ARCH      ?= arm64
MIN_MACOS ?= 14.0
BUILD     := .build
CFLAGS    := -arch $(ARCH) -mmacosx-version-min=$(MIN_MACOS) -O2 -Wall -Wextra -Werror \
             -Iinclude -I../vhid-bridge/include -Isrc
OBJCFLAGS := $(CFLAGS) -fblocks
LDFLAGS   := -framework CoreGraphics -framework Foundation -framework Security \
             -framework IOKit -framework AppKit -lobjc
WORKER_LDFLAGS := -framework CoreGraphics -framework Foundation -framework Security \
                  -framework IOKit -framework ApplicationServices -framework Carbon

HEADERS   := $(wildcard include/*.h src/*.h)
CORE_SRCS := src/gd_input_filter.c src/gd_shape.c src/gd_tap_order.c \
             src/gd_relay_queue.c src/gd_f42_tunnel.c src/gd_lease.c \
             src/gd_ime_cache.c src/gd_degraded.c src/gd_compat.c
RUNTIME_SRCS := src/gd_sender_identity.c src/gd_vhid_client.c src/gd_vhid_paths.c \
                src/gd_event_tap.c src/gd_event_tap_own.c src/gd_skylight.c src/gd_inject.c src/gd_inject_vhid.c
PROBE_C_SRCS := src/probe_common.c src/probe_status.c src/probe_classify.c \
                src/probe_observe.c src/probe_inject_cli.c src/probe_matrix.c \
                src/probe_matrix_util.c src/probe_matrix_offline.c src/probe_matrix_security.c \
                src/probe_matrix_exec.c src/probe_matrix_target.c src/probe_main.c
PROBE_M_SRCS := src/probe_target.m

ACTIVE_CORE_SRCS := src/gd_cursor.c src/gd_force_lock.c src/gd_same_window.c \
                    src/gd_dev_learn.c src/gd_safety_policy.c src/gd_audit.c \
                    src/gd_active.c src/gd_active_policy.c src/gd_active_tick.c \
                    src/gd_active_emit.c src/gd_active_enqueue.c
ACTIVE_RUNTIME_SRCS := src/gd_bridge_client.c src/gd_dry_sink.c \
                       src/gd_event_extract.c src/gd_runtime.c \
                       src/gd_runtime_query.c src/gd_active_taps.c \
                       src/gd_active_taps_order.c src/gd_active_run.c \
                       src/gd_control.c src/gd_status.c \
                       src/gd_worker_common.c src/gd_worker_parse.c \
                       src/gd_worker_spec.c src/gd_worker_policy.c \
                       src/gd_worker_control.c src/gd_worker_status.c \
                       src/gd_worker_sim.c src/gd_worker_live.c \
                       src/gd_worker_main.c
WORKER_SRCS := $(CORE_SRCS) $(ACTIVE_CORE_SRCS) $(ACTIVE_RUNTIME_SRCS) \
               src/gd_sender_identity.c src/gd_vhid_client.c src/gd_vhid_paths.c \
               src/gd_event_tap.c src/gd_event_tap_own.c

PROBE_BIN  := $(BUILD)/macos-input-probe
WORKER_BIN := $(BUILD)/macos-input-relay-worker
WORKER_LIB := $(BUILD)/libGoldendiveWorker.a
PROBE_OBJDIR  := $(BUILD)/probe-obj
WORKER_OBJDIR := $(BUILD)/worker-obj
WORKER_LIB_OBJDIR := $(BUILD)/worker-lib-obj
TEST_BINS := $(BUILD)/test_filter_classify $(BUILD)/test_tap_order \
             $(BUILD)/test_relay_queue $(BUILD)/test_f42_lease \
             $(BUILD)/test_offline_cases $(BUILD)/test_active_policy \
             $(BUILD)/test_active_engine

.PHONY: all build worker worker-lib test unit-test clean

all: build

build: $(PROBE_BIN) $(WORKER_BIN)

worker: $(WORKER_BIN)

worker-lib: $(WORKER_LIB)

$(BUILD):
	@mkdir -p $(BUILD)

$(PROBE_BIN): $(CORE_SRCS) $(RUNTIME_SRCS) $(PROBE_C_SRCS) $(PROBE_M_SRCS) \
              $(HEADERS) | $(BUILD)
	@rm -rf $(PROBE_OBJDIR) && mkdir -p $(PROBE_OBJDIR)
	@for f in $(CORE_SRCS) $(RUNTIME_SRCS) $(PROBE_C_SRCS); do \
	  o=$(PROBE_OBJDIR)/$$(basename $$f .c).o; \
	  echo "  CC $$f"; $(CC) $(CFLAGS) -c $$f -o $$o || exit 1; \
	done
	@for f in $(PROBE_M_SRCS); do \
	  o=$(PROBE_OBJDIR)/$$(basename $$f .m).o; \
	  echo "  CC $$f"; $(CC) $(OBJCFLAGS) -c $$f -o $$o || exit 1; \
	done
	$(CC) $(CFLAGS) $(PROBE_OBJDIR)/*.o $(LDFLAGS) -o $@

$(WORKER_BIN): $(WORKER_SRCS) $(HEADERS) | $(BUILD)
	@rm -rf $(WORKER_OBJDIR) && mkdir -p $(WORKER_OBJDIR)
	@for f in $(WORKER_SRCS); do \
	  o=$(WORKER_OBJDIR)/$$(basename $$f .c).o; \
	  echo "  CC $$f"; $(CC) $(CFLAGS) -c $$f -o $$o || exit 1; \
	done
	$(CC) $(CFLAGS) $(WORKER_OBJDIR)/*.o $(WORKER_LDFLAGS) -o $@

# Static library for embedding the worker CLI in the single-binary app.
# gd_worker_main.c is compiled with -DGD_WORKER_NO_MAIN so only
# gd_worker_entry_main() is exported and no second main symbol is linked.
$(WORKER_LIB): $(WORKER_SRCS) $(HEADERS) | $(BUILD)
	@rm -rf $(WORKER_LIB_OBJDIR) && mkdir -p $(WORKER_LIB_OBJDIR)
	@for f in $(WORKER_SRCS); do \
	  o=$(WORKER_LIB_OBJDIR)/$$(basename $$f .c).o; \
	  echo "  CC $$f"; $(CC) $(CFLAGS) -DGD_WORKER_NO_MAIN -c $$f -o $$o || exit 1; \
	done
	$(AR) rcs $@ $(WORKER_LIB_OBJDIR)/*.o

$(BUILD)/test_filter_classify: tests/test_filter_classify.c $(CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_filter_classify.c $(CORE_SRCS) -framework CoreGraphics -o $@

$(BUILD)/test_tap_order: tests/test_tap_order.c $(CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_tap_order.c $(CORE_SRCS) -framework CoreGraphics -o $@

$(BUILD)/test_relay_queue: tests/test_relay_queue.c $(CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_relay_queue.c $(CORE_SRCS) -framework CoreGraphics -o $@

$(BUILD)/test_f42_lease: tests/test_f42_lease.c $(CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_f42_lease.c $(CORE_SRCS) -framework CoreGraphics -o $@

$(BUILD)/test_offline_cases: tests/test_offline_cases.c $(CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_offline_cases.c $(CORE_SRCS) -framework CoreGraphics -o $@

$(BUILD)/test_active_policy: tests/test_active_policy.c $(CORE_SRCS) $(ACTIVE_CORE_SRCS) src/gd_control.c src/gd_worker_policy.c $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_active_policy.c $(CORE_SRCS) $(ACTIVE_CORE_SRCS) src/gd_control.c src/gd_worker_policy.c -framework CoreGraphics -o $@

$(BUILD)/test_active_engine: tests/test_active_engine.c $(CORE_SRCS) $(ACTIVE_CORE_SRCS) $(HEADERS) | $(BUILD)
	$(CC) $(CFLAGS) tests/test_active_engine.c $(CORE_SRCS) $(ACTIVE_CORE_SRCS) -framework CoreGraphics -o $@

unit-test: $(TEST_BINS)
	@set -e; for t in $(TEST_BINS); do echo "== $$t"; $$t; done
	@echo "ALL C UNIT TESTS PASSED"

test: build unit-test
	python3 tests/test_probe_cli.py $(PROBE_BIN)
	python3 tests/test_vhid_client_mock.py $(PROBE_BIN)
	python3 tests/test_worker_cli.py $(WORKER_BIN)
	@echo "ALL PROBE + WORKER TESTS PASSED"

clean:
	rm -rf $(BUILD) *.o
