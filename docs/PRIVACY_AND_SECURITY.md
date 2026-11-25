# Privacy, Security & Code Signing Architecture
## Zero-Trust Local Audio Processing, Context Protection, and Antivirus Compliance

---

## 1. Zero-Trust Privacy Philosophy

Voice dictation software handles the most sensitive data stream a user generates: spoken stream-of-consciousness thought, confidential emails, internal source code, passwords, and personal messages.

yap is architected under a **Zero-Trust, Local-First Privacy Model**:
1. **Local Neural Processing:** All acoustic feature extraction, Silero VAD evaluation, Whisper transcription, and Tier 1/Tier 2 post-processing execute **100% locally on user hardware**.
2. **Zero Telemetry by Default:** No audio packets, transcription tokens, keystroke logs, or telemetry payloads are transmitted to any cloud server.
3. **Volatile Memory Model:** Audio buffers are captured, processed, and immediately zeroized in RAM without ever touching physical non-volatile disk storage.

```
+─────────────────────────────────────────────────────────────────────────────+
|                         yap PRIVACY BOUNDARY                        |
|                                                                             |
|      LOCAL MACHINE BOUNDARY (Zero Outbound Network Traffic)                 |
|   ┌─────────────────────────────────────────────────────────────────────┐   |
|   │ [Microphone] ─► [WASAPI RAM Buffer] ─► [whisper.cpp Engine]         │   |
|   │                         │                       │                   │   |
|   │                         ▼                       ▼                   │   |
|   │                 [Zeroize on Drop]      [Direct Keystroke Injection] │   |
|   │                         │                       │                   │   |
|   │                         ▼                       ▼                   │   |
|   │                 [Purged from RAM]       [Target Application Window] │   |
|   └─────────────────────────────────────────────────────────────────────┘   |
|                                ║                                            |
|                                ╬══► [FIREWALL / AIRGAP]                     |
|                                ║    Zero Cloud Transmission                 |
+─────────────────────────────────────────────────────────────────────────────+
```

---

## 2. Microsoft UI Automation (UIA) `IsPassword` Exclusion

Ambient screen inspection or context-aware typing must never ingest or interact with password fields.

### 2.1 The `IsPassword` Property Guard
Before reading any focused element metadata or injecting synthetic keystrokes, yap queries the active control's accessibility node via the Windows UI Automation API (`IUIAutomationElement::get_CurrentIsPassword`):

```rust
use windows_sys::Win32::UI::Accessibility::*;

pub fn is_focused_element_password() -> bool {
    unsafe {
        let mut uia: *mut IUIAutomation = std::ptr::null_mut();
        let hr = CoCreateInstance(
            &CUIAutomation as *const _,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IUIAutomation::IID as *const _,
            &mut uia as *mut _ as *mut _,
        );
        if hr != 0 || uia.is_null() {
            return false;
        }

        let mut focused_element: *mut IUIAutomationElement = std::ptr::null_mut();
        let hr = (*uia).GetFocusedElement(&mut focused_element);
        if hr != 0 || focused_element.is_null() {
            (*uia).Release();
            return false;
        }

        let mut is_password: i32 = 0;
        (*focused_element).get_CurrentIsPassword(&mut is_password);

        (*focused_element).Release();
        (*uia).Release();

        is_password != 0
    }
}
```

### 2.2 Security Enforcement Rules
When `is_focused_element_password() == true`:
1. **Immediate Context Suppression:** Any context capture or ambient reading of surrounding text is instantly aborted.
2. **Memory Scrubbing:** Any cached accessibility text buffers are cleared immediately via memory zeroization.
3. **Dictation Gating:** The HUD displays a locked padlock badge and inhibits synthetic pasting unless the user has explicitly toggled "Allow password dictation" in advanced security settings.

---

## 3. Sensitive Process Denylist

To prevent accidental transcription in high-risk environments, yap enforces an active process denylist.

### 3.1 Hardcoded Security Denylist
When the active foreground window matches any process on the denylist, yap transitions to an `INHIBITED` security state, refusing to initialize audio capture or inject input:

