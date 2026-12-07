import { open } from "@tauri-apps/plugin-dialog";
import { FolderSearch } from "lucide-react";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Backdrop } from "./components/Backdrop";
import { ButtonEffects } from "./components/ButtonEffects";
import { Credits } from "./components/Credits";
import { Dialog } from "./components/Dialog";
import { Prerequisites } from "./components/Prerequisites";
import { Screen, SideRail } from "./components/SideRail";
import { TitleBar } from "./components/TitleBar";
import { api, onDiagnostics, onProgress, onStatus, DiagnosticsState, Options, Progress, Report, Status, View } from "./lib/api";
import { SettingsSaveQueue, SavedSettings } from "./lib/settings-save-queue";
import { Library } from "./screens/Library";
import { Play } from "./screens/Play";
import { Settings } from "./screens/Settings";

export default function App() {
  const [view, setView] = useState<View | null>(null);
  const [report, setReport] = useState<Report | null>(null);
  const [screen, setScreen] = useState<Screen>("play");
  const [status, setStatus] = useState<Status>({ state: "idle", message: "Ready" });
  const statusRef = useRef(status);
  const updateStatus = useCallback((next: Status) => {
    statusRef.current = next;
    setStatus(next);
  }, []);
  const [diagnostics, setDiagnostics] = useState<DiagnosticsState>({ revision: 0, recording: false, finalizing: false, archivePath: null, error: null, recoveryPending: false });
  const diagnosticsRef = useRef(diagnostics);
  const updateDiagnostics = useCallback((next: DiagnosticsState) => {
    if (next.revision >= diagnosticsRef.current.revision) {
      diagnosticsRef.current = next;
      setDiagnostics(next);
    }
  }, []);
  const [focused, setFocused] = useState(() => document.hasFocus());
  useEffect(() => {
    const on = () => setFocused(true);
    const off = () => setFocused(false);
    window.addEventListener("focus", on);
    window.addEventListener("blur", off);
    return () => {
      window.removeEventListener("focus", on);
      window.removeEventListener("blur", off);
    };
  }, []);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [addBuild, setAddBuild] = useState(false);
  const [buildError, setBuildError] = useState("");
  const [prereqs, setPrereqs] = useState(false);
  const [credits, setCredits] = useState(false);
  const [notice, setNotice] = useState("");
  const saveTimer = useRef<number | undefined>(undefined);
  const [settingsSaves] = useState(() => new SettingsSaveQueue<Options, View>(api.saveOptions));
  const viewRef = useRef<View | null>(null);
  const viewRequest = useRef(0);
  const acceptedSaveRevision = useRef(0);
  const optionIntent = useRef(0);
  const actionPending = useRef(false);

  const acceptView = useCallback((next: View) => {
    const merged = settingsSaves.reconcile(next);
    viewRef.current = merged;
    setView(merged);
  }, [settingsSaves]);

  const acceptSaved = useCallback((saved: SavedSettings<View> | undefined) => {
    if (saved && saved.revision === settingsSaves.version && saved.revision > acceptedSaveRevision.current) {
      // Invalidate state reads started before this successful write completed.
      acceptedSaveRevision.current = saved.revision;
      viewRequest.current += 1;
      acceptView(saved.result);
    }
  }, [acceptView, settingsSaves]);

  const cancelSaveTimer = useCallback(() => {
    window.clearTimeout(saveTimer.current);
    saveTimer.current = undefined;
  }, []);

  const flushSettings = useCallback(async () => {
    cancelSaveTimer();
    acceptSaved(await settingsSaves.flush());
  }, [acceptSaved, cancelSaveTimer, settingsSaves]);

  const refresh = useCallback(async () => {
    const request = ++viewRequest.current;
    try {
      const next = await api.state();
      if (request === viewRequest.current) acceptView(next);
    } catch (error) {
      setNotice(String(error));
    }
  }, [acceptView]);

  useEffect(() => {
    void refresh();
    void api.report().then(setReport).catch((error) => setNotice(String(error)));
    void api.diagnostics().then(updateDiagnostics).catch((error) => updateDiagnostics({ ...diagnosticsRef.current, error: String(error) }));
    const offs = [
      onProgress(setProgress),
      onDiagnostics(updateDiagnostics),
      onStatus((s) => {
        updateStatus(s);
        if (s.state === "idle" || s.state === "error") {
          setProgress(null);
          void refresh();
        }
      }),
    ];
    offs.forEach((registration) => { void registration.catch((error) => setNotice(String(error))); });
    const block = (e: MouseEvent) => e.preventDefault();
    document.addEventListener("contextmenu", block, true);
    return () => {
      offs.forEach((p) => { void p.then((off) => off()).catch(() => {}); });
      document.removeEventListener("contextmenu", block, true);
    };
  }, [refresh, updateDiagnostics, updateStatus]);

  useEffect(() => cancelSaveTimer, [cancelSaveTimer]);

  useEffect(() => {
    if (!notice) return;
    const t = window.setTimeout(() => setNotice(""), 3500);
    return () => window.clearTimeout(t);
  }, [notice]);

  const operationBusy = () => actionPending.current || statusRef.current.state === "preparing" || statusRef.current.state === "running"
    || diagnosticsRef.current.recording || diagnosticsRef.current.finalizing || viewRef.current?.busy === true;

  const changeOptions = (options: Options): boolean => {
    const current = viewRef.current;
    if (!current) return false;
    if (operationBusy()) {
      setNotice("Wait for the current operation to finish before changing settings.");
      return false;
    }
    optionIntent.current += 1;
    settingsSaves.update(options);
    acceptView(current);
    cancelSaveTimer();
    saveTimer.current = window.setTimeout(() => {
      saveTimer.current = undefined;
      void flushSettings().catch((error) => setNotice(`Settings could not be saved: ${String(error)}`));
    }, 350);
    return true;
  };

  const pickBuild = async () => {
    if (operationBusy()) return;
    actionPending.current = true;
    optionIntent.current += 1;
    setBuildError("");
    try {
      const dir = await open({ directory: true, title: "Choose the folder with the game files and the exe" });
      if (typeof dir !== "string") return;
      await flushSettings();
      viewRequest.current += 1;
      const next = await api.setGameDir(dir);
      viewRequest.current += 1;
      acceptView(next);
      setAddBuild(false);
      setNotice("Build added. You're ready to launch.");
    } catch (e) {
      setBuildError(String(e));
    } finally {
      actionPending.current = false;
    }
  };

  const pickDirectory = async () => {
    if (operationBusy()) return;
    actionPending.current = true;
    optionIntent.current += 1;
    try {
      const dir = await open({ directory: true, title: "Where should Leila keep the engine, shaders and game data?" });
      if (typeof dir !== "string") return;
      await flushSettings();
      viewRequest.current += 1;
      const v = await api.setInstallDir(dir);
      viewRequest.current += 1;
      acceptView(v);
      setNotice(`Leila now installs to ${v.config.installDir}`);
    } catch (e) {
      setNotice(String(e));
    } finally {
      actionPending.current = false;
    }
  };

  const [starterAsk, setStarterAsk] = useState<null | "launch" | "build">(null);

  const answerStarter = async (yes: boolean) => {
    const then = starterAsk;
    const current = viewRef.current;
    if (!then || !current || operationBusy()) return;
    setStarterAsk(null);
    if (changeOptions({ ...current.config.options, starterPipelines: yes })) await startAction(then);
  };

  const launch = async () => {
    if (!viewRef.current || operationBusy()) return;
    if (viewRef.current.config.options.starterPipelines == null) return setStarterAsk("launch");
    await startAction("launch");
  };

  const buildShaders = async () => {
    if (!viewRef.current || operationBusy()) return;
    if (viewRef.current.config.options.starterPipelines == null) return setStarterAsk("build");
    await startAction("build");
  };

  const startAction = async (kind: "launch" | "build") => {
    if (operationBusy()) return;
    actionPending.current = true;
    // A delayed preset/recommendation response cannot apply after this launch.
    optionIntent.current += 1;
    cancelSaveTimer();
    updateStatus({ state: "preparing", message: "Saving settings" });
    setProgress({ stage: "start", label: "Saving settings", detail: "", current: 0, total: 0 });
    try {
      await settingsSaves.afterSave(async (saved) => {
        acceptSaved(saved);
        const message = kind === "launch" ? "Getting ready" : "Building shaders";
        updateStatus({ state: "preparing", message });
        setProgress({ stage: "start", label: message, detail: "", current: 0, total: 0 });
        await (kind === "launch" ? api.launch() : api.buildShaders());
      });
    } catch (e) {
      const message = settingsSaves.dirty ? `Settings could not be saved: ${String(e)}` : String(e);
      updateStatus({ state: "error", message });
      setProgress(null);
      setNotice(message);
    } finally {
      actionPending.current = false;
    }
  };

  const applyPreset = async (name: string) => {
    if (operationBusy()) {
      setNotice("Wait for the current operation to finish before changing settings.");
      return;
    }
    const intent = ++optionIntent.current;
    try {
      const graphics = await api.preset(name);
      if (intent !== optionIntent.current || !viewRef.current) return;
      const o = viewRef.current.config.options;
      const max = name === "max" ? { console: "series-s", dlss: o.dlss === "off" ? "off" : "ultraperformance", frameGen: "off", rayTracing: false, waterLight: false } : o.dlss === "ultraperformance" ? { dlss: "performance" } : {};
      changeOptions({ ...o, preset: name, graphics, ...max });
    } catch (error) {
      setNotice(String(error));
    }
  };

  const applyRecommended = async () => {
    if (operationBusy()) {
      setNotice("Wait for the current operation to finish before changing settings.");
      return;
    }
    const intent = ++optionIntent.current;
    try {
      await flushSettings();
      const options = await api.recommended();
      if (intent !== optionIntent.current) return;
      if (changeOptions(options)) setNotice("Suggested settings applied");
    } catch (error) {
      setNotice(String(error));
    }
  };

  const preloadAgain = async () => {
    if (operationBusy()) return;
    actionPending.current = true;
    optionIntent.current += 1;
    try {
      await flushSettings();
      viewRequest.current += 1;
      const next = await api.preloadAgain();
      viewRequest.current += 1;
      acceptView(next);
      setNotice("Shaders will be preloaded on the next launch");
    } catch (error) {
      setNotice(String(error));
    } finally {
      actionPending.current = false;
    }
  };

  return (
    <MotionConfig reducedMotion="never">
      <div className="relative flex h-screen select-none flex-col overflow-hidden text-[var(--fg)]">
        <Backdrop still={status.state === "running" || !focused} />
        <ButtonEffects />
        <TitleBar />
        <div className="relative z-10 flex min-h-0 flex-1">
          <SideRail screen={screen} navigate={setScreen} version={view?.appVersion} />
          <main className="relative flex-1 overflow-hidden">
            <AnimatePresence mode="wait">
              <motion.div key={screen} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.25, ease: "easeInOut" }} className="screen-stage">
                {view &&
                  (screen === "play" ? (
                    <Play
                      view={view}
                      report={report}
                      onOptions={changeOptions}
                      onPreset={(n) => void applyPreset(n)}
                      status={status}
                      progress={progress}
                      diagnostics={diagnostics}
                      onDiagnostics={() => void api.showDiagnostics().catch((e) => setNotice(String(e)))}
                      onLibrary={() => setScreen("library")}
                      onSettings={() => setScreen("settings")}
                      onPrerequisites={() => setPrereqs(true)}
                      onLaunch={() => void launch()}
                      onBuildShaders={() => void buildShaders()}
                      onStop={() => void api.stop().catch((e) => setNotice(String(e)))}
                    />
                  ) : screen === "library" ? (
                    <Library
                      view={view}
                      status={status}
                      onPlay={() => {
                        setScreen("play");
                        void launch();
                      }}
                      onAddBuild={() => setAddBuild(true)}
                      onDirectory={() => void pickDirectory()}
                      onPrerequisites={() => setPrereqs(true)}
                      onCredits={() => setCredits(true)}
                      onOpen={(w) => void api.openFolder(w).catch((e) => setNotice(String(e)))}
                    />
                  ) : (
                    <Settings
                      view={view}
                      report={report}
                      onChange={changeOptions}
                      onPreset={(n) => void applyPreset(n)}
                      onRecommended={() => void applyRecommended()}
                      onPreloadAgain={() => void preloadAgain()}
                      onOpen={(w) => void api.openFolder(w).catch((e) => setNotice(String(e)))}
                      onCredits={() => setCredits(true)}
                    />
                  ))}
              </motion.div>
            </AnimatePresence>
          </main>
        </div>

        {addBuild && (
          <Dialog title="Add your build" onClose={() => setAddBuild(false)}>
            <div className="dialog-body">
              <p>Pick the folder with game_scarlett_master.exe.</p>
              <div className="folder-guide">{"Your game folder /   <- select this folder\n  game_scarlett_master.exe\n  the rest of the game's files"}</div>
              <p className="muted">Leila does not include the game. Use your own copy.</p>
              {buildError && <p className="inline-notice error">{buildError}</p>}
              <button className="primary-button" onClick={() => void pickBuild()}>
                <FolderSearch size={15} /> Choose folder
              </button>
            </div>
          </Dialog>
        )}

        {prereqs && (
          <Prerequisites
            progress={progress}
            onClose={() => {
              setPrereqs(false);
              void refresh();
            }}
          />
        )}
        {credits && <Credits onClose={() => setCredits(false)} />}
        {starterAsk && (
          <Dialog title="Build pipelines ahead?" onClose={() => setStarterAsk(null)}>
            <div className="dialog-body">
              <p>
                Without this, your first game session builds what the game needs as you play: stutters, missing objects and grey textures
                until the next launch.
              </p>
              <p>
                Leila comes with a list of the pipelines the game uses while it loads and while you play. With it, they are built before your
                first session, so the first one plays like the second. The list holds names and settings only, no game files: the shaders come
                from your own copy.
              </p>
              <p className="muted">The first preload takes about 10 to 15 minutes longer, once. You can change this in Settings, Engine.</p>
              <div className="flex gap-2">
                <button className="primary-button" onClick={() => void answerStarter(true)}>
                  Yes, build them
                </button>
                <button className="secondary-button" onClick={() => void answerStarter(false)}>
                  No thanks
                </button>
              </div>
            </div>
          </Dialog>
        )}

        <AnimatePresence>
          {notice && (
            <motion.div
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: 10 }}
              className="panel fixed bottom-6 left-1/2 z-50 -translate-x-1/2 px-4 py-2.5 text-[12px]"
            >
              {notice}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </MotionConfig>
  );
}
