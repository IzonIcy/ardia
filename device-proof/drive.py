import re, subprocess, sys, time, pathlib, xml.etree.ElementTree as ET
serial, out = sys.argv[1], pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
PKG = "com.shivamhwp.ardiarust"
def adb(*a, t=60):
    try: return subprocess.run(["adb", "-s", serial, *a], capture_output=True, text=True, timeout=t).stdout
    except subprocess.TimeoutExpired: return ""
sh = lambda c, t=60: adb("shell", c, t=t)
def nodes():
    for _ in range(6):
        sh("rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml", 25); text = sh("cat /sdcard/ui.xml")
        if "<hierarchy" in text:
            try: return list(ET.fromstring(text[text.index("<?xml"):]).iter("node"))
            except ET.ParseError: pass
        time.sleep(0.6)
    return []
def tap(label, tries=5, hold=False):
    for _ in range(tries):
        for n in nodes():
            said = [n.get("content-desc", ""), n.get("text", "")]
            if any(re.match(label, s) for s in said if s):
                l, t, r, b = map(int, re.findall(r"\d+", n.get("bounds"))); x, y = (l + r) // 2, (t + b) // 2
                sh(f"input tap {x} {y}"); print(f"  tapped {said} at {x},{y}", flush=True); return True
        time.sleep(1)
    print(f"  no {label!r}; on screen: {[s for n in nodes() for s in (n.get('content-desc'), n.get('text')) if s][:40]}", flush=True); return False
def shot(name):
    data = subprocess.run(["adb", "-s", serial, "exec-out", "screencap", "-p"], capture_output=True, timeout=30).stdout; (out / f"{name}.png").write_bytes(data)
def record(name, steps):
    print(name, flush=True); sh("logcat -c"); rec = subprocess.Popen(["adb", "-s", serial, "shell", "screenrecord --size 720x1560 --bit-rate 6000000 --time-limit 90 /sdcard/r.mp4"]); time.sleep(1.5)
    try: steps(name)
    except Exception as e: print("  error", e, flush=True)
    time.sleep(1); sh("pkill -INT screenrecord"); rec.wait(timeout=30); time.sleep(1); adb("pull", "/sdcard/r.mp4", str(out / f"{name}.mp4"))
    crash = re.search(r"FATAL EXCEPTION.*(?:\n.*){0,6}", sh("logcat -d")); print("  crash:", crash[0] if crash else "none", flush=True)
def instrument(test):
    print("  " + sh(f"am instrument -w -e class com.ardia.android.proof.PrepareApp#{test} {PKG}.test/androidx.test.runner.AndroidJUnitRunner", 120).strip().replace("\n", " ")[-120:], flush=True)
def install(apk, tests, *prepare):
    adb("uninstall", PKG); adb("uninstall", PKG + ".test"); print("install", apk, adb("install", "-g", apk, t=180).strip(), adb("install", tests, t=120).strip(), flush=True)
    for p in ("finishOnboarding",) + prepare: instrument(p)
view = lambda url: sh(f"am start -W -a android.intent.action.VIEW -d {url} -p {PKG}")
def incognito(name):
    view("https://example.com"); time.sleep(6); tap("Tabs, "); time.sleep(2); tap("Incognito, Off"); time.sleep(0.8); shot(name + "-switched"); time.sleep(2.5)
def old_webview(name):
    incognito(name)
    if tap("New Incognito Tab", 2): time.sleep(2); sh("input text example.org"); time.sleep(1); sh("input keyevent 66"); time.sleep(5)
    shot(name + "-end")
def recents(name):
    incognito(name); tap("New Incognito Tab"); time.sleep(2); sh("input text example.org"); time.sleep(1); sh("input keyevent 66"); time.sleep(7); shot(name + "-page")
    sh("input keyevent KEYCODE_APP_SWITCH"); time.sleep(4); shot(name + "-end")
def killed(name):
    view("https://example.com"); time.sleep(7); shot(name + "-page"); sh(f"am force-stop {PKG}"); time.sleep(2)
    sh(f"am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p {PKG}"); time.sleep(8); shot(name + "-end")
apks, tests = pathlib.Path(sys.argv[3]), sys.argv[4]
for spec in sys.argv[5:]:
    apk, scenario, name = spec.split(":")
    install(str(apks / f"{apk}.apk"), tests, *(["clearDataOnExit"] if scenario == "killed" else [])); record(name, globals()[scenario])
