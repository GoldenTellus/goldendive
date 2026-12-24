SHELL := /bin/sh
BIN := .build/debug/GoldendiveNative

.PHONY: build release test smoke clean

build:
	swift build

release:
	swift build -c release

test:
	swift test

smoke: build
	python3 scripts/smoke.py $(BIN)

clean:
	swift package clean
	rm -rf .build
