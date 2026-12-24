.PHONY: build test install uninstall deb app clean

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

app:
	./packaging/macos/build-app.sh

clean:
	cargo clean
	rm -rf dist
