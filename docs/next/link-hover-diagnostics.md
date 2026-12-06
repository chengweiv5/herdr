# Link-hover diagnostics (local fork)

This is an opt-in diagnostic for the `local-patch` fork. Link hover feedback
requires Ctrl, matching Ctrl-click activation. Enabling diagnostics does not
change click routing, mouse capture, wire formats, or plugin priority.
Do not restart the remote server to use it.

## Run on the client machine

In a new **local terminal tab**, outside SSH and outside an existing Herdr pane:

```sh
# In your existing local-patch source checkout:
git pull --ff-only origin local-patch
cargo build --release --locked

# Replace HOST with your usual SSH target. Use the freshly built binary directly.
HERDR_LOG=error,herdr_link_hover=debug ./target/release/herdr --remote HOST
```

The build requires the same Rust toolchain and Zig 0.16.0 as the original patch.
There is no need to replace the installed binary. Do not approve a remote server
restart/update if offered; stop and investigate that separately.

In a plain shell pane, print a static labeled link:

```sh
printf '\033]8;;https://example.com\033\\手形测试\033]8;;\033\\\n'
```

Move over the label normally: Herdr must not request a hand. Keep the mouse
still and press Ctrl: a hand is expected on a host that confirmed enhanced
keyboard reporting. Release Ctrl without moving: the pointer must reset.
Also check the existing Ctrl-movement path. Hosts that do not confirm the needed
keyboard flags retain the mouse-movement fallback. Move away once. Detach with **Ctrl+B, then Q**; do not stop the server.

Collect only diagnostic records on the **client machine**:

```sh
grep 'herdr_link_hover:' "${XDG_CONFIG_HOME:-$HOME/.config}/herdr/herdr-client.log" | tail -n 160
```

For a debug build, replace the **log-directory component** `herdr` with
`herdr-dev`; the executable is still named `herdr`. With an explicit named
session, the log is under `herdr/sessions/<name>/herdr-client.log`. Existing
Herdr log rotation applies (5 MiB limit); collect promptly after reproducing.
The `enabled` record identifies the client PID and diagnostic version.

To turn diagnostics off, launch again without the `HERDR_LOG` override. Nothing
is written to configuration. Do not enable broad `herdr=debug` or `herdr=trace`
when sharing a report: other targets have different privacy properties.

## Read the stages

| Stage | What it establishes |
| --- | --- |
| `enabled` | This client contains the diagnostic and the filter is active. |
| `keyboard_probe` | Accepted keyboard flags, probe completion, and whether full modifier reporting was confirmed. |
| `keyboard_mode` | Whether the client switched report-all on/off; only confirmed full-capability hosts use it automatically for captured hover. |
| `modifier_key` | A modifier event recomputed feedback at the last real pointer position; no synthetic mouse packet is sent to the pane. |
| `mouse_input` | A Unix SGR mouse packet was framed; shows raw 1-based coordinates, cell/pixel mode and available pixel geometry. Missing geometry in pixel mode is marked `dropped`. |
| `hover_input` | The shell received a mouse event with 0-based cell coordinates. Shows capture, mode, focus, overlay, popup, drag/gesture gates, and pane-hit count. |
| `hover_rejected` | The early return: Ctrl not held (`control_required`), input gate, outside pane, missing surface pane, or stale target. |
| `hover_target` | Pane-local coordinates, rectangles, content/projection revisions, boot equality, and whether the target is current. |
| `local_metadata` | Whether the cell exists and has a hyperlink index; link-table size. Does not include the cell text or URI. |
| `hover_prepared` / `hover_cached` | A local link or a Ctrl-hover candidate was prepared/reused. Region count may still be zero. |
| `resolve_requested` / `resolve_pending` / `resolve_unavailable` / `resolve_stale` | Whether the optional Ctrl-hover lookup can run. An online but unavailable endpoint does not advertise the method. |
| `resolve_completed` / `resolve_applied` | Lookup success/failure, whether its target is still current, and the accepted region count. Error text is not recorded. |
| `hover_cleared` / `hover_invalidated` | Hover state was removed or became stale. |
| `presentation_deferred` | Full-frame presentation is frozen, or a patch must fall back to a full repaint. |
| `pointer_decision` | Desired hand state, previous state, capture flags and valid-hover state before output. |
| `pointer_committed` | Output flushed successfully. `changed=true` means OSC 22 was written; `changed=false` means the existing state was retained. |

`mouse_input` is Unix-specific; the shell and pointer records are shared by all
platforms. A pointer decision alone does not prove output succeeded or that the
terminal displayed a hand.

## Keyboard compatibility

The client briefly probes Kitty flags 31, requires a complete reply confirming
all five flags (including alternate keys and associated text), then restores the
base flags 7. With mouse capture enabled, a confirmed host uses the existing
report-all path so standalone Ctrl presses and releases reach Herdr. Partial or
silent hosts do not automatically enable this mode. Existing pane-requested and
prefix/navigation keyboard modes are preserved. Exit restores the prior host
keyboard stack. No global OS keyboard hook or key-state polling is used.

The saved pointer position is discarded on focus loss, terminal resize, endpoint
reset, surface invalidation (including pixel-only resize), mouse-capture changes,
or unconvertible pixel coordinates. After these
transitions, a fresh mouse event is required before a modifier can enable hover.
Keyboard feedback resolves against the current frame/hit map, never a saved URL.

Input conformance tests compare report-all host keys against ten pane keyboard
protocols and check IME commits and held-key releases. These are byte-level tests,
not a substitute for macOS IME/Option-key GUI verification.

## Privacy and validation boundary

The dedicated target records only fixed stage/reason names, mouse coordinates
and modifiers, geometry, counters, revisions, booleans, mode and process ID.
It does **not** record raw input bytes, typed/pasted text, terminal cell text,
link URLs, pane titles, or endpoint response/error bodies. The collection command
filters out other log targets; the complete existing log can contain unrelated
records and should not be shared wholesale.

The isolated PTY tests cover Ctrl-hover, negotiated modifier-only press/release
with no intervening mouse motion, leaving a link, Ctrl lookup, a focus-loss
rejection, default-off logging, and privacy sentinels in a URL,
a label, and typed text. The remote test exercises the real local client,
remote bridge and isolated server through a fake SSH transport; it does not test
SSH authentication or macOS/iTerm2 GUI behavior.

For isolated compatibility experiments, `HERDR_TEST_SERVER_BINARY` selects the
server/bridge executable in `tests/client_mode.rs`; it does not attach to a
running server. `HERDR_TEST_POINTER_CONFIG` supplies the pointer fixture's TOML
instead of `onboarding = false`. Both affect only the test processes, whose
configuration, state, sockets and SSH shim live in temporary directories.
