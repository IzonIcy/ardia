#!/bin/bash
out=$PWD/target/device-proof; mkdir -p $out; exec > >(tee $out/log.txt) 2>&1; root=$PWD; here=$PWD/device-proof
step(){ echo "== $1 ($((SECONDS/60))m)"; }
sudo rm -rf /usr/share/dotnet /opt/ghc /usr/local/share/boost /usr/local/.ghcup; sudo chmod 666 /dev/kvm; df -h / | tail -1
export JAVA_HOME=$JAVA_HOME_17_X64 PATH=$HOME/.cargo/bin:$ANDROID_HOME/platform-tools:$PATH ARDIA_MOBILE_PROFILE=mobile-ci
sm=$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager; yes | $sm --licenses >/dev/null 2>&1
ndk=$(sed -n 's/^ndkVersion=//p' packages/mobile-core/android/core.properties)
$sm "platforms;android-36" "platforms;android-37.0" "build-tools;37.0.0" "ndk;$ndk" >/dev/null; step sdk
($sm emulator "system-images;android-29;google_apis;x86_64" "system-images;android-35;google_apis;x86_64" >/dev/null) & images=$!
scripts/mobile/build-android-core.sh --abi x86_64 > $out/core.log 2>&1 || { tail -20 $out/core.log; exit 0; }; step core
python3 - <<'P'
p='apps/android/app/build.gradle.kts'; s=open(p).read()
s=s.replace('        applicationId = nativePackage\n','        applicationId = nativePackage\n        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"\n',1).replace('    testImplementation("junit:junit:4.13.2")\n','    testImplementation("junit:junit:4.13.2")\n    androidTestImplementation("androidx.test:runner:1.6.2")\n    androidTestImplementation("junit:junit:4.13.2")\n',1); open(p,'w').write(s)
P
apks=$RUNNER_TEMP/apks; mkdir -p $apks; t=apps/android/app/src/androidTest/kotlin/com/ardia/android/proof; mkdir -p $t; cp $here/tests/PrepareApp.kt $t/
git config user.email a@b; git config user.name proof; git add -A apps; git commit -qm base
build(){
  rm -f $t/TrustOnDevice.kt $t/SystemTrustOnDevice.kt; [ -f $here/$1.patch ] && { git apply $here/$1.patch || { echo "patch $1 failed"; return; }; }
  for f in $2; do cp $here/tests/$f.kt $t/; done
  (cd apps/android && ./gradlew --console=plain --max-workers=4 -Pardia.core.abis=x86_64 -Pardia.core.prebuilt=true -PardiaBuildRoot=$RUNNER_TEMP/android -x buildArdiaCore :app:assembleDebug :app:assembleDebugAndroidTest) > $out/gradle-$1.log 2>&1 || { grep -E "^e: |went wrong" -A4 $out/gradle-$1.log | head -20; }
  cp $(find $RUNNER_TEMP/android -name "app-debug.apk" | head -1) $apks/$1.apk; cp $(find $RUNNER_TEMP/android -name "app-debug-androidTest.apk" | head -1) $apks/$1-test.apk
  git checkout -q -- . ; git clean -qfd apps packages; mkdir -p $t; step "built $1"
}
for b in main 13221 13222 13223; do build $b; done; build 13220-old TrustOnDevice; build 13220-new "TrustOnDevice SystemTrustOnDevice"; (cd apps/android && ./gradlew --stop >/dev/null)
wait $images; step images; du -sh $ANDROID_HOME/emulator $ANDROID_HOME/system-images/android-*; df -h / | tail -1
k=$RUNNER_TEMP/ca; mkdir -p $k; cd $k
openssl req -x509 -newkey rsa:2048 -nodes -keyout ca.key -out ca.pem -days 30 -subj "/CN=A person's authority" -addext basicConstraints=critical,CA:TRUE 2>/dev/null
openssl req -newkey rsa:2048 -nodes -keyout site.key -out site.csr -subj "/CN=10.0.2.2" 2>/dev/null
openssl x509 -req -in site.csr -CA ca.pem -CAkey ca.key -CAcreateserial -days 30 -out site.pem -extfile <(printf 'subjectAltName=IP:10.0.2.2,DNS:trust.example\nextendedKeyUsage=serverAuth') 2>/dev/null
cat site.pem site.key ca.pem > server.pem; python3 $here/server.py server.pem > $out/server.log 2>&1 & 
hash=$(openssl x509 -in $k/ca.pem -noout -subject_hash_old); cd $root
device(){
  api=$1 port=$2; s="adb -s emulator-$port"; echo no | $ANDROID_HOME/cmdline-tools/latest/bin/avdmanager create avd -f -n p$api -k "system-images;android-$api;google_apis;x86_64" -d pixel_5 >/dev/null
  $ANDROID_HOME/emulator/emulator -avd p$api -port $port -no-window -gpu swiftshader_indirect -no-snapshot -noaudio -no-boot-anim -memory 3072 > $out/emulator-$api.log 2>&1 &
  for _ in $(seq 150); do [ "$($s shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break; sleep 2; done
  $s root; sleep 4; $s wait-for-device; $s shell settings put global hidden_api_policy 1 >/dev/null; $s shell dumpsys webviewupdate | grep -i "current webview"
  $s shell mkdir -p /data/misc/user/0/cacerts-added; $s push $k/ca.pem /data/misc/user/0/cacerts-added/$hash.0; $s shell "chown -R system:system /data/misc/user/0/cacerts-added; chmod 755 /data/misc/user/0/cacerts-added; chmod 644 /data/misc/user/0/cacerts-added/$hash.0; restorecon -R /data/misc/user/0/cacerts-added; input keyevent 82"
  step "booted $api"
}
trust(){
  for v in old new; do want=$([ $v = old ] && echo accepted || echo refused); $s uninstall com.shivamhwp.ardiarust >/dev/null; $s uninstall com.shivamhwp.ardiarust.test > /dev/null; $s install -g $apks/13220-$v.apk >/dev/null; $s install $apks/13220-$v-test.apk >/dev/null; $s logcat -c
    classes=com.ardia.android.proof.TrustOnDevice; [ $v = new ] && classes=$classes,com.ardia.android.proof.SystemTrustOnDevice
    $s shell am instrument -w -e expect $want -e class $classes com.shivamhwp.ardiarust.test/androidx.test.runner.AndroidJUnitRunner > $out/trust-$1-$v.txt; $s logcat -d -s TRUSTPROOF:I | sed "s/.*TRUSTPROOF: /$v: /" | tee -a $out/trust.txt; tail -4 $out/trust-$1-$v.txt; done; step "trust $1"
}
device 29 5554; trust 29; timeout 700 python3 $here/drive.py emulator-5554 $out $apks $apks/main-test.apk main:old_webview:13221-before 13221:old_webview:13221-after; $s emu kill; sleep 4
device 35 5556; trust 35; timeout 1200 python3 $here/drive.py emulator-5556 $out $apks $apks/main-test.apk main:recents:13222-before 13222:recents:13222-after main:killed:13223-before 13223:killed:13223-after; $s emu kill
step done; exit 0