```rust
pub const SENSITIVE_PROCESS_DENYLIST: &[&str] = &[
    // Password Managers & Vaults
    "1password.exe",
    "1password7.exe",
    "bitwarden.exe",
    "keepass.exe",
    "keepassxc.exe",
    "lastpass.exe",
    "dashlane.exe",
    "enpass.exe",
    "roboform.exe",
    "nordpass.exe",
    
    // Terminal Authentication Prompters
    "pinentry.exe",
    "pinentry-w32.exe",
    "credential-helper.exe",
    "gcr-prompter.exe",
    
    // Cryptocurrency Hardware & Desktop Wallets
    "ledger live.exe",
    "trezor bridge.exe",
    "trezor suite.exe",
    "electrum.exe",
    "exodus.exe",
];
```

### 3.2 Dynamic Foreground Window Verification
Whenever foreground focus changes (`EVENT_SYSTEM_FOREGROUND` via `SetWinEventHook`), yap inspects the process image name:

```rust
pub fn is_foreground_process_denied(hwnd: HWND) -> bool {
    unsafe {
        let mut process_id: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut process_id);
        
        let process_handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id
        );
        if process_handle == 0 {
            return false;
        }

        let mut image_path = [0u16; 1024];
        let mut size = image_path.len() as u32;
        let success = QueryFullProcessImageNameW(
            process_handle, 0, image_path.as_mut_ptr(), &mut size
        );
        CloseHandle(process_handle);

        if success != 0 {
            let full_path = String::from_utf16_lossy(&image_path[..size as usize]);
            let exe_name = std::path::Path::new(&full_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();

            return SENSITIVE_PROCESS_DENYLIST.contains(&exe_name.as_str());
        }
        false
    }
}
```

---

## 4. DPAPI Encryption & Secure Storage

All local configuration files, custom dictionary entries, voice snippets, and optional cloud fallback credentials are encrypted on disk using the **Windows Data Protection API (DPAPI)**.

### 4.1 CryptProtectData / CryptUnprotectData Integration
DPAPI binds encryption keys directly to the logged-in Windows user account using cryptographic secrets managed by the Windows Local Security Authority (LSA):

```rust
use windows_sys::Win32::Security::Cryptography::*;

pub fn dpapi_encrypt(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let mut data_in = CRYPT_INTEGER_BLOB {
            cbData: plaintext.len() as u32,
            pbData: plaintext.as_ptr() as *mut u8,
        };
        let mut data_out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };

        let success = CryptProtectData(
            &mut data_in,
            std::ptr::null(),           // Optional description
            std::ptr::null_mut(),       // Optional entropy
            std::ptr::null_mut(),       // Reserved
            std::ptr::null_mut(),       // Prompt struct
            CRYPTPROTECT_UI_FORBIDDEN,  // Never display OS UI prompt
            &mut data_out,
        );

        if success == 0 {
            return Err("CryptProtectData failed".into());
        }

        let encrypted = std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize).to_vec();
        LocalFree(data_out.pbData as _);
        Ok(encrypted)
    }
}
```

### 4.2 In-Memory Secret Zeroization
Sensitive data structures (such as audio PCM buffers and decrypted credentials) implement automatic memory scrubbing on drop using the Rust `zeroize` crate or Win32 `SecureZeroMemory`:

```rust
use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SensitiveAudioBuffer {
    pub pcm_samples: Vec<f32>,
}
```

---

## 5. Data Retention TTL & Ephemeral Memory Model

yap enforces a strict data lifecycle:

| Data Type | Persistence Target | Default Retention Policy | Sanitization Method |
| :--- | :--- | :--- | :--- |
| **Raw Microphone Audio** | RAM only (volatile) | **0 seconds** (Purged immediately upon inference completion) | Memory zeroization via `SecureZeroMemory` |
| **Log-Mel Spectrogram** | RAM only (volatile) | **0 seconds** (Purged immediately upon transcription) | Overwritten in-place |
| **Transcription Text** | RAM only (volatile) | **15 seconds** (Stored only for paste retry, then zeroed) | Zeroized on drop |
| **Custom Dictionaries** | Disk (`%APPDATA%`) | Indefinite (User-controlled) | DPAPI encrypted file |
| **Context Capture Text** | RAM only (volatile) | **Strictly OFF by default** (Ephemeral during active dictation) | Purged on focus change |

> [!IMPORTANT]
> **Context Capture Policy:** Screen text reading (inspecting adjacent text via UI Automation to optimize tone or domain terminology) is **disabled by default**. Enabling it requires explicit user opt-in through a dedicated security modal explaining what data is inspected.

---

## 6. Antivirus / EDR Compliance & Code Signing Plan

