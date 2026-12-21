import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export const SCREEN = Object.freeze({ width: 1440, height: 960 });
const RECORD_FPS = 30;
const LAUNCHER = "bin/ardia";
const USER_NAMESPACES = "/proc/sys/kernel/apparmor_restrict_unprivileged_userns";

export const isLinuxPackage = (path) => path.endsWith(".tar.xz") || existsSync(join(path, LAUNCHER));

export function recordingStartMs(log) {
  const match = /\bstart: (\d+\.\d+)/.exec(log);
  return match ? Math.round(Number(match[1]) * 1000) : null;
}

export function recorderArgs({ display, videoPath, screen = SCREEN }) {
  return [
    "-hide_banner", "-y", "-f", "x11grab", "-draw_mouse", "0", "-framerate", String(RECORD_FPS),
    "-video_size", `${screen.width}x${screen.height}`, "-i", display,
    "-c:v", "libx264", "-preset", "ultrafast", "-crf", "14", "-pix_fmt", "yuv420p", videoPath,
  ];
}

export function linuxEnvironment(env, display, base = process.env) {
  const merged = { ...base, ...env, ARDIA_BACKGROUND: "1", DISPLAY: display, XDG_SESSION_TYPE: "x11" };
  for (const name of ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "ARDIA_FRAME_TAP"]) delete merged[name];
  return merged;
}

const restrictsUserNamespaces = () => existsSync(USER_NAMESPACES) && readFileSync(USER_NAMESPACES, "utf8").trim() === "1";
const exited = (child) => child.exitCode !== null || child.signalCode !== null;

function whenPrinted(child, stream, pattern, what, timeoutMs = 15_000) {
  return new Promise((resolve, reject) => {
    let text = "";
    const timer = setTimeout(() => reject(new Error(`${what} wasn't ready after ${timeoutMs / 1000} s: ${text.slice(-400)}`)), timeoutMs);
    const settle = (finish, value) => {
      clearTimeout(timer);
      finish(value);
    };
    stream.setEncoding("utf8").on("data", (chunk) => {
      text += chunk;
      if (pattern.test(text)) settle(resolve, text);
    });
    child.once("error", (error) => settle(reject, new Error(`${what} didn't start: ${error.message}`)));
    child.once("exit", (code) => settle(reject, new Error(`${what} exited ${code}: ${text.slice(-400)}`)));
  });
}

async function stop(child, signal, timeoutMs = 10_000) {
  if (exited(child)) return;
  const gone = new Promise((resolve) => child.once("exit", resolve));
  child.kill(signal);
  const timer = setTimeout(() => child.kill("SIGKILL"), timeoutMs);
  await gone;
  clearTimeout(timer);
}

export function linuxDeps() {
  const recordings = new Map();
  return {
    prepareAppCopy(source, copyDir) {
      mkdirSync(copyDir, { recursive: true });
      const [command, args] = source.endsWith(".tar.xz") ? ["tar", ["-xJf", source, "-C", copyDir]] : ["cp", ["-a", source, copyDir]];
      const run = spawnSync(command, args, { encoding: "utf8", timeout: 180_000 });
      if (run.status !== 0) throw new Error(`${command} couldn't copy ${source}: ${run.error?.message ?? run.stderr.trim()}`);
      const root = readdirSync(copyDir).map((name) => join(copyDir, name)).find((path) => existsSync(join(path, LAUNCHER)));
      if (!root) throw new Error(`${source} holds no ${LAUNCHER}`);
      return root;
    },
    listPids(root) {
      const run = spawnSync("pgrep", ["-f", `${root}/`], { encoding: "utf8", timeout: 10_000 });
      return (run.stdout ?? "").split(/\s+/).filter(Boolean).map(Number);
    },
    async launchApp({ appCopy, env, logPath }) {
      const tapDir = env.ARDIA_FRAME_TAP;
      const recording = { children: [] };
      recordings.set(tapDir, recording);
      const xvfb = spawn("Xvfb", ["-displayfd", "1", "-screen", "0", `${SCREEN.width}x${SCREEN.height}x24`, "-nolisten", "tcp"], { stdio: ["ignore", "pipe", "ignore"] });
      recording.children.push([xvfb, "SIGTERM"]);
      const display = `:${(await whenPrinted(xvfb, xvfb.stdout, /^\d+\n/, "Xvfb")).trim()}`;
      const videoPath = join(tapDir, "window-0-0.mp4");
      const ffmpeg = spawn("ffmpeg", recorderArgs({ display, videoPath }), { stdio: ["ignore", "ignore", "pipe"] });
      recording.children.unshift([ffmpeg, "SIGINT"]);
      const startMs = recordingStartMs(await whenPrinted(ffmpeg, ffmpeg.stderr, /\bstart: \d+\.\d+,/, "The screen recorder"));
      writeFileSync(join(tapDir, "window-0-0.frames.txt"), `0.000 slot 0 dropped 0 capture_unix_ms ${startMs}\n`);
      const flags = ["--no-onboarding", "--ozone-platform=x11", ...(restrictsUserNamespaces() ? ["--no-sandbox"] : [])];
      const app = spawn("sh", ["-c", 'log="$1"; shift; exec "$@" >"$log" 2>&1', "sh", logPath, join(appCopy, LAUNCHER), ...flags], {
        env: linuxEnvironment(env, display), detached: true, stdio: "ignore",
      });
      app.unref();
    },
    async finishRecording(tapDir) {
      const recording = recordings.get(tapDir);
      recordings.delete(tapDir);
      for (const [child, signal] of recording?.children ?? []) await stop(child, signal);
    },
    pickTapVideo: (tapDir) => join(tapDir, "window-0-0.mp4"),
    prefersReducedMotion: () => true,
    forgetLaunchServices: () => ({ status: 0 }),
    markAppCopyForgotten: () => {},
  };
}
