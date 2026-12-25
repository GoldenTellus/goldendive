# SPDX-License-Identifier: MIT
# macos-input-relay build/test (arm64 macOS 14+).
# Ported/adapted from Skypro v0.0.6 (155208f) core tap/relay logic.
# Modifications Copyright (c) 2026 goldendive contributors.

CC        := /usr/bin/clang
ARCH      ?= arm64
MIN_MACOS ?= 14.0
BUILD     := .build
CFLAGS    := -arch $(ARCH) -mmacosx-version-min=$(MIN_MACOS) -O2 -Wall -Wextra -Werror \
             -Iinclude -I../vhid-bridge/include -Isrc
OBJCFLAGS := $(CFLAGS) -fblocks
LDFLAGS   := -framework CoreGraphics -framework Foundation -framework Security \
             -framework IOKit -framework AppKit -lobjc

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
PROBE_BIN := $(BUILD)/macos-input-probe
TEST_BINS := $(BUILD)/test_filter_classify $(BUILD)/test_tap_order \
             $(BUILD)/test_relay_queue $(BUILD)/test_f42_lease \
             $(BUILD)/test_offline_cases

.PHONY: all build test unit-test clean

all: build

build: $(PROBE_BIN)

$(BUILD):
	@mkdir -p $(BUILD)

$(PROBE_BIN): $(CORE_SRCS) $(RUNTIME_SRCS) $(PROBE_C_SRCS) $(PROBE_M_SRCS) \
              $(wildcard include/*.h src/*.h) | $(BUILD)
	$(CC) $(CFLAGS) -c $(CORE_SRCS) $(RUNTIME_SRCS) $(PROBE_C_SRCS)
	$(CC) $(OBJCFLAGS) -c $(PROBE_M_SRCS)
	mv *.o $(BUILD)/
	$(CC) $(CFLAGS) $(BUILD)/*.o $(LDFLAGS) -o $@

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

unit-test: $(TEST_BINS)
	@set -e; for t in $(TEST_BINS); do echo "== $$t"; $$t; done
	@echo "ALL C UNIT TESTS PASSED"

test: build unit-test
	python3 tests/test_probe_cli.py $(PROBE_BIN)
	python3 tests/test_vhid_client_mock.py $(PROBE_BIN)
	@echo "ALL PROBE TESTS PASSED"

clean:
	rm -rf $(BUILD) *.o
