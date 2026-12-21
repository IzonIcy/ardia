set -e
mkdir -p target/film; exec > >(tee target/film/run.log) 2>&1
scripts/linux/install-test-deps.sh >/dev/null 2>&1 || echo "install-test-deps failed"
sudo apt-get install -y -qq xvfb ffmpeg >/dev/null 2>&1
v=0.2.53-nightly.3; f=Ardia-$v-linux-x64.tar.xz
curl -fsSL --retry 3 -o "$HOME/$f" "https://github.com/ardia-browser/ardia/releases/download/v$v/$f"
curl -fsSL --retry 3 "https://github.com/ardia-browser/ardia/releases/download/v$v/$f.sha256" | awk '{print $1}' > "$HOME/sum"
echo "$(cat "$HOME/sum")  $HOME/$f" | sha256sum -c
for s in sidebar settings-general omnibox; do
  t=$(date +%s); rc=0
  timeout 240 node scripts/agent/film-flow --scenario $s --before "$HOME/$f" --after "$HOME/$f" --mode light --timeout-seconds 90 --out "$PWD/target/film/$s.mp4" || rc=$?
  echo "FILM $s rc=$rc $(($(date +%s)-t))s"; pgrep -fc 'Xvfb|x11grab|lib/ardia' || true; ls ~/ | grep -c '^ff-' || true
done
true
