/**
 * Choose what a key (or a combo) does. Pad actions are stored on the pad and work on any
 * computer; PC actions (Developer, Run) are performed by Click Widget on this PC.
 */
import { useEffect, useMemo, useState } from 'react';
import { Ban, ChevronRight, Keyboard, Lightbulb, Music2, Play, Shield, SquareTerminal, TriangleAlert, Zap } from 'lucide-react';
import { Button, Chip, cx, displayChord, os, osWords, type Os } from '@click/ui';
import {
  MODE_DEFAULT,
  MODE_KEYBOARD,
  MODIFIER_KEYS,
  PAD_CONTROLS,
  SUPER_KEYS,
  api,
  chordFromEvent,
  control,
  isNothing,
  media,
  nothing,
  type DevPreset,
  type KeyAction,
  type PcAction,
} from './api';
import { SHORTCUT_PRESETS, displayDescribe } from './shortcuts';
import s from './App.module.css';

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;
export type Kind = 'shortcut' | 'media' | 'pad' | 'developer' | 'run' | 'nothing';

const KINDS: { kind: Kind; label: string; icon: typeof Keyboard; pc?: boolean; keyOnly?: boolean }[] = [
  { kind: 'shortcut', label: 'Shortcut', icon: Keyboard },
  { kind: 'media', label: 'Media', icon: Music2 },
  { kind: 'pad', label: 'Pad', icon: Lightbulb, keyOnly: true },
  { kind: 'developer', label: 'Developer', icon: SquareTerminal, pc: true },
  { kind: 'run', label: 'Run', icon: Zap, pc: true },
  { kind: 'nothing', label: 'Nothing', icon: Ban },
];

/** Placeholder of the "Open" field: an app, a folder and a link, written the OS's way. */
const OPEN_EXAMPLE: Record<Os, string> = {
  windows: 'C:\\Tools\\app.exe   or   C:\\Projects   or   https://…',
  macos: '/Applications/Notes.app   or   ~/Projects   or   https://…',
  linux: '/usr/bin/gimp   or   ~/Projects   or   https://…',
};

export function kindOf(pad: KeyAction | null, pc: PcAction | null): Kind {
  if (pc) {
    if (pc.kind === 'dev') return 'developer';
    if (pc.kind === 'run' || pc.kind === 'open') return 'run';
    if (pc.kind === 'media') return 'media';
    if (pc.kind === 'brightness' || pc.kind === 'pad_control') return 'pad';
    return 'shortcut';
  }
  if (!pad || isNothing(pad)) return 'nothing';
  if (pad.mode === 0x03) return 'media';
  if (pad.mode === 0x3f) return 'pad';
  return 'shortcut';
}

const keysOf = (a: KeyAction): PcAction => ({ kind: 'keys', modifiers: a.val[0], keys: a.val.slice(1).filter((k) => k !== 0) });

export function ActionPicker(props: {
  /** `key`: may store pad actions. `combo`: everything is performed by Click Widget. */
  mode: 'key' | 'combo';
  pad: KeyAction | null;
  pc: PcAction | null;
  describe: string;
  /** Layer-0 action shown as "elsewhere" when a key has a PC action. */
  elsewhere?: string;
  /** Shown when the key's own action cannot run while Click Widget handles the keys. */
  warning?: string;
  locked: boolean;
  run: Run;
  onPad: (a: KeyAction) => Promise<unknown>;
  onPc: (a: PcAction | null) => Promise<unknown>;
}) {
  const { mode, pad, pc, locked, run } = props;
  const [kind, setKind] = useState<Kind>(kindOf(pad, pc));
  useEffect(() => setKind(kindOf(pad, pc)), [pad, pc]);

  const kinds = KINDS.filter((k) => mode === 'key' || !k.keyOnly);
  const pick = (k: Kind) => {
    setKind(k);
    if (k === 'nothing') void run(() => (mode === 'key' ? props.onPad(nothing()) : props.onPc(null)));
  };

  return (
    <div className={s.picker}>
      {props.warning && (
        <p className={s.warnNote} role="alert">
          <TriangleAlert size={13} />
          <span>{props.warning}</span>
        </p>
      )}

      <div className={s.kinds}>
        {kinds.map(({ kind: k, label, icon: Icon, pc: isPc }) => (
          <button key={k} className={cx(s.kind, kind === k && s.kindOn)} disabled={locked} onClick={() => pick(k)}>
            <Icon size={14} />
            <span>{label}</span>
            {isPc && <i className={s.pcDot} title="Performed by Click Widget on this PC" />}
          </button>
        ))}
      </div>

      {kind === 'shortcut' && <ShortcutEditor {...props} />}
      {kind === 'media' && <MediaEditor {...props} />}
      {kind === 'pad' && mode === 'key' && (
        <div className={s.chips}>
          {PAD_CONTROLS.map((c) => (
            <Chip
              key={c.op}
              active={pad?.mode === 0x3f && pad.val[0] === c.op}
              onClick={locked ? undefined : () => void run(() => props.onPad(control(c.op)), c.label)}
            >
              {c.label}
            </Chip>
          ))}
          <p className={s.muted}>The pad does these itself, on any computer.</p>
        </div>
      )}
      {kind === 'developer' && <DeveloperList pc={pc} locked={locked} run={run} onPc={props.onPc} />}
      {kind === 'run' && <RunEditor pc={pc} locked={locked} run={run} onPc={props.onPc} />}
      {kind === 'nothing' && <p className={s.muted}>{mode === 'key' ? 'This key sends nothing.' : 'This combo is not set.'}</p>}

      {mode === 'key' && pc && (
        <p className={s.pcNote}>
          <i className={s.pcDot} /> Click Widget does this on this PC. Elsewhere this key does: <b>{displayDescribe(props.elsewhere ?? 'nothing')}</b>
        </p>
      )}
    </div>
  );
}

