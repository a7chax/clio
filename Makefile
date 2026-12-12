.PHONY: build test install uninstall deb clean

build:
	cargo build --release

test:
	cargo test

install:
	./install.sh

uninstall:
	./uninstall.sh

deb:
	./packaging/build-deb.sh

clean:
	cargo clean
	rm -rf dist
