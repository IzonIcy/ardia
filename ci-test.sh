#!/bin/bash
set -uo pipefail
out=$PWD/target/android-ci; mkdir -p "$out"
export JAVA_HOME="$JAVA_HOME_17_X64" PATH="$HOME/.cargo/bin:$PATH" CARGO_PROFILE_DEV_DEBUG=0
yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --licenses >/dev/null 2>&1
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platforms;android-36" "platforms;android-37.0" "build-tools;37.0.0" >/dev/null &
scripts/mobile/build-android-core.sh --host-only > "$out/core.log" 2>&1 || { tail -30 "$out/core.log"; exit 1; }
wait
cd apps/android
./gradlew --no-daemon --console=plain --max-workers=4 -Pardia.core.abis=arm64-v8a -Pardia.core.prebuilt=true -PardiaBuildRoot="$RUNNER_TEMP/android" -x buildArdiaCore -x buildArdiaHostCore :app:testDebugUnitTest "$@" > "$out/gradle.log" 2>&1
rc=$?
grep -E "^e: |FAILED|BUILD|tests completed|Error|expected|at com.ardia" "$out/gradle.log" | head -60
python3 - "$RUNNER_TEMP/android" <<'P'
import glob,re,sys
t=f=0
for p in glob.glob(sys.argv[1]+"/**/test-results/testDebugUnitTest/TEST-*.xml",recursive=True):
    h=re.search(r"<testsuite [^>]*>",open(p).read())[0]; g=lambda k:int(re.search(k+r'="(\d+)"',h)[1]); t+=g("tests"); f+=g("failures")+g("errors")
    if re.search("PageImage|SystemTrust|NetworkSec|ImageTrim",h): print(re.search(r'name="([^"]+)"',h)[1],g("tests"),"tests",g("failures")+g("errors"),"failed")
print(t,"tests",f,"failed")
P
exit $rc
