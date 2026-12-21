set -e
must_fail() { if "$@" > /tmp/r 2>&1; then tail -5 /tmp/r; echo "REVERT-DID-NOT-FAIL $*"; exit 9; fi; grep -E "test result|panicked|hears the typing|never asked|FAILED" /tmp/r | head -8; echo "REVERT-FAILS $*"; }
cargo test -p ardia-ui --lib keyboard_owner 2>&1 | grep -E "test result|FAILED|failed|panicked|error|hears|expected" | head -30
cargo test -p ardia-ui --lib 2>&1 | grep -E "test result|FAILED|failed|panicked" | head -40
python3 scripts/io-revert.py crates/ardia-ui/src/window/browser_window.rs '        self.keyboard.follow(&self.focus, &self.host, window, cx);' ''
must_fail cargo test -p ardia-ui --lib keyboard_owner
