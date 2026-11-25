# OS Integration, Keystroke Injection & Low-Level Hooks
## Native Windows 10 & 11 Input Subsystems, Focus Safety, and Interop Matrix

---

## 1. Overview & Architectural Challenges

Voice dictation on the Windows desktop operates under a fundamentally different model than traditional GUI applications:
1. **Focus Preservation:** The voice application must receive user hotkeys and display dynamic feedback without ever stealing input keyboard focus (`SetFocus`) from the target application.
2. **Layout Invariance:** The user may be using QWERTY, Dvorak, AZERTY, or a non-Latin input locale. Synthesizing keystrokes via virtual key codes (`VK_*`) causes characters to become garbled.
3. **Target Diversity:** Desktop applications use radically different input architectures—native Win32 edit controls, Chromium Blink web views, custom Electron text surfaces, Terminal ConPTY consoles, and Remote Desktop virtual channels.
4. **Elevation Boundaries (UIPI):** Standard user processes cannot send synthetic input to elevated Administrator windows.

yap solves these challenges through a unified input orchestration layer implemented in Rust (`crates/yap-injector` and `crates/yap-hotkey`).

---

## 2. Per-Application Strategy Matrix

Desktop applications handle synthetic keystrokes and clipboard operations differently. yap maintains an adaptive injection strategy matrix evaluated dynamically against the active foreground window:

| Target Application | Architecture / Input Engine | Preferred Injection Strategy | Optimal Cadence / Delay | Specific Caveats & Edge Cases |
| :--- | :--- | :--- | :---: | :--- |
| **Notepad / Notepad++** | Standard Win32 `EDIT` control / Scintilla C++ | **Direct `SendInput` (Unicode)** for all lengths | 0ms (Burst) | Ultra-fast; handles raw Unicode glyphs seamlessly. |
| **VS Code (Monaco Editor)** | Electron / Chromium Blink + Canvas DOM | **Hybrid**: `SendInput` (< 200 chars), **Clipboard Paste** (>= 200 chars) | 0.5ms inter-key for SendInput | Pasting large blocks via `SendInput` can trigger auto-closing brackets or extension multi-cursor race conditions. |
| **Google Chrome / Edge** | Chromium Blink Web DOM (contenteditable) | **Hybrid**: `SendInput` (< 200 chars), **Clipboard Paste** (>= 200 chars) | 1.0ms inter-key for SendInput | Google Docs / Notion handle `WM_PASTE` or synthetic `Ctrl+V` much more cleanly than high-velocity SendInput bursts. |
| **Slack / Discord** | Electron / Lexical / Slate.js Rich Text | **Safe Clipboard Paste** prioritized for sentences | 15ms clipboard hold | Rapid `SendInput` Unicode can trigger character transposition due to rich text asynchronous syntax parser debounce. |
| **Microsoft Word / Office 365** | Custom Office RichEdit Engine | **Hybrid**: `SendInput` for inline edits; **Clipboard Paste** for multi-line blocks | 20ms clipboard hold | Direct `SendInput` works well for inline words. Multi-line paragraphs require clipboard paste to preserve paragraph styling. |
| **Windows Terminal / PowerShell**| ConPTY / Win32 Console Window | **Direct `SendInput` (Unicode)** or **Safe Clipboard** | 0ms (Burst) | Windows Terminal properly supports bracketed paste (`\x1b[200~` ... `\x1b[201~`). `SendInput` directly delivers UTF-16 characters. |
| **Remote Desktop (RDP / Citrix)**| Remote Desktop Virtual Channel / mstsc.exe | **Safe Clipboard Paste** (Mandatory) | 35ms clipboard hold | Direct `SendInput` over high-latency network RDP sessions frequently drops characters. Clipboard sync channels are reliable. |
| **UWP / Windows App SDK (WinUI 3)**| CoreWindow / XAML `TextBox` / Modern Settings | **Direct `SendInput` (Unicode)** | 0.5ms inter-key | `SendInput` with `KEYEVENTF_UNICODE` works reliably. Clipboard paste requires checking that focus wasn't shifted. |

---

## 3. Win32 Hook Architecture & Low-Level Event Handling

