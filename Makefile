# AIQuota — Rust core CLI + Go menu bar app (cgo Objective-C bridge) + TypeScript panel
PREFIX   ?= $(HOME)/.local
CLI_DIR  ?= $(HOME)/.minimax/aiQuota/bin
APP      = build/AIQuota.app
CARGO    ?= cargo
BUN      ?= bun
GO       ?= go

.PHONY: build cli panel bundle install test test-rust typecheck clean

build: cli panel bundle

cli:
	cd rust && $(CARGO) build --release

panel:
	cd app && $(BUN) run build

bundle: cli panel
	cd app && $(GO) build -o ../build/AIQuota .
	rm -rf $(APP)
	mkdir -p $(APP)/Contents/MacOS $(APP)/Contents/Resources
	cp build/AIQuota $(APP)/Contents/MacOS/AIQuota
	cp rust/target/release/aiquota-cli $(APP)/Contents/MacOS/aiquota-cli
	cp Info.plist $(APP)/Contents/Info.plist
	printf 'APPL????' > $(APP)/Contents/PkgInfo
	codesign --force --sign - --timestamp=none $(APP)
	@echo "✅ 构建完成: $(APP)"

install: build
	mkdir -p $(CLI_DIR)
	cp rust/target/release/aiquota-cli $(CLI_DIR)/aiquota-cli
	@echo "✅ CLI 已安装到 $(CLI_DIR)/aiquota-cli"

test: test-rust
test-rust:
	cd rust && $(CARGO) test

typecheck:
	cd app && ./node_modules/.bin/tsc --noEmit

clean:
	cd rust && $(CARGO) clean
	rm -rf build app/node_modules
