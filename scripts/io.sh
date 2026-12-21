set -e
must_fail() { if "$@" > /tmp/r 2>&1; then tail -5 /tmp/r; echo "REVERT-DID-NOT-FAIL $*"; exit 9; fi; grep -E "test result|panicked|signal|FAILED" /tmp/r | head -4; echo "REVERT-FAILS $*"; }
cargo test -p gpui_linux --lib 2>&1 | grep -E "test result|FAILED|panicked"
cargo test -p ardia-app-host 2>&1 | grep -E "test result|FAILED|panicked"
python3 scripts/io-revert.py third_party/gpui/gpui_linux/src/linux/wayland/native_views.rs $'    fn settle_notices(&self) {\n        if let Some(host) = &self.host {' $'    fn settle_notices(&self) {\n        if let Some(host) = self.host.as_ref().filter(|_| false) {'
must_fail cargo test -p gpui_linux --lib a_page_chromium_destroyed
python3 scripts/io-revert.py crates/ardia-app-host/src/host_loop.rs 'while NOTICE_WATCH_DUE.replace(false) {' 'while false && NOTICE_WATCH_DUE.replace(false) {'
must_fail cargo test -p ardia-app-host no_order_of_commits