### 3.1 Dedicated Hook Thread & Message Pump
Global hotkeys are intercepted via a low-level keyboard hook registered with `SetWindowsHookExW(WH_KEYBOARD_LL, ...)`:
- **Operating System Timeout (LowLevelHooksTimeout):** Windows monitors the execution time of low-level hooks. If a hook callback does not return within the registry-configured threshold (typically 25ms to 50ms), Windows silently removes the hook from the global hook chain!
- **Strict Architectural Rule:** The hook callback must **NEVER** perform heap allocations, disk I/O, IPC calls, or audio operations. It must execute only bitwise masks and atomic operations, immediately delegating work to worker threads via lock-free channels.

```rust
// Dedicated hook thread entrypoint in crates/yap-hotkey
pub fn run_hook_thread(sender: crossbeam_channel::Sender<HotkeyEvent>) {
    std::thread::Builder::new()
        .name("yap-hook".into())
        .spawn(move || {
            unsafe {
                let hook_id = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(low_level_keyboard_proc),
                    GetModuleHandleW(std::ptr::null()),
                    0
                );
                
                // Dedicated Win32 message pump
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                
                UnhookWindowsHookEx(hook_id);
            }
        })
        .expect("Failed to spawn hook thread");
}
```

### 3.2 Win32 Hook Latency Reality
Global hotkey detection latency from physical switch contact to callback invocation is **0.12ms to 0.20ms**. This latency is governed strictly by the Windows kernel input dispatcher and hardware USB HID polling rate (125Hz to 1,000Hz). It is identical across all programming languages and desktop frameworks.

---

## 4. Caps Lock 250ms Single Threshold with Event Swallowing & Synthetic Re-Toggle

The physical `Caps Lock` key is an ergonomically ideal push-to-talk trigger because it rests directly under the user's left hand on standard keyboards. However, naive implementation triggers the hardware Caps Lock state and keyboard LED on every press.

yap implements a **250ms single-threshold state machine** that provides transparent dual-action behavior:

```mermaid
flowchart TD
    KEY_DOWN["Caps Lock Key-Down (WH_KEYBOARD_LL)"] --> SWALLOW_DOWN["Swallow Key-Down Event\n(return 1)\nRecord timestamp_down"]
    SWALLOW_DOWN --> WAIT["Await Physical Key-Up or Timer Tick"]
    
    WAIT --> TIMEOUT{Hold Duration >= 250ms?}
    
    TIMEOUT -- "YES (Held >= 250ms)" --> PTT_MODE["ENTER PUSH-TO-TALK MODE\n1. HUD Morphs to 'Listening'\n2. Audio Stream Captures Speech\n3. Caps Lock State NOT Changed"]
    
    PTT_MODE --> KEY_UP_PTT["Caps Lock Key-Up"]
    KEY_UP_PTT --> SWALLOW_UP_PTT["Swallow Key-Up Event\n(return 1)\nTrigger Whisper Inference & Injection\nCaps Lock LED remains unchanged!"]

    TIMEOUT -- "NO (Released < 250ms)" --> TAP_MODE["USER INTENDED NORMAL CAPS LOCK TOGGLE\n1. Swallow original physical Key-Up (return 1)\n2. Synthesize Synthetic Caps Lock Down + Up\n(Tagged with custom dwExtraInfo = 0x57484953)"]
    
    TAP_MODE --> PASS_THRU["Hook inspects dwExtraInfo:\nMatches 0x57484953 -> CallNextHookEx\nOS toggles Caps Lock LED normally!"]
```

### 4.1 Implementation Mechanism
```rust
const yap_EXTRA_INFO: usize = 0x57484953; // "WHIS" marker

unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM
) -> LRESULT {
    if n_code >= 0 {
        let kbd = *(l_param as *const KBDLLHOOKSTRUCT);
        
        // Pass through our own synthetic events to allow OS Caps Lock toggle
        if kbd.dwExtraInfo == yap_EXTRA_INFO {
            return CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param);
        }

        if kbd.vkCode == VK_CAPITAL as u32 {
            let now = std::time::Instant::now();
            
            if w_param == WM_KEYDOWN as usize || w_param == WM_SYSKEYDOWN as usize {
                if !CAPS_STATE.is_pressed.swap(true, Ordering::SeqCst) {
                    CAPS_STATE.press_time.store(now);
                    // Swallow event so Windows does not toggle Caps Lock LED
                    return 1;
                }
                return 1;
            } else if w_param == WM_KEYUP as usize || w_param == WM_SYSKEYUP as usize {
                CAPS_STATE.is_pressed.store(false, Ordering::SeqCst);
                let duration = now.duration_since(CAPS_STATE.press_time.load());
                
                if duration >= Duration::from_millis(250) {
                    // Push-to-Talk completed: swallow keyup, trigger stop_recording
                    HOTKEY_SENDER.send(HotkeyEvent::PushToTalkRelease);
                    return 1;
                } else {
                    // Quick tap (<250ms): User intended normal Caps Lock toggle!
                    HOTKEY_SENDER.send(HotkeyEvent::NormalTap);
                    synthesize_caps_toggle();
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param)
}

fn synthesize_caps_toggle() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_CAPITAL,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: yap_EXTRA_INFO,
                }
            }
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_CAPITAL,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: yap_EXTRA_INFO,
                }
            }
        }
    ];
    unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32); }
}
```

