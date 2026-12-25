.PHONY: check test bench docs install uninstall run

PREFIX ?= /usr/local
DESTDIR ?=
APP := io.github.jag3773.Stacks

# Everything that must be green before a review, tests aside.
check:
	cargo fmt --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo deny check
	cargo check --locked --target wasm32-unknown-unknown --no-default-features -p logic -p library

test:
	cargo nextest run --workspace --locked --no-fail-fast

# The ignored benchmarks, in release mode, one at a time: two at once would slow each other.
bench:
	cargo nextest run --workspace --locked --release --run-ignored ignored-only --test-threads 1 --no-capture

run:
	cargo run --release --locked -p stacks

# The user guide: the shortcuts page is written from the help panel, then the book is built into
# book/book/ (needs mdbook: `cargo install mdbook`).
docs:
	STACKS_WRITE_DOCS=1 cargo nextest run --locked -p stacks shortcuts_page_is_current
	mdbook build book

install:
	cargo build --release --locked -p stacks
	install -Dm755 target/release/stacks $(DESTDIR)$(PREFIX)/bin/stacks
	install -Dm644 packaging/$(APP).desktop $(DESTDIR)$(PREFIX)/share/applications/$(APP).desktop
	install -Dm644 packaging/$(APP).svg $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP).svg
	install -Dm644 LICENSE $(DESTDIR)$(PREFIX)/share/licenses/stacks/LICENSE
	install -Dm644 LICENSE-BREF $(DESTDIR)$(PREFIX)/share/licenses/stacks/LICENSE-BREF

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/stacks \
	  $(DESTDIR)$(PREFIX)/share/applications/$(APP).desktop \
	  $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP).svg
	rm -rf $(DESTDIR)$(PREFIX)/share/licenses/stacks
