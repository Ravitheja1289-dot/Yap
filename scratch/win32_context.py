"""
Wispr Flow Clone - Active Window Context Detection Engine (Win32 API)
=====================================================================
Uses native Win32 APIs:
  - GetForegroundWindow()
  - GetWindowThreadProcessId()
  - QueryFullProcessImageNameW()
  - GetWindowTextW()
  - GetClassNameW()
Maps running foreground applications to targeted post-processing profiles:
  - 'IDE_CODE' (VS Code, Cursor, JetBrains, Terminal)
  - 'TEAM_CHAT' (Slack, Teams, Discord, Telegram)
  - 'DOCUMENTS_EMAIL' (Outlook, Word, Gmail, Docs, Notion)
"""

import sys
import os
import re
from typing import Dict, Optional, Tuple

# Win32 ctypes imports
if sys.platform == "win32":
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    kernel32 = ctypes.windll.kernel32

    # Win32 Constants
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    PROCESS_QUERY_INFORMATION = 0x0400
    PROCESS_VM_READ = 0x0010

    # Function signatures
    user32.GetForegroundWindow.restype = wintypes.HWND
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.GetWindowThreadProcessId.restype = wintypes.DWORD

    user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetWindowTextW.restype = ctypes.c_int

    user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    user32.GetClassNameW.restype = ctypes.c_int

    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE

    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.CloseHandle.restype = wintypes.BOOL

    kernel32.QueryFullProcessImageNameW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)
    ]
    kernel32.QueryFullProcessImageNameW.restype = wintypes.BOOL
else:
    user32 = None
    kernel32 = None


class ActiveWindowContextDetector:
    """
    Sub-millisecond Windows Foreground Window Context Resolver.
    Extracts process image name, window title, and maps them to prompt profiles.
    """

    PROFILE_IDE = "IDE_CODE"
    PROFILE_CHAT = "TEAM_CHAT"
    PROFILE_DOCS = "DOCUMENTS_EMAIL"
    PROFILE_GENERAL = "GENERAL"

    # Known executable mappings
    EXE_PROFILE_MAP = {
        # IDE / Code / Terminal
        "code.exe": PROFILE_IDE,
        "cursor.exe": PROFILE_IDE,
        "devenv.exe": PROFILE_IDE,           # Visual Studio
        "idea64.exe": PROFILE_IDE,          # IntelliJ IDEA
        "pycharm64.exe": PROFILE_IDE,       # PyCharm
        "clion64.exe": PROFILE_IDE,         # CLion
        "webstorm64.exe": PROFILE_IDE,      # WebStorm
        "sublime_text.exe": PROFILE_IDE,
        "windowsterminal.exe": PROFILE_IDE,
        "powershell.exe": PROFILE_IDE,
        "pwsh.exe": PROFILE_IDE,
        "cmd.exe": PROFILE_IDE,
        "alacritty.exe": PROFILE_IDE,
        "wezterm-gui.exe": PROFILE_IDE,

        # Team Chat / Messaging
        "slack.exe": PROFILE_CHAT,
        "teams.exe": PROFILE_CHAT,
        "ms-teams.exe": PROFILE_CHAT,
        "discord.exe": PROFILE_CHAT,
        "telegram.exe": PROFILE_CHAT,
        "whatsapp.exe": PROFILE_CHAT,
        "signal.exe": PROFILE_CHAT,

        # Documents / Email / Productivity
        "outlook.exe": PROFILE_DOCS,
        "winword.exe": PROFILE_DOCS,
        "excel.exe": PROFILE_DOCS,
        "powerpnt.exe": PROFILE_DOCS,
        "onenote.exe": PROFILE_DOCS,
        "notion.exe": PROFILE_DOCS,
        "obsidian.exe": PROFILE_DOCS,
    }

    # Browser executables requiring title inspection
    BROWSER_EXES = {"chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe"}

    def __init__(self):
        self._cached_context: Optional[Dict[str, str]] = None

    def get_foreground_window_info(self) -> Dict[str, str]:
        """
        Queries Win32 APIs for foreground window handle, process ID, executable name,
        and window title.
        """
        if sys.platform != "win32":
            return {
                "hwnd": 0,
                "pid": 0,
                "exe_name": "mock.exe",
                "exe_path": "/mock/path/mock.exe",
                "window_title": "Mock Window",
                "profile": self.PROFILE_GENERAL
            }

        hwnd = user32.GetForegroundWindow()
        if not hwnd:
            return {
                "hwnd": 0,
                "pid": 0,
                "exe_name": "unknown",
                "exe_path": "",
                "window_title": "",
                "profile": self.PROFILE_GENERAL
            }

        # 1. Process ID
        pid = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))

        # 2. Window Title
        title_buffer = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(hwnd, title_buffer, 512)
        window_title = title_buffer.value

        # 3. Window Class
        class_buffer = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(hwnd, class_buffer, 256)
        window_class = class_buffer.value

        # 4. Executable Path via QueryFullProcessImageNameW
        exe_path = ""
        exe_name = "unknown"
        h_process = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid.value)
        if h_process:
            try:
                path_buffer = ctypes.create_unicode_buffer(1024)
                path_size = wintypes.DWORD(1024)
                if kernel32.QueryFullProcessImageNameW(h_process, 0, path_buffer, ctypes.byref(path_size)):
                    exe_path = path_buffer.value
                    exe_name = os.path.basename(exe_path).lower()
            finally:
                kernel32.CloseHandle(h_process)

        # 5. Resolve Profile
        profile = self.resolve_profile(exe_name, window_title)

        return {
            "hwnd": hwnd,
            "pid": pid.value,
            "exe_name": exe_name,
            "exe_path": exe_path,
            "window_title": window_title,
            "window_class": window_class,
            "profile": profile
        }

    def resolve_profile(self, exe_name: str, window_title: str) -> str:
        """
        Determines the dictation profile using executable name and window title heuristics.
        """
        exe_lower = exe_name.lower()
        title_lower = window_title.lower()

        # Direct executable match
        if exe_lower in self.EXE_PROFILE_MAP:
            return self.EXE_PROFILE_MAP[exe_lower]

        # Browser active tab title heuristics
        if exe_lower in self.BROWSER_EXES:
            # Code / Developer platforms
            if any(k in title_lower for k in ["github", "gitlab", "stack overflow", "leetcode", "jira", "codepen"]):
                return self.PROFILE_IDE
            # Chat / Collaboration platforms
            if any(k in title_lower for k in ["slack", "discord", "microsoft teams", "web.whatsapp", "telegram web", "messenger"]):
                return self.PROFILE_CHAT
            # Documents / Email
            if any(k in title_lower for k in ["gmail", "outlook", "google docs", "google sheets", "notion", "confluence", "word online"]):
                return self.PROFILE_DOCS

        return self.PROFILE_GENERAL


