set -uo pipefail
mkdir -p target/proof
share() { cargo test --locked -p ardia-app --lib -- screen_share::tests::system_audio screen_share::tests::window_audio screen_share::tests::audio_offers; }
ok=0
share > target/proof/share-after.txt 2>&1 || ok=1
python3 - <<'P'
p = "crates/ardia-app/src/screen_share.rs"
text = open(p).read()
old = 'let system = flag(support, "system");'
assert text.count(old) == 1
open(p, "w").write(text.replace(old, 'let system = flag(support, "system") && flag(message, "systemAudio");'))
P
share > target/proof/share-before.txt 2>&1 && ok=1
grep -hE "^test |^error" target/proof/share-after.txt target/proof/share-before.txt
exit $ok
