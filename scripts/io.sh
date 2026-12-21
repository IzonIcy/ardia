set -e
must_fail() { if "$@" > /tmp/r 2>&1; then tail -5 /tmp/r; echo "REVERT-DID-NOT-FAIL $*"; exit 9; fi; grep -E "test result|panicked|is dead|FAILED" /tmp/r | head -5; echo "REVERT-FAILS $*"; }
cargo test -p ardia-ui --lib 2>&1 | grep -E "test result|FAILED|failed|panicked| is dead" | head -40
scripts/gpui-checks.sh --crates ardia-ui clippy 2>&1 | tail -15
python3 scripts/io-revert.py third_party/gpui/gpui/src/window.rs '[focus_id, self.dispatch_fallback]' '[focus_id, None::<FocusId>.or(self.dispatch_fallback.filter(|_| false))]'
must_fail cargo test -p ardia-ui --lib shortcut
