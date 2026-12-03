.DEFAULT_GOAL := help

GPUI_DIR := apps/macos-gpui
GPUI_MANIFEST := $(GPUI_DIR)/Cargo.toml
GPUI_PKG := dbx-gpui-app
GPUI_BIN := DBX
GPUI_CRATES := -p dbx-gpui-ui -p dbx-gpui-grid -p dbx-gpui-app
GPUI_APP_NAME := DBX
GPUI_BUNDLE_ID := com.dbx.app
GPUI_ICON := src-tauri/icons/icon.icns

.PHONY: help dev build package package-fast app install-app install-app-fast check check-rust test audit clean db db-list db-verify db-down db-reset db-check

export DB
export DB_VERSION
export DB_BIND_ADDRESS
export DB_PORT
export DB_PASSWORD
export FOLLOW
export CONFIRM

define bundle_gpui_app
	@PROFILE_DIR="$(1)"; \
	BIN_PATH="$(GPUI_DIR)/target/$$PROFILE_DIR/$(GPUI_BIN)"; \
	APP_DIR="$(GPUI_DIR)/target/$$PROFILE_DIR/bundle/macos/$(GPUI_APP_NAME).app"; \
	if [ ! -f "$$BIN_PATH" ]; then \
		echo "Error: $$BIN_PATH not found."; \
		exit 1; \
	fi; \
	rm -rf "$$APP_DIR"; \
	mkdir -p "$$APP_DIR/Contents/MacOS" "$$APP_DIR/Contents/Resources"; \
	cp "$$BIN_PATH" "$$APP_DIR/Contents/MacOS/$(GPUI_APP_NAME)"; \
	chmod +x "$$APP_DIR/Contents/MacOS/$(GPUI_APP_NAME)"; \
	if [ -f "$(GPUI_ICON)" ]; then \
		cp "$(GPUI_ICON)" "$$APP_DIR/Contents/Resources/icon.icns"; \
	fi; \
	printf '%s\n' \
		'<?xml version="1.0" encoding="UTF-8"?>' \
		'<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">' \
		'<plist version="1.0">' \
		'<dict>' \
		'  <key>CFBundleName</key>' \
		'  <string>$(GPUI_APP_NAME)</string>' \
		'  <key>CFBundleDisplayName</key>' \
		'  <string>$(GPUI_APP_NAME)</string>' \
		'  <key>CFBundleIdentifier</key>' \
		'  <string>$(GPUI_BUNDLE_ID)</string>' \
		'  <key>CFBundleExecutable</key>' \
		'  <string>$(GPUI_APP_NAME)</string>' \
		'  <key>CFBundlePackageType</key>' \
		'  <string>APPL</string>' \
		'  <key>CFBundleIconFile</key>' \
		'  <string>icon.icns</string>' \
		'  <key>CFBundleShortVersionString</key>' \
		'  <string>0.6.75</string>' \
		'  <key>CFBundleVersion</key>' \
		'  <string>0.6.75</string>' \
		'  <key>LSMinimumSystemVersion</key>' \
		'  <string>12.0</string>' \
		'  <key>NSHighResolutionCapable</key>' \
		'  <true/>' \
		'</dict>' \
		'</plist>' > "$$APP_DIR/Contents/Info.plist"; \
	codesign --force --deep --sign - "$$APP_DIR" >/dev/null 2>&1 || true; \
	echo "Bundled $$APP_DIR"
endef

help:
	@printf '%s\n' 'DBX (Native macOS GPUI, Local-Only) Makefile Commands:'
	@printf '%s\n' ''
	@printf '%s\n' 'Daily Use:'
	@printf '  %-24s %s\n' 'make dev' 'Launch native macOS GPUI app in dev mode'
	@printf '  %-24s %s\n' 'make build' 'Build release GPUI binary'
	@printf '  %-24s %s\n' 'make package' 'Build release macOS app bundle (DBX.app)'
	@printf '  %-24s %s\n' 'make package-fast' 'Build fast local macOS app bundle (release-local profile)'
	@printf '  %-24s %s\n' 'make app' 'Alias for make package'
	@printf '  %-24s %s\n' 'make install-app' 'Build release DBX.app and install to /Applications/DBX.app'
	@printf '  %-24s %s\n' 'make install-app-fast' 'Build fast local DBX.app (release-local) and install to /Applications/DBX.app'
	@printf '%s\n' ''
	@printf '%s\n' 'Checks & Security:'
	@printf '  %-24s %s\n' 'make check' 'Run GPUI Rust check + unit tests'
	@printf '  %-24s %s\n' 'make check-rust' 'Fast Rust check across GPUI workspace'
	@printf '  %-24s %s\n' 'make test' 'Run GPUI crate unit tests'
	@printf '  %-24s %s\n' 'make audit' 'Verify zero third-party URLs/beacons in GPUI & core sources'
	@printf '%s\n' ''
	@printf '%s\n' 'Cleanup:'
	@printf '  %-24s %s\n' 'make clean' 'Remove GPUI Rust target/ build artifacts'
	@printf '%s\n' ''
	@printf '%s\n' 'Local Docker Test Databases:'
	@printf '  %-24s %s\n' 'make db-list' 'List available local DB test recipes'
	@printf '  %-24s %s\n' 'make db DB=postgres@16' 'Start a local test DB and print connection info'
	@printf '  %-24s %s\n' 'make db-verify DB=...' 'Start and run smoke checks on a local test DB'
	@printf '  %-24s %s\n' 'make db-down DB=...' 'Stop a local test DB container'
	@printf '  %-24s %s\n' 'make db-reset DB=... CONFIRM=1' 'Delete a local test DB container and data'

