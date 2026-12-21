# Bitwarden Desktop Next tray diagnosis

On 19 December 2026, double-clicking the Windows tray icon did not bring the Bitwarden window back.

## Confirmed UI freeze

Windows repeatedly reported that `bitwarden-desktop-next-windows-x64.exe` (PID 29008) was running but unresponsive. Both the tray window (`tray_icon_app`) and the UI event target (`Winit Thread Event Target`) were on thread 29012. Windows marked both as hung. This explains why the app could not respond to tray clicks during the checks.

Windows wait-chain analysis detected no cycle. The checks did not establish what blocked the UI thread or whether the double-click triggered the freeze.

## Separate double-click behavior

In the workspace source, `crates/desktop/src/services/tray/native.rs` sends `ToggleShowHide` on each left-button release. In `crates/desktop/src/core/desktop.rs`, `toggle_tray()` flips `self.hidden` for each successful toggle.

If both releases of a double-click reach a responsive app, the first can show the window and the second can hide it again. A single left-click is enough to toggle visibility. The checks did not establish whether either release was processed during this incident or whether the installed executable matches the workspace source.

## Root cause confirmed by live stack inspection

When Bitwarden hides the main window, `crates/desktop/src/ui/mod.rs` requests that the viewport close. After `eframe::run_native` returns, the loop in `crates/desktop/src/ui/window_loop.rs:201` calls `wake.wait(epoch)` while no window is needed.

Two samples of UI thread 29012 showed `KERNELBASE!WaitOnAddress` with the same application return offset `+0x8936ce`. The call uses an infinite timeout. The compiled wait loop's error path contains Rust source metadata for `crates/desktop/src/ui/window_loop.rs:47:46`, matching `self.changed.wait(state).unwrap()`.

That condition-variable wait does not dispatch Windows messages. Thread 29012 also owns the tray icon's native window. Until that thread processes the click, the tray handler cannot send the action that would wake the app. A background notification can wake the condition variable, but the hidden loop can go straight back to waiting without dispatching pending Windows messages.

This explains why even one click can fail. The double-toggle possibility is separate. The observed freeze does not require a lock cycle or a double-click.
