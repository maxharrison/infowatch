.PHONY: build clean test-server

# Build the PBW
build:
	scripts/build.sh

clean:
	pebble clean

# Stand-in for the real server: saves each recording to build/recordings
test-server:
	python3 scripts/test-server.py
