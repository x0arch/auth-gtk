PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share

.PHONY: all build test install uninstall clean

all: build

build:
	cargo build --locked --release -p auth-gtk --bin proton-authenticator

test:
	cargo test --locked -p auth-core -p auth-sync

install: build
	install -Dm755 target/release/proton-authenticator "$(DESTDIR)$(BINDIR)/proton-authenticator-rs"
	install -Dm644 packaging/arch/io.github.x0arch.AuthGtk.desktop "$(DESTDIR)$(DATADIR)/applications/io.github.x0arch.AuthGtk.desktop"
	install -Dm644 resources/app-icon.png "$(DESTDIR)$(DATADIR)/pixmaps/io.github.x0arch.AuthGtk.png"

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/proton-authenticator-rs" \
	      "$(DESTDIR)$(DATADIR)/applications/io.github.x0arch.AuthGtk.desktop" \
	      "$(DESTDIR)$(DATADIR)/pixmaps/io.github.x0arch.AuthGtk.png"

clean:
	cargo clean
