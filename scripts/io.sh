set -e
cargo test -p ardia-app --lib page_keys 2>&1 | grep -E "test result|FAILED|failed|panicked|error" | head -20