---

## 5. Modifier Release Algorithm

### 5.1 The "Stuck Modifier" Catastrophe
When a user activates dictation via a chorded hotkey (e.g., `Alt + Space`, `Win + H`, or `Ctrl + Shift`), they physically release the keys upon finishing their utterance. However:
1. Physical key release and OS hook processing can lag behind neural transcription completion.
2. If yap immediately synthesizes a `Ctrl + V` paste command while the user's thumb is still resting on the physical `Alt` key, the target application receives **`Ctrl + Alt + V`**!
3. In VS Code or Word, `Ctrl + Alt + V` triggers special dialogs, column selection, or paste-special formatting rather than inserting text.

### 5.2 Algorithmic Verification via `GetAsyncKeyState`
Before executing any synthetic paste operation, yap queries hardware key states and enforces complete modifier release:

```rust
pub fn wait_for_modifiers_released(timeout: Duration) -> bool {
    let start = std::time::Instant::now();
    let modifiers = [
        VK_CONTROL, VK_LCONTROL, VK_RCONTROL,
        VK_MENU,    VK_LMENU,    VK_RMENU,    // Alt keys
        VK_SHIFT,   VK_LSHIFT,   VK_RSHIFT,
        VK_LWIN,    VK_RWIN,
    ];

    while start.elapsed() < timeout {
        let any_pressed = modifiers.iter().any(|&vk| {
            unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
        });

        if !any_pressed {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }

    // Fallback: Synthesize explicit KEYUP events for any lingering modifiers
    force_release_all_modifiers(&modifiers);
    false
}

fn force_release_all_modifiers(modifiers: &[u16]) {
    let mut inputs = Vec::new();
    for &vk in modifiers {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: yap_EXTRA_INFO,
                }
            }
        });
    }
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}
```

---

## 6. The Hybrid Text Injection Pipeline

yap dynamically selects between two injection paths based on text volume and the target process:

```
                  [ Clean, Formatted UTF-8 Text ]
                                 │
                   Length >= 200 characters OR
                   Slack / RDP Target Detected?
                                 │
                 ┌───────────────┴───────────────┐
                 ▼ (YES)                         ▼ (NO)
     [ Safe Clipboard Swap ]            [ Win32 SendInput Unicode ]
     - OpenClipboard retry loop         - Zero clipboard mutation
     - Backup CF_UNICODETEXT            - KEYEVENTF_UNICODE
     - SetClipboardData                 - Layout-independent
     - Modifier release check           - 0.5ms inter-key cadence
     - Fire synthetic Ctrl + V          - High-speed inline typing
     - 20ms target settle delay
     - Restore original clipboard
```

### 6.1 Path A: `SendInput` with `KEYEVENTF_UNICODE` (< 200 Characters)
- Directly emits UTF-16 code units via `KEYBDINPUT.wScan`.
- Sets `dwFlags = KEYEVENTF_UNICODE`. `wVk` is set to 0.
- **Zero Clipboard Pollution:** Leaves user's clipboard history (`Win + V`) completely untouched.
- **Layout Independent:** Emits exact unicode characters regardless of whether the user's active keyboard layout is US QWERTY, German QWERTZ, French AZERTY, or Russian Cyrillic.

