PREFIX ?= $(HOME)/.local
BINARY := .build/desktop-control-mcp
ARCH := $(shell uname -m)

.PHONY: build test install
build: $(BINARY)

$(BINARY): Sources/main.swift
	mkdir -p .build
	xcrun swiftc -O -target $(ARCH)-apple-macosx14.0 -module-cache-path .build/modules $< -o $@

test: build
	python3 Tests/smoke.py $(BINARY)

install: build
	mkdir -p "$(PREFIX)/bin"
	install -m 755 $(BINARY) "$(PREFIX)/bin/desktop-control-mcp"
