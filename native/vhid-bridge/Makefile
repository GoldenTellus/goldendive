# SPDX-License-Identifier: MIT
# GoldendiveHIDBridge build (arm64, macOS 14+). No third-party dependencies.
#
# Ported/adapted from Skypro v0.0.6 (155208f) Makefile/build.sh bridge stanza.
# Copyright (c) 2026 tu95 — MIT License; see LICENSES/Skypro-MIT.txt.
# Modifications Copyright (c) 2026 goldendive contributors.

CC        := /usr/bin/clang
ARCH      ?= arm64
MIN_MACOS ?= 14.0
BIN       ?= .build/GoldendiveHIDBridge
SOURCES   := $(sort $(wildcard src/*.c))
CFLAGS    := -arch $(ARCH) -mmacosx-version-min=$(MIN_MACOS) -O3 -Wall -Wextra \
             -Iinclude -Isrc
LDFLAGS   :=

.PHONY: all log clean

all: $(BIN)

$(BIN): $(SOURCES) $(wildcard include/*.h src/*.h)
	@mkdir -p "$(dir $(BIN))"
	$(CC) $(CFLAGS) $(SOURCES) $(LDFLAGS) -o "$(BIN)"

# Compile with an explicit extra log path for ad-hoc local inspection.
log: $(BIN)
	@echo "bridge built: $(BIN)"

clean:
	rm -rf .build