### 6.1 Why Desktop Voice Assistants Trigger Antivirus Heuristics
Voice dictation engines utilize native OS APIs that are functionally identical to behaviors found in keyloggers, spyware, and trojans:
- Setting low-level global hooks (`SetWindowsHookExW(WH_KEYBOARD_LL)`).
- Injecting synthetic keystrokes into other process windows (`SendInput`).
- Inspecting or mutating the clipboard (`OpenClipboard`, `SetClipboardData`).
- Accessing microphone audio continuously in the background.

Without rigorous digital code signing, Windows Defender SmartScreen, CrowdStrike Falcon, and SentinelOne will classify the application as a heuristic threat (e.g. `Trojan:Win32/Wacatac` or `Generic.Malware`).

### 6.2 The Dual-Track Code Signing Plan

```
                                  [ yap BINARY ]
                                            │
                             ┌──────────────┴──────────────┐
                             ▼                             ▼
              [ Development & Local Builds ]   [ Official Production Releases ]
              - Self-signed Root CA             - Microsoft Azure Trusted Signing
              - Installed in CurrentUser\Root   - Validated Corporate Identity
              - Local signtool.exe signing      - Instant Defender SmartScreen Trust
              - Supports uiAccess="true"        - Automated GitHub Actions CI/CD
```

#### Track 1: Production Pipeline (Microsoft Azure Trusted Signing)
Production binaries are signed using **Microsoft Azure Trusted Signing** (formerly Azure Code Signing):
1. **Identity Verification:** Validated through Microsoft's public key infrastructure.
2. **Immediate SmartScreen Reputation:** Binaries signed via Azure Trusted Signing bypass Windows Defender SmartScreen download warning bars immediately upon release, eliminating the need to wait for thousands of downloads to accrue reputation.
3. **Automated CI/CD Integration:** Integrated directly into GitHub Actions via `azure/trusted-signing-action`:
   ```yaml
   - name: Sign yap Binary
     uses: azure/trusted-signing-action@v0.4.0
     with:
       azure-tenant-id: ${{ secrets.AZURE_TENANT_ID }}
       azure-client-id: ${{ secrets.AZURE_CLIENT_ID }}
       azure-client-secret: ${{ secrets.AZURE_CLIENT_SECRET }}
       endpoint: https://eus.codesigning.azure.net/
       code-signing-account-name: yapSecurity
       certificate-profile-name: yapProd
       files: |
         src-tauri/target/release/yap.exe
         src-tauri/target/release/bundle/nsis/*.exe
       file-digest: SHA256
       timestamp-rfc3161: http://timestamp.acs.microsoft.com
       timestamp-digest: SHA256
   ```

#### Track 2: Local Development & Internal Testing
For local development, contributors generate a self-signed code signing certificate and add it to their local machine's trusted store to validate `uiAccess="true"` and avoid AV popups:

```powershell
# 1. Generate local self-signed Code Signing Certificate
$cert = New-SelfSignedCertificate `
    -Type CodeSigningCert `
    -Subject "CN=yap Local Development, O=yap" `
    -CertStoreLocation "Cert:\CurrentUser\My" `
    -HashAlgorithm SHA256 `
    -KeyLength 2048 `
    -NotAfter (Get-Date).AddYears(5)

# 2. Export and import into Trusted Root Store
$certPath = "$env:TEMP\yapDev.cer"
Export-Certificate -Cert $cert -FilePath $certPath
Import-Certificate -FilePath $certPath -CertStoreLocation "Cert:\CurrentUser\Root"
Import-Certificate -FilePath $certPath -CertStoreLocation "Cert:\CurrentUser\TrustedPublisher"
Remove-Item $certPath

# 3. Sign the target binary
& "C:\Program Files (x86)\Windows Kits\10\bin\10.0.22621.0\x64\signtool.exe" sign `
    /fd SHA256 `
    /a `
    /sha1 $cert.Thumbprint `
    /tr http://timestamp.digicert.com `
    /td SHA256 `
    "src-tauri\target\release\yap.exe"
```

### 6.3 Antivirus False Positive Mitigation Checklist
Before every public release:
1. **Virustotal Multi-Scanner Verification:** Pre-screen all release candidate installers across 70+ AV engines on VirusTotal.
2. **Microsoft Security Intelligence Whitelisting Submission:** Submit clean signed binaries directly to the Microsoft Defender Security Intelligence portal (`microsoft.com/wdsi/filesubmission`) for automated false-positive clearance.
3. **Reproducible Builds & Public Hashes:** Publish public SHA-256 checksums on GitHub Releases for every build artifact.
