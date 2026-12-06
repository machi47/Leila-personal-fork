// Uses only Windows/.NET Framework APIs available with Windows PowerShell 5.1.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

namespace LeilaPerformance {
    public sealed class LoggedProcess : IDisposable {
        private readonly object stdoutGate = new object();
        private readonly object stderrGate = new object();
        private readonly object finishGate = new object();
        private readonly List<string> errors = new List<string>();
        private StreamWriter stdout;
        private StreamWriter stderr;
        private Process process;
        private bool finished;
        private bool disposed;

        private void Record(StreamWriter writer, object gate, string line) {
            if (line == null) return;
            try { lock (gate) { writer.WriteLine(line); writer.Flush(); } }
            catch (Exception ex) { lock (errors) { if (errors.Count < 20) errors.Add(ex.Message); } }
        }

        public void Start(string executable, string arguments, string directory,
                          IDictionary environment, string stdoutFile, string stderrFile) {
            if (disposed) throw new ObjectDisposedException("LoggedProcess");
            if (process != null) throw new InvalidOperationException("Process already started.");
            stdout = new StreamWriter(new FileStream(stdoutFile, FileMode.CreateNew, FileAccess.Write, FileShare.ReadWrite), new UTF8Encoding(false));
            try { stderr = new StreamWriter(new FileStream(stderrFile, FileMode.CreateNew, FileAccess.Write, FileShare.ReadWrite), new UTF8Encoding(false)); }
            catch { stdout.Dispose(); throw; }
            var info = new ProcessStartInfo(executable, arguments) {
                WorkingDirectory = directory, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true
            };
            var remove = new List<string>();
            foreach (string key in info.EnvironmentVariables.Keys) {
                if (key.StartsWith("LEILA_", StringComparison.OrdinalIgnoreCase) ||
                    key.StartsWith("VICTORY_", StringComparison.OrdinalIgnoreCase)) remove.Add(key);
            }
            foreach (string key in remove) info.EnvironmentVariables.Remove(key);
            if (environment != null) foreach (DictionaryEntry item in environment) {
                info.EnvironmentVariables[Convert.ToString(item.Key)] = Convert.ToString(item.Value);
            }
            process = new Process { StartInfo = info };
            process.OutputDataReceived += (sender, e) => Record(stdout, stdoutGate, e.Data);
            process.ErrorDataReceived += (sender, e) => Record(stderr, stderrGate, e.Data);
            try {
                if (!process.Start()) throw new InvalidOperationException("Windows did not start the runtime.");
                process.BeginOutputReadLine(); process.BeginErrorReadLine();
            } catch { stdout.Dispose(); stderr.Dispose(); process.Dispose(); process = null; throw; }
        }

        public int Id { get { return process.Id; } }
        public bool HasStarted { get { return process != null; } }
        public bool HasExited { get { return process != null && process.HasExited; } }
        public int ExitCode { get { return process.ExitCode; } }
        public string[] LoggingErrors { get { lock (errors) { return errors.ToArray(); } } }
        public bool WaitForExit(int milliseconds) {
            bool exited = process.WaitForExit(milliseconds);
            if (exited) Finish();
            return exited;
        }
        public void StopProbe() { if (process != null && !process.HasExited) process.Kill(); }
        public void Finish() {
            lock (finishGate) {
                if (disposed || finished || process == null || !process.HasExited) return;
                process.WaitForExit(); // Drain both async output readers after process exit.
                // Completion releases the write handles as well as flushing.
                // Windows readers such as File.ReadAllText/ReadAllLines use
                // FileShare.Read, which cannot coexist with an open writer.
                try { lock (stdoutGate) { stdout.Dispose(); } }
                finally { lock (stderrGate) { stderr.Dispose(); } }
                finished = true;
            }
        }
        public void Dispose() {
            lock (finishGate) {
                if (disposed) return;
                if (process != null && !process.HasExited) return; // Never terminate an active game.
                Finish();
                if (stdout != null) { lock (stdoutGate) { stdout.Dispose(); } }
                if (stderr != null) { lock (stderrGate) { stderr.Dispose(); } }
                if (process != null) process.Dispose();
                disposed = true;
            }
        }
    }

    public sealed class CaptureForm : Form {
        private const int HotkeyId = 0x4c50;
        public event EventHandler CaptureHotkey;
        public bool HotkeyRegistered { get; private set; }
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hWnd, int id, uint modifiers, uint key);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool UnregisterHotKey(IntPtr hWnd, int id);
        protected override void OnHandleCreated(EventArgs e) {
            base.OnHandleCreated(e);
            // Ctrl + Alt + F8, MOD_NOREPEAT.
            HotkeyRegistered = RegisterHotKey(Handle, HotkeyId, 0x4003, 0x77);
        }
        protected override void OnHandleDestroyed(EventArgs e) {
            if (HotkeyRegistered) UnregisterHotKey(Handle, HotkeyId);
            base.OnHandleDestroyed(e);
        }
        protected override void WndProc(ref Message m) {
            if (m.Msg == 0x0312 && m.WParam.ToInt32() == HotkeyId) {
                EventHandler handler = CaptureHotkey;
                if (handler != null) handler(this, EventArgs.Empty);
            }
            base.WndProc(ref m);
        }
    }
}
