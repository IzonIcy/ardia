#!/bin/bash
out=target/emulator-probe; mkdir -p $out; exec > >(tee $out/log.txt) 2>&1
df -h / /mnt | cat; nproc; free -g | head -2; ls -l /dev/kvm
sudo chmod 666 /dev/kvm; [ -w /dev/kvm ] && echo KVM_USABLE
sdk="$ANDROID_HOME"; sm="$sdk/cmdline-tools/latest/bin/sdkmanager"; ls "$sdk"
yes | "$sm" --licenses >/dev/null 2>&1
adb="$sdk/platform-tools/adb"
probe() {
  local api=$1 image=$2 port=$3 start=$SECONDS
  "$sm" emulator platform-tools "$image" >/dev/null; echo "install $image: $((SECONDS-start))s"
  du -sh "$sdk/emulator" "$sdk/$(tr ';' '/' <<<"$image")"
  echo no | "$sdk/cmdline-tools/latest/bin/avdmanager" create avd -f -n "p$api" -k "$image" -d pixel_5 >/dev/null
  start=$SECONDS
  "$sdk/emulator/emulator" -avd "p$api" -port $port -no-window -gpu swiftshader_indirect -no-snapshot -noaudio -no-boot-anim -memory 3072 >$out/emu$api.log 2>&1 &
  local d="$adb -s emulator-$port"
  for _ in $(seq 1 120); do [ "$($d shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 2; done
  echo "boot api $api: $((SECONDS-start))s"; $d shell getprop ro.build.version.sdk; $d shell getprop ro.product.cpu.abilist
  $d shell dumpsys webviewupdate | grep -i "current webview\|Current" ; $d root; sleep 3; $d wait-for-device; $d shell id
  $d shell ls -d /data/misc/user/0
  ($d shell screenrecord --time-limit 6 /sdcard/p.mp4 &) ; sleep 1; $d shell input keyevent KEYCODE_HOME; $d shell input swipe 500 1800 500 400 300; sleep 7
  $d pull /sdcard/p.mp4 $out/p$api.mp4; $d emu kill; sleep 3
}
probe 29 "system-images;android-29;google_apis;x86_64" 5554
probe 35 "system-images;android-35;google_apis;x86_64" 5556
df -h / | cat; ls -la $out; exit 0