function ShortcutEditor(props: Parameters<typeof ActionPicker>[0]) {
  const { mode, pad, pc, locked, run } = props;
  const [recording, setRecording] = useState(false);
  // Only show the current action here when it really is a shortcut (not a tool or a command).
  const isShortcut = pc ? pc.kind === 'keys' : mode === 'key' && !!pad && !isNothing(pad) && (pad.mode === MODE_KEYBOARD || pad.mode === MODE_DEFAULT);
  // Canonical, like the presets it is compared with; displayChord() only for what is shown.
  const current = isShortcut ? props.describe : '';
  const apply = (text: string) =>
    run(async () => {
      const a = await api.parseShortcut(text);
      return mode === 'key' ? props.onPad(a) : props.onPc(keysOf(a));
    }, `Set to ${displayChord(text)}`);

  useEffect(() => {
    if (!recording) return;
    // Followed by hand for Linux, where WebKitGTK leaves the Super key out of metaKey.
    let superDown = false;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (MODIFIER_KEYS.includes(e.key)) {
        if (SUPER_KEYS.includes(e.key)) superDown = true;
        return;
      }
      const chord = chordFromEvent(e, superDown);
      setRecording(false);
      if (chord) void apply(chord);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (SUPER_KEYS.includes(e.key)) superDown = false;
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKeyUp, true);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKeyUp, true);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [recording]);

  return (
    <>
      <button className={cx(s.record, recording && s.recording)} disabled={locked} onClick={() => setRecording((r) => !r)}>
        {recording ? 'Press the shortcut…' : displayChord(current) || 'Click, then press a shortcut'}
      </button>
      <div className={s.chips}>
        {SHORTCUT_PRESETS.map(([name, chord]) => (
          <Chip key={name} onClick={locked ? undefined : () => void apply(chord)} active={current === chord}>
            {name}
          </Chip>
        ))}
      </div>
    </>
  );
}

function MediaEditor(props: Parameters<typeof ActionPicker>[0]) {
  const { mode, pad, pc, locked, run } = props;
  const [catalog, setCatalog] = useState<{ code: number; name: string }[]>([]);
  useEffect(() => void api.mediaCatalog().then(setCatalog), []);
  const value = mode === 'key' ? (pad?.mode === 0x03 ? pad.val[0] : '') : pc?.kind === 'media' ? pc.code : '';
  return (
    <select
      className="input"
      disabled={locked}
      value={value}
      onChange={(e) => {
        const code = Number(e.target.value);
        void run(() => (mode === 'key' ? props.onPad(media(code)) : props.onPc({ kind: 'media', code })));
      }}
    >
      <option value="" disabled>
        Choose a media action
      </option>
      {catalog.map((m) => (
        <option key={m.code} value={m.code}>
          {m.name}
        </option>
      ))}
    </select>
  );
}