dev:
	cargo run --manifest-path $(GPUI_MANIFEST) -p $(GPUI_PKG) --bin $(GPUI_BIN)

build:
	cargo build --manifest-path $(GPUI_MANIFEST) -p $(GPUI_PKG) --bin $(GPUI_BIN) --release

package:
	caffeinate -i cargo build --manifest-path $(GPUI_MANIFEST) -p $(GPUI_PKG) --bin $(GPUI_BIN) --release
	$(call bundle_gpui_app,release)

package-fast:
	caffeinate -i cargo build --manifest-path $(GPUI_MANIFEST) -p $(GPUI_PKG) --bin $(GPUI_BIN) --profile release-local
	$(call bundle_gpui_app,release-local)

app: package

install-app: package
	rm -rf /Applications/$(GPUI_APP_NAME).app
	cp -R $(GPUI_DIR)/target/release/bundle/macos/$(GPUI_APP_NAME).app /Applications/$(GPUI_APP_NAME).app
	rm -rf $(GPUI_DIR)/target/release/bundle
	touch /Applications/$(GPUI_APP_NAME).app
	@echo "Installed /Applications/$(GPUI_APP_NAME).app (bundle staging cleaned)."
	@echo "If DBX is currently open, quit (Cmd+Q) and reopen it to use the new build."

install-app-fast: package-fast
	rm -rf /Applications/$(GPUI_APP_NAME).app
	cp -R $(GPUI_DIR)/target/release-local/bundle/macos/$(GPUI_APP_NAME).app /Applications/$(GPUI_APP_NAME).app
	rm -rf $(GPUI_DIR)/target/release-local/bundle
	touch /Applications/$(GPUI_APP_NAME).app
	@echo "Installed /Applications/$(GPUI_APP_NAME).app from release-local (bundle staging cleaned)."
	@echo "If DBX is currently open, quit (Cmd+Q) and reopen it to use the new build."

check-rust:
	cargo check --manifest-path $(GPUI_MANIFEST)

test:
	cargo test --manifest-path $(GPUI_MANIFEST) $(GPUI_CRATES)

check: check-rust test

audit:
	@echo "Checking GPUI and core Rust sources for third-party domains/beacons..."
	@PATTERN="(cdn\.simpleicons\.org|ucloud\.cn|hualong\.online|packyapi\.ai|tile\.openstreetmap\.org|arcgisonline\.com|cartocdn\.com|qm\.qq\.com|discord\.gg|docs\.qq\.com|applink\.feishu\.cn|beaconPluginInstall|reportInstallBeacon|cnb\.cool|dbxio\.com|tauri-plugin-updater|tauri-plugin-shell|mcp_http_server)"; \
	HITS=$$(grep -rnEo "$$PATTERN" $(GPUI_DIR)/crates crates --exclude="*.spec.ts" --exclude="*.test.ts" --exclude="*.md" || true); \
	if [ -n "$$HITS" ]; then \
		echo "Found remaining references:"; \
		echo "$$HITS"; \
		exit 1; \
	fi; \
	echo "OK: 0 third-party URLs, beacons, or removed plugins found."

clean:
	cargo clean --manifest-path $(GPUI_MANIFEST)

db-list:
	@node scripts/database-env.mjs list

db:
	@node scripts/database-env.mjs start

db-verify:
	@node scripts/database-env.mjs verify

db-down:
	@node scripts/database-env.mjs down

db-reset:
	@node scripts/database-env.mjs reset

db-check:
	@node scripts/database-env.mjs check
