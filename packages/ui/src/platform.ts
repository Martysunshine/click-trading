/**
 * The desktop OS the app runs on, and the words that OS uses for what people read: key names,
 * where files and secrets are kept, what an administrator prompt looks like.
 *
 * Shortcuts stay canonical wherever they are stored or sent to the Rust side: "Ctrl", "Shift",
 * "Alt" and "Win", in that order ("Ctrl+Shift+Alt+Win+K"). On a Mac, Win is the Command key and
 * Alt is Option; on Linux, Win is Super. Only displayChord() turns them into those names.
 */

export type Os = 'windows' | 'macos' | 'linux';

/** Modifier names as stored and as the Rust side writes them, in its order. */
export type Modifier = 'Ctrl' | 'Shift' | 'Alt' | 'Win';
const MODIFIERS: readonly string[] = ['Ctrl', 'Shift', 'Alt', 'Win'];

/** The part of `navigator` that tells the OSes apart (a parameter, so tests can pass their own). */
export interface NavigatorInfo {
  userAgent?: string;
  platform?: string;
  /** User-Agent Client Hints: only WebView2 (Chromium) has them. */
  userAgentData?: { platform?: string } | null;
}

function osIn(text: string | undefined): Os | null {
  if (!text) return null;
  if (/windows|win32|win64/i.test(text)) return 'windows';
  if (/mac/i.test(text)) return 'macos';
  if (/linux|x11|bsd/i.test(text)) return 'linux';
  return null;
}

/**
 * Which OS this webview runs on: WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux.
 * Client hints first (WebView2), then `navigator.platform` ("Win32", "MacIntel", "Linux x86_64"),
 * then the user agent; Windows when nothing matches.
 */
export function detectOs(nav: NavigatorInfo | undefined): Os {
  return osIn(nav?.userAgentData?.platform) ?? osIn(nav?.platform) ?? osIn(nav?.userAgent) ?? 'windows';
}

/** The OS this app runs on. */
export const os: Os = detectOs(globalThis.navigator);

export interface OsWords {
  /** What this OS calls each canonical modifier. */
  modifiers: Record<Modifier, string>;
  /** The order this OS lists modifiers in (a Mac writes Control, Option, Shift, Command). */
  order: readonly Modifier[];
  /** Where both apps keep their files (the Rust side's config folder). */
  dataFolder: string;
  /** Where the broker keys are kept. */
  secretStore: string;
  /** What happens before a command runs as administrator. */
  adminPrompt: string;
  /** Where the apps' icons sit while they run. */
  tray: string;
  /** Starting a session: "sign in" on Windows, "log in" elsewhere. */
  signIn: string;
  /** The same as a noun: "sign-in", "login". */
  signInNoun: string;
}

export const OS_WORDS: Record<Os, OsWords> = {
  windows: {
    modifiers: { Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Alt', Win: 'Win' },
    order: ['Ctrl', 'Shift', 'Alt', 'Win'],
    dataFolder: '%APPDATA%\\click-trading',
    secretStore: 'Windows Credential Manager',
    adminPrompt: 'Windows asks first',
    tray: 'tray',
    signIn: 'sign in',
    signInNoun: 'sign-in',
  },
  macos: {
    modifiers: { Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Option', Win: 'Cmd' },
    order: ['Ctrl', 'Alt', 'Shift', 'Win'],
    dataFolder: '~/Library/Application Support/click-trading',
    secretStore: 'the macOS Keychain',
    adminPrompt: 'macOS asks for your password',
    tray: 'menu bar',
    signIn: 'log in',
    signInNoun: 'login',
  },
  linux: {
    modifiers: { Ctrl: 'Ctrl', Shift: 'Shift', Alt: 'Alt', Win: 'Super' },
    order: ['Ctrl', 'Shift', 'Alt', 'Win'],
    dataFolder: '~/.config/click-trading',
    secretStore: 'the system keyring (Secret Service)',
    adminPrompt: 'Linux asks for your password',
    tray: 'tray',
    signIn: 'log in',
    signInNoun: 'login',
  },
};

/** The words of the OS this app runs on. */
export const osWords: OsWords = OS_WORDS[os];

/** "Ctrl+Shift+Num+" -> its parts; null when the text is not a chord (a command, a media key). */
function chordParts(text: string): string[] | null {
  // Key names have no spaces. "Num+" is the one name with a "+", "key 0x87" the one with a space.
  const parts = text.match(/key 0x[0-9A-F]{2}|Num\+|[^+]+/g);
  if (!parts || parts.join('+') !== text) return null;
  return parts.every((p) => p.startsWith('key 0x') || !/\s/.test(p)) ? parts : null;
}

/**
 * A canonical chord in the words of an OS: "Shift+Win+5" reads "Shift+Cmd+5" on a Mac and
 * "Shift+Super+5" on Linux; Windows shows it as stored. Anything that is not a chord (a command,
 * a media key name) comes back unchanged. For display only: never send the result to Rust.
 */
export function displayChord(chord: string, target: Os = os): string {
  if (target === 'windows') return chord;
  const parts = chordParts(chord);
  if (!parts) return chord;
  const words = OS_WORDS[target];
  const mods = words.order.filter((m) => parts.includes(m)).map((m) => words.modifiers[m]);
  return [...mods, ...parts.filter((p) => !MODIFIERS.includes(p))].join('+');
}
