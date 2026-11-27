.DEFAULT_GOAL := help

PNPM ?= $(shell command -v pnpm 2>/dev/null || echo corepack pnpm)
TAURI_DEV_PORT ?= 1420
NODE_HEAP_OPTS := NODE_OPTIONS=--max-old-space-size=8192

.PHONY: help install dev dev-ui build package package-fast app install-app install-app-fast check check-rust check-ui audit clean check-tauri-dev-port db db-list db-verify db-down db-reset db-check

export DB
export DB_VERSION
export DB_BIND_ADDRESS
export DB_PORT
export DB_PASSWORD
export FOLLOW
export CONFIRM

node_modules/.modules.yaml: package.json
	$(PNPM) install --no-frozen-lockfile

help:
	@printf '%s\n' 'DBX (Local-Only) Makefile Commands:'
	@printf '%s\n' ''
	@printf '%s\n' 'Daily Use:'
	@printf '  %-24s %s\n' 'make dev' 'Launch desktop app in dev mode (hot reload)'
	@printf '  %-24s %s\n' 'make dev-ui' 'Start Vite frontend dev server only'
	@printf '  %-24s %s\n' 'make build' 'Build production frontend bundle (dist/)'
	@printf '  %-24s %s\n' 'make package' 'Build release desktop app (.app / .dmg)'
	@printf '  %-24s %s\n' 'make package-fast' 'Build fast local desktop app (release-local profile)'
	@printf '  %-24s %s\n' 'make app' 'Alias for make package'
	@printf '  %-24s %s\n' 'make install-app' 'Build release .app and install to /Applications/DBX.app'
	@printf '  %-24s %s\n' 'make install-app-fast' 'Build fast local .app (release-local) and install to /Applications/DBX.app'
	@printf '%s\n' ''
	@printf '%s\n' 'Checks & Security:'
	@printf '  %-24s %s\n' 'make check' 'Run Rust check + frontend production build'
	@printf '  %-24s %s\n' 'make check-rust' 'Fast Rust check (cargo check -p dbx)'
	@printf '  %-24s %s\n' 'make check-ui' 'Run Vue/TypeScript type check'
	@printf '  %-24s %s\n' 'make audit' 'Verify zero third-party URLs/beacons in source & dist/'
	@printf '%s\n' ''
	@printf '%s\n' 'Setup & Cleanup:'
	@printf '  %-24s %s\n' 'make install' 'Install JS workspace dependencies'
	@printf '  %-24s %s\n' 'make clean' 'Remove dist/ and Rust target/ build artifacts'
	@printf '%s\n' ''
	@printf '%s\n' 'Local Docker Test Databases:'
	@printf '  %-24s %s\n' 'make db-list' 'List available local DB test recipes'
	@printf '  %-24s %s\n' 'make db DB=postgres@16' 'Start a local test DB and print connection info'
	@printf '  %-24s %s\n' 'make db-verify DB=...' 'Start and run smoke checks on a local test DB'
	@printf '  %-24s %s\n' 'make db-down DB=...' 'Stop a local test DB container'
	@printf '  %-24s %s\n' 'make db-reset DB=... CONFIRM=1' 'Delete a local test DB container and data'

install:
	$(PNPM) install --no-frozen-lockfile

check-tauri-dev-port:
	@if lsof -nP -iTCP:$(TAURI_DEV_PORT) -sTCP:LISTEN >/dev/null 2>&1; then \
		echo "Port $(TAURI_DEV_PORT) is already in use. DBX Tauri dev requires http://localhost:$(TAURI_DEV_PORT)."; \
		lsof -nP -iTCP:$(TAURI_DEV_PORT) -sTCP:LISTEN; \
		echo "Stop the process above, then run make dev again."; \
		exit 1; \
	fi

dev: node_modules/.modules.yaml check-tauri-dev-port
	node scripts/dev-tauri.mjs

dev-ui: node_modules/.modules.yaml
	./node_modules/.bin/vite --config apps/desktop/vite.config.ts

build: node_modules/.modules.yaml
	node scripts/sync-connection-types.mjs
	node scripts/clean-desktop-dist.mjs
	$(NODE_HEAP_OPTS) ./node_modules/.bin/vite build --config apps/desktop/vite.config.ts

package: node_modules/.modules.yaml
	node scripts/sync-connection-types.mjs
	./node_modules/.bin/tauri build

package-fast: node_modules/.modules.yaml
	node scripts/sync-connection-types.mjs
	./node_modules/.bin/tauri build -- --profile release-local

app: package

install-app: node_modules/.modules.yaml
	rm -rf target/release/bundle
	node scripts/sync-connection-types.mjs
	caffeinate -i ./node_modules/.bin/tauri build --bundles app
	@if [ ! -d "target/release/bundle/macos/DBX.app" ]; then \
		echo "Error: target/release/bundle/macos/DBX.app not found."; \
		exit 1; \
	fi
	rm -rf /Applications/DBX.app
	cp -R target/release/bundle/macos/DBX.app /Applications/DBX.app
	rm -rf target/release/bundle
	touch /Applications/DBX.app
	@echo "Installed /Applications/DBX.app (bundle staging cleaned)."
	@echo "If DBX is currently open, quit (Cmd+Q) and reopen it to use the new build."

install-app-fast: node_modules/.modules.yaml
	rm -rf target/release-local/bundle
	node scripts/sync-connection-types.mjs
	caffeinate -i ./node_modules/.bin/tauri build --bundles app -- --profile release-local
	@if [ ! -d "target/release-local/bundle/macos/DBX.app" ]; then \
		echo "Error: target/release-local/bundle/macos/DBX.app not found."; \
		exit 1; \
	fi
	rm -rf /Applications/DBX.app
	cp -R target/release-local/bundle/macos/DBX.app /Applications/DBX.app
	rm -rf target/release-local/bundle
	touch /Applications/DBX.app
	@echo "Installed /Applications/DBX.app from release-local (bundle staging cleaned)."
	@echo "If DBX is currently open, quit (Cmd+Q) and reopen it to use the new build."

check-rust:
	cargo check -p dbx

check-ui: node_modules/.modules.yaml
	node scripts/sync-connection-types.mjs
	$(NODE_HEAP_OPTS) ./node_modules/.bin/vue-tsc --noEmit --project apps/desktop/tsconfig.json

check: check-rust build

audit:
	@echo "Checking compiled dist/ and runtime sources for third-party domains/beacons..."
	@PATTERN="(cdn\.simpleicons\.org|ucloud\.cn|hualong\.online|packyapi\.ai|tile\.openstreetmap\.org|arcgisonline\.com|cartocdn\.com|qm\.qq\.com|discord\.gg|docs\.qq\.com|applink\.feishu\.cn|beaconPluginInstall|reportInstallBeacon|cnb\.cool|dbxio\.com|tauri-plugin-updater|tauri-plugin-shell|mcp_http_server)"; \
	HITS=$$(grep -rnEo "$$PATTERN" src-tauri/src crates apps/desktop/src $(if $(wildcard dist),dist) --exclude="*.spec.ts" --exclude="*.test.ts" --exclude="*.md" || true); \
	if [ -n "$$HITS" ]; then \
		echo "Found remaining references:"; \
		echo "$$HITS"; \
		exit 1; \
	fi; \
	echo "OK: 0 third-party URLs, beacons, or removed plugins found."

clean:
	rm -rf dist
	cargo clean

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