if __name__ == "__main__":
    detector = ActiveWindowContextDetector()
    info = detector.get_foreground_window_info()
    print("=== Active Window Detection Test ===")
    for k, v in info.items():
        print(f"  {k}: {v}")

    # Simulated unit tests for profile resolution
    test_cases = [
        ("code.exe", "tier1_engine.py - Wispr Flow - Visual Studio Code", ActiveWindowContextDetector.PROFILE_IDE),
        ("cursor.exe", "app.tsx - Cursor", ActiveWindowContextDetector.PROFILE_IDE),
        ("slack.exe", "engineering-team - Slack", ActiveWindowContextDetector.PROFILE_CHAT),
        ("discord.exe", "#dev-general - Discord", ActiveWindowContextDetector.PROFILE_CHAT),
        ("outlook.exe", "Inbox - user@company.com - Outlook", ActiveWindowContextDetector.PROFILE_DOCS),
        ("chrome.exe", "Google Docs - Q4 Strategy Plan", ActiveWindowContextDetector.PROFILE_DOCS),
        ("msedge.exe", "Pull Request #42 · org/repo · GitHub", ActiveWindowContextDetector.PROFILE_IDE),
        ("chrome.exe", "Slack | #announcements | Workspace", ActiveWindowContextDetector.PROFILE_CHAT),
        ("notepad.exe", "Untitled - Notepad", ActiveWindowContextDetector.PROFILE_GENERAL)
    ]

    print("\n=== Profile Resolution Unit Tests ===")
    all_ok = True
    for exe, title, expected in test_cases:
        resolved = detector.resolve_profile(exe, title)
        status = "PASS" if resolved == expected else "FAIL"
        print(f"[{status}] {exe} ('{title[:30]}...') -> {resolved}")
        if status == "FAIL":
            all_ok = False

    print("Profile resolution tests:", "ALL PASSED" if all_ok else "FAILED")