function DeveloperList({ pc, locked, run, onPc }: { pc: PcAction | null; locked: boolean; run: Run; onPc: (a: PcAction) => Promise<unknown> }) {
  const [catalog, setCatalog] = useState<DevPreset[]>([]);
  useEffect(() => void api.devCatalog().then(setCatalog), []);
  const groups = useMemo(() => {
    const m = new Map<string, DevPreset[]>();
    for (const p of catalog) m.set(p.group, [...(m.get(p.group) ?? []), p]);
    return [...m.entries()];
  }, [catalog]);
  const active = pc?.kind === 'dev' ? pc.id : null;
  // One group open at a time keeps the list short; it starts on the group in use.
  const [picked, setPicked] = useState<string | null>(null);
  const activeGroup = catalog.find((p) => p.id === active)?.group;
  const open = picked ?? activeGroup ?? groups[0]?.[0] ?? '';
  return (
    <div className={s.devList}>
      {groups.map(([group, items]) => {
        const isOpen = open === group;
        const chosen = items.find((p) => p.id === active);
        return (
          <div key={group} className={s.devGroup}>
            <button className={s.devGroupHead} onClick={() => setPicked(isOpen ? '' : group)} aria-expanded={isOpen}>
              <ChevronRight size={13} className={cx(s.chev, isOpen && s.chevOpen)} />
              <span>{group}</span>
              <small className={cx(chosen && s.devGroupSel)}>{chosen ? chosen.label : items.length}</small>
            </button>
            {isOpen &&
              items.map((p) => (
                <div key={p.id} className={cx(s.devRow, active === p.id && s.devRowOn)}>
                  <button className={s.devPick} disabled={locked} onClick={() => void run(() => onPc({ kind: 'dev', id: p.id }), `Set to ${p.label}`)} title={p.detail}>
                    <span>
                      {p.label}
                      {p.admin && <Shield size={11} className={s.adminIcon} aria-label="asks for administrator rights" />}
                    </span>
                    <small>{p.detail}</small>
                  </button>
                  <button className={s.tryBtn} onClick={() => void run(() => api.tryAction({ kind: 'dev', id: p.id }))} title="Try it now" aria-label={`Try ${p.label}`}>
                    <Play size={12} />
                  </button>
                </div>
              ))}
          </div>
        );
      })}
    </div>
  );
}

function RunEditor({ pc, locked, run, onPc }: { pc: PcAction | null; locked: boolean; run: Run; onPc: (a: PcAction) => Promise<unknown> }) {
  const [what, setWhat] = useState<'command' | 'open'>(pc?.kind === 'open' ? 'open' : 'command');
  const [command, setCommand] = useState(pc?.kind === 'run' ? pc.command : '');
  const [admin, setAdmin] = useState(pc?.kind === 'run' ? pc.admin : false);
  const [keepOpen, setKeepOpen] = useState(pc?.kind === 'run' ? pc.keep_open : true);
  const [target, setTarget] = useState(pc?.kind === 'open' ? pc.target : '');
  const action: PcAction | null =
    what === 'command' ? (command.trim() ? { kind: 'run', command: command.trim(), admin, keep_open: keepOpen } : null) : target.trim() ? { kind: 'open', target: target.trim() } : null;

  return (
    <div className={s.runEditor}>
      <div className={s.runTabs}>
        <button className={cx(s.runTab, what === 'command' && s.runTabOn)} onClick={() => setWhat('command')}>
          Command
        </button>
        <button className={cx(s.runTab, what === 'open' && s.runTabOn)} onClick={() => setWhat('open')}>
          Open app / folder / link
        </button>
      </div>
      {what === 'command' ? (
        <>
          <input className={cx('input', s.mono)} placeholder="e.g. git status   or   npm run dev" value={command} onChange={(e) => setCommand(e.target.value)} spellCheck={false} />
          <label className={s.check}>
            <input type="checkbox" checked={admin} onChange={(e) => setAdmin(e.target.checked)} />
            {`Run as administrator (${osWords.adminPrompt})`}
          </label>
          <label className={s.check}>
            <input type="checkbox" checked={keepOpen} onChange={(e) => setKeepOpen(e.target.checked)} />
            Keep the window open
          </label>
        </>
      ) : (
        <input
          className={cx('input', s.mono)}
          placeholder={OPEN_EXAMPLE[os]}
          value={target}
          onChange={(e) => setTarget(e.target.value)}
          spellCheck={false}
        />
      )}
      <div className={s.footBtns}>
        <Button size="sm" variant="ghost" disabled={!action} onClick={() => action && void run(() => api.tryAction(action))}>
          <Play size={12} /> Try
        </Button>
        <Button size="sm" variant="primary" disabled={!action || locked} onClick={() => action && void run(() => onPc(action), 'Saved')}>
          Use this
        </Button>
      </div>
    </div>
  );
}