### 6.2 Path B: Safe Clipboard Swap & Restore (>= 200 Characters)
1. **Exponential Retry Loop:** Invokes `OpenClipboard(std::ptr::null_mut())` with up to 5 retries (2ms to 10ms exponential backoff) to handle clipboard lock contention caused by clipboard managers.
2. **Backup:** Reads existing clipboard content format `CF_UNICODETEXT` into memory.
3. **Write:** Allocates global movable memory (`GlobalAlloc(GMEM_MOVEABLE, ...)`), copies new UTF-16 text, and passes ownership to `SetClipboardData(CF_UNICODETEXT, hMem)`.
4. **Close:** Closes clipboard immediately.
5. **Verify Modifiers:** Calls `wait_for_modifiers_released(Duration::from_millis(50))`.
6. **Synthesize `Ctrl + V`:** Sends key-down and key-up for `VK_CONTROL` and `0x56` ('V').
7. **Settle & Restore:** Waits 20ms for the target application to process the paste message (`WM_PASTE`), then re-opens the clipboard and restores the original backup, preserving clipboard history.

---

## 7. UIPI (User Interface Privilege Isolation) Elevation Boundaries

### 7.1 The UIPI Barrier
Windows User Interface Privilege Isolation (UIPI) prohibits lower-integrity processes from sending window messages or synthetic input (`SendInput`) to higher-integrity processes.
- If a user opens an **Elevated Command Prompt**, **PowerShell as Administrator**, **Task Manager**, or an **IDE launched as Administrator**, standard user applications cannot type into them.

### 7.2 The `uiAccess` Architectural Solution
yap resolves UIPI restrictions through two supported modes:

#### Mode 1: Production UIAccess Application Manifest
In production releases, the application binary manifest requests `uiAccess="true"`:
```xml
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="true"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
```

**Requirements enforced by the Windows kernel for `uiAccess`:**
1. The binary **must be digitally signed** by a certificate that chains to a trusted root certificate in the local system's Trusted Root Certification Authorities store.
2. The binary **must reside in a secure filesystem directory**: either `%ProgramFiles%`, `%ProgramFiles(x86)%`, or `%SystemRoot%\System32`.

#### Mode 2: Runtime Elevation Detection & User Feedback
If running in standard portable mode without `uiAccess`, yap inspects the target process before injection:

```rust
pub fn is_target_process_elevated(hwnd: HWND) -> bool {
    unsafe {
        let mut process_id: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut process_id);
        
        let process_handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id
        );
        if process_handle == 0 {
            // Access denied opening process handle -> target is elevated!
            return true;
        }

        let mut token: HANDLE = 0;
        if OpenProcessToken(process_handle, TOKEN_QUERY, &mut token) != 0 {
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut size: u32 = 0;
            GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut _,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size
            );
            CloseHandle(token);
            CloseHandle(process_handle);
            return elevation.TokenIsElevated != 0;
        }
        CloseHandle(process_handle);
        false
    }
}
```
If the target is elevated and yap cannot inject, the HUD displays an informative amber warning: *"Elevated window detected. Run yap as Administrator to dictate here."*

---

## 8. OS Integration Troubleshooting Matrix

| Issue / Symptom | Root Cause | Engineering Resolution |
| :--- | :--- | :--- |
| **No text injected into Command Prompt or Admin IDE** | UIPI boundary blocking `SendInput`. | Sign binary and install into `C:\Program Files\yap` with `uiAccess="true"` manifest, or launch yap as Administrator. |
| **Pasting triggers `Ctrl+Alt+V` or strange shortcut dialogs** | Physical modifier key still registered during synthetic paste. | Verify modifier release algorithm (`wait_for_modifiers_released`) is executing before firing synthetic `Ctrl+V`. |
| **Characters garbled or wrong characters typed on German/French layout** | Naive injection using `wVk` virtual key codes. | Use `SendInput` with `KEYEVENTF_UNICODE` (`wScan = utf16_char, wVk = 0`), which bypasses active keyboard layouts entirely. |
| **Caps Lock LED toggles intermittently during Push-to-Talk** | Hook callback latency exceeded OS timeout, causing Windows to bypass hook. | Ensure `WH_KEYBOARD_LL` callback performs zero heap allocations or blocking operations. |
| **HUD flickers or shows black background on window un-hide** | DWM composition disabled or WebView2 background color not set to transparent. | Call `ICoreWebView2Controller::put_DefaultBackgroundColor(0x00000000)` and verify DWM acrylic backdrop attributes are applied. |
