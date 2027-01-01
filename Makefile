.PHONY: build check test bench docs install uninstall run
.DEFAULT_GOAL := build

PREFIX ?= /usr/local
DESTDIR ?=
APP := io.github.jag3773.Stacks
BUILT := $(or $(CARGO_TARGET_DIR),target)
PDFIUM := $(BUILT)/pdfium
PARABLOOM := $(BUILT)/parabloom

# Everything that must be green before a review, tests aside.
check:
	cargo fmt --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo deny check
	cargo check --locked --target wasm32-unknown-unknown --no-default-features -p logic -p library -p sync

test:
	cargo nextest run --workspace --locked --no-fail-fast

# The ignored benchmarks, in release mode, one at a time: two at once would slow each other. One that misses its
# limit does not stop the others. The other ignored tests need GNOME or Vim: they measure nothing.
bench:
	cargo nextest run --workspace --locked --release --run-ignored ignored-only --test-threads 1 --no-capture \
	  --no-fail-fast -E 'not (test(gnome_shortcut_is_registered) or test(against_vim::))'

# With PDFium, which reads PDFs, and Parabloom, which expands highlights: the app does not look for them in the build
# folder by itself.
run:
	pdfium="$$(cargo xtask pdfium)" && parabloom="$$(cargo xtask parabloom)" && \
	  STACKS_PDFIUM="$$pdfium" STACKS_PARABLOOM="$$parabloom" cargo run --release --locked -p stacks

# The user guide: the shortcuts page is written from the help panel, then the book is built into
# book/book/ (needs mdbook: `cargo install mdbook`).
docs:
	STACKS_WRITE_DOCS=1 cargo nextest run --locked -p stacks shortcuts_page_is_current
	mdbook build book

# `make` as yourself, then `sudo make install`: nothing is compiled or fetched as root.
build:
	cargo build --release --locked -p stacks -p stacks-sync
	cargo xtask pdfium
	cargo xtask parabloom
	rm -rf "$(BUILT)/licences"
	cargo xtask licences "$(BUILT)/licences"

install:
	install -Dm755 "$(BUILT)/release/stacks" $(DESTDIR)$(PREFIX)/bin/stacks
	install -Dm755 "$(BUILT)/release/stacks-sync" $(DESTDIR)$(PREFIX)/bin/stacks-sync
	install -Dm644 packaging/stacks-sync@.service $(DESTDIR)$(PREFIX)/lib/systemd/user/stacks-sync@.service
	install -Dm644 packaging/$(APP).desktop $(DESTDIR)$(PREFIX)/share/applications/$(APP).desktop
	install -Dm644 packaging/$(APP).svg $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP).svg
	install -Dm755 "$(PDFIUM)/libpdfium.so" $(DESTDIR)$(PREFIX)/lib/stacks/libpdfium.so
	install -Dm755 "$(PARABLOOM)/parabloom" $(DESTDIR)$(PREFIX)/lib/stacks/parabloom
	install -d $(DESTDIR)$(PREFIX)/share/licenses/stacks
	cp -r "$(BUILT)/licences/." $(DESTDIR)$(PREFIX)/share/licenses/stacks/

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/stacks $(DESTDIR)$(PREFIX)/bin/stacks-sync \
	  $(DESTDIR)$(PREFIX)/lib/systemd/user/stacks-sync@.service \
	  $(DESTDIR)$(PREFIX)/share/applications/$(APP).desktop \
	  $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP).svg
	rm -rf $(DESTDIR)$(PREFIX)/share/licenses/stacks $(DESTDIR)$(PREFIX)/lib/stacks
