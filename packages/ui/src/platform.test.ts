import { describe, expect, it } from 'vitest';
import { OS_WORDS, detectOs, displayChord, type NavigatorInfo } from './platform';

// What each webview reports.
const WEBVIEW2_WINDOWS_11: NavigatorInfo = {
  // Windows 11 still says "Windows NT 10.0"; client hints are there on Tauri's secure origin.
  userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36 Edg/159.0.0.0',
  platform: 'Win32',
  userAgentData: { platform: 'Windows' },
};
// WKWebView freezes the version at 10_15_7 and the platform at MacIntel, so macOS 14 and 15, on
// Intel or Apple silicon, read the same.
const WKWEBVIEW_MACOS: NavigatorInfo = {
  userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)',
  platform: 'MacIntel',
};
const WEBKITGTK_UBUNTU: NavigatorInfo = {
  userAgent: 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/11.0 Safari/605.1.15',
  platform: 'Linux x86_64',
};
// WebKitGTK's own default (no distribution branding), on an ARM board.
const WEBKITGTK_DEFAULT: NavigatorInfo = {
  userAgent: 'Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15',
  platform: 'Linux aarch64',
};

describe('detectOs', () => {
  it('reads WebView2 on Windows 11', () => {
    expect(detectOs(WEBVIEW2_WINDOWS_11)).toBe('windows');
    expect(detectOs({ ...WEBVIEW2_WINDOWS_11, userAgentData: undefined })).toBe('windows');
    expect(detectOs({ userAgent: WEBVIEW2_WINDOWS_11.userAgent })).toBe('windows');
  });

  it('reads WKWebView on macOS 14 and 15', () => {
    expect(detectOs(WKWEBVIEW_MACOS)).toBe('macos');
    expect(detectOs({ userAgent: WKWEBVIEW_MACOS.userAgent })).toBe('macos');
    expect(detectOs({ platform: 'MacIntel' })).toBe('macos');
  });

  it('reads WebKitGTK on Linux', () => {
    expect(detectOs(WEBKITGTK_UBUNTU)).toBe('linux');
    expect(detectOs(WEBKITGTK_DEFAULT)).toBe('linux');
    expect(detectOs({ userAgent: WEBKITGTK_UBUNTU.userAgent })).toBe('linux');
  });

  it('trusts client hints and the platform over the user agent', () => {
    expect(detectOs({ ...WKWEBVIEW_MACOS, userAgentData: { platform: 'Linux' } })).toBe('linux');
    expect(detectOs({ userAgent: WKWEBVIEW_MACOS.userAgent, platform: 'Linux x86_64' })).toBe('linux');
    // Emulated or missing hints are empty strings: skipped.
    expect(detectOs({ ...WEBKITGTK_UBUNTU, userAgentData: { platform: '' } })).toBe('linux');
  });

  it('falls back to Windows', () => {
    expect(detectOs(undefined)).toBe('windows');
    expect(detectOs({})).toBe('windows');
    expect(detectOs({ userAgent: 'Mozilla/5.0', platform: '' })).toBe('windows');
  });
});

describe('displayChord', () => {
  it('leaves Windows exactly as stored', () => {
    for (const c of ['Ctrl+C', 'Ctrl+Shift+Alt+Win+Esc', 'Win+Shift+S', 'Win', 'F13', 'Ctrl+Num+', 'Run: git status', '']) {
      expect(displayChord(c, 'windows')).toBe(c);
    }
  });

  it('names the keys the Mac way, in the Mac order', () => {
    expect(displayChord('Win+C', 'macos')).toBe('Cmd+C');
    expect(displayChord('Alt+Win+Esc', 'macos')).toBe('Option+Cmd+Esc');
    expect(displayChord('Shift+Win+5', 'macos')).toBe('Shift+Cmd+5');
    expect(displayChord('Ctrl+Win+Q', 'macos')).toBe('Ctrl+Cmd+Q');
    expect(displayChord('Ctrl+Shift+Alt+Win+K', 'macos')).toBe('Ctrl+Option+Shift+Cmd+K');
    expect(displayChord('Win', 'macos')).toBe('Cmd');
  });

  it('names the keys the Linux way', () => {
    expect(displayChord('Win+L', 'linux')).toBe('Super+L');
    expect(displayChord('Win', 'linux')).toBe('Super');
    expect(displayChord('Ctrl+Alt+T', 'linux')).toBe('Ctrl+Alt+T');
    expect(displayChord('Ctrl+Shift+Alt+Win+K', 'linux')).toBe('Ctrl+Shift+Alt+Super+K');
  });

  it('keeps every key name, including the ones with "+" or a space', () => {
    expect(displayChord('Ctrl+Num+', 'macos')).toBe('Ctrl+Num+');
    expect(displayChord('Win+Num++A', 'macos')).toBe('Cmd+Num++A');
    expect(displayChord('Win+key 0x87', 'linux')).toBe('Super+key 0x87');
    expect(displayChord('Ctrl+A+B+C', 'macos')).toBe('Ctrl+A+B+C');
    expect(displayChord('F13', 'macos')).toBe('F13');
  });

  it('leaves anything that is not a chord alone', () => {
    for (const d of ['Run: git commit -m "a+Win"', 'Admin: winget upgrade', 'Open ~/Projects', 'media: Volume up', 'Terminal (Admin)', 'nothing', 'Ctrl++C', '']) {
      expect(displayChord(d, 'macos')).toBe(d);
      expect(displayChord(d, 'linux')).toBe(d);
    }
  });

  it('only changes what is shown: the stored chord stays canonical', () => {
    const stored = { chord: 'Shift+Win+5' };
    const shown = displayChord(stored.chord, 'macos');
    expect(shown).toBe('Shift+Cmd+5');
    expect(stored.chord).toBe('Shift+Win+5');
  });
});

describe('OS_WORDS', () => {
  it('names each modifier on each OS', () => {
    expect(OS_WORDS.windows.modifiers).toEqual({ Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Alt', Win: 'Win' });
    expect(OS_WORDS.macos.modifiers).toEqual({ Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Option', Win: 'Cmd' });
    expect(OS_WORDS.linux.modifiers).toEqual({ Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Alt', Win: 'Super' });
  });

  it('says where files and secrets live, and how an administrator prompt goes', () => {
    expect(OS_WORDS.windows.dataFolder).toBe('%APPDATA%\\click-trading');
    expect(OS_WORDS.macos.dataFolder).toBe('~/Library/Application Support/click-trading');
    expect(OS_WORDS.linux.dataFolder).toBe('~/.config/click-trading');
    expect(OS_WORDS.windows.secretStore).toBe('Windows Credential Manager');
    expect(OS_WORDS.macos.secretStore).toBe('the macOS Keychain');
    expect(OS_WORDS.linux.secretStore).toBe('the system keyring (Secret Service)');
    expect(OS_WORDS.windows.adminPrompt).toBe('Windows asks first');
    expect(OS_WORDS.macos.adminPrompt).toBe('macOS asks for your password');
    expect(OS_WORDS.linux.adminPrompt).toBe('Linux asks for your password');
  });

  it('lists every modifier once in each order', () => {
    for (const w of Object.values(OS_WORDS)) expect([...w.order].sort()).toEqual(['Alt', 'Ctrl', 'Shift', 'Win']);
  });
});
