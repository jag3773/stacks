# Single install recipe, used by the PKGBUILD and by `sudo make install` on any distro.
PREFIX ?= /usr/local
DESTDIR ?=

all:
	cargo build --release --locked

install:
	install -Dm755 target/release/stacks $(DESTDIR)$(PREFIX)/bin/stacks
	install -Dm644 io.github.jag3773.Stacks.desktop $(DESTDIR)$(PREFIX)/share/applications/io.github.jag3773.Stacks.desktop
	install -Dm644 io.github.jag3773.Stacks.svg $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/io.github.jag3773.Stacks.svg
	install -Dm644 LICENSE $(DESTDIR)$(PREFIX)/share/licenses/stacks/LICENSE

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/stacks \
	  $(DESTDIR)$(PREFIX)/share/applications/io.github.jag3773.Stacks.desktop \
	  $(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/io.github.jag3773.Stacks.svg
	rm -rf $(DESTDIR)$(PREFIX)/share/licenses/stacks

test:
	cargo test --locked

# The user guide: the shortcuts page is written from the help panel, then the book is built
# into book/book/ (needs mdbook: `cargo install mdbook`).
docs:
	STACKS_WRITE_DOCS=1 cargo test --locked shortcuts_page_is_current
	mdbook build book

.PHONY: all install uninstall test docs
