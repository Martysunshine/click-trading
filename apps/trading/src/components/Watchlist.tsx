import { useEffect, useRef, useState } from 'react';
import { Plus, Search, X } from 'lucide-react';
import { cx, price } from '@click/ui';
import { api, type Asset, type DeskView } from '../api';
import s from './Watchlist.module.css';

type Run = (f: () => Promise<unknown>, ok?: string) => Promise<void>;

export function Watchlist({ d, run }: { d: DeskView; run: Run }) {
  const [q, setQ] = useState('');
  const [hits, setHits] = useState<Asset[]>([]);
  const [open, setOpen] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!q.trim()) {
      setHits([]);
      return;
    }
    const t = setTimeout(() => {
      api.search(q).then(setHits).catch(() => setHits([]));
    }, 140);
    return () => clearTimeout(t);
  }, [q]);

  // "/" focuses search, like most trading tools.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === '/' && document.activeElement?.tagName !== 'INPUT') {
        e.preventDefault();
        input.current?.focus();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const pick = (sym: string) => {
    setQ('');
    setOpen(false);
    input.current?.blur();
    void run(() => api.select(sym));
  };
  const add = (sym: string) => void run(() => api.setWatchlist([...d.settings.watchlist, sym]), `${sym} added`);
  const remove = (sym: string) => void run(() => api.setWatchlist(d.settings.watchlist.filter((x) => x !== sym)));

  return (
    <nav className={s.wrap}>
      <div className={s.search}>
        <Search size={14} />
        <input
          ref={input}
          value={q}
          placeholder="Search symbol  /"
          onChange={(e) => {
            setQ(e.target.value);
            setOpen(true);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => setTimeout(() => setOpen(false), 150)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (hits[0] || q.trim())) pick(hits[0]?.symbol ?? q.trim().toUpperCase());
            if (e.key === 'Escape') {
              setQ('');
              input.current?.blur();
            }
          }}
        />
        {open && hits.length > 0 && (
          <ul className={s.results}>
            {hits.map((h) => (
              <li key={h.symbol}>
                <button className={s.hit} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(h.symbol)}>
                  <b>{h.symbol}</b>
                  <span>{h.name}</span>
                  <small>{h.class === 'crypto' ? 'crypto' : h.exchange}</small>
                </button>
                {!d.settings.watchlist.includes(h.symbol) && (
                  <button className={s.add} onMouseDown={(e) => e.preventDefault()} onClick={() => add(h.symbol)} title="Add to watchlist">
                    <Plus size={13} />
                  </button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className={s.head}>
        <span>Watchlist</span>
        <span>{d.settings.watchlist.length}/29</span>
      </div>
      <ul className={s.list}>
        {d.watchlist.map((w) => {
          const ch = w.change;
          const pos = w.position ? Number(w.position) : 0;
          return (
            <li key={w.symbol} className={cx(w.symbol === d.symbol && s.active)}>
              <button className={s.row} onClick={() => pick(w.symbol)}>
                <span className={s.sym}>
                  <b>{w.symbol}</b>
                  {pos !== 0 && <i className={cx(s.posDot, pos > 0 ? s.long : s.short)} title={`${pos > 0 ? 'Long' : 'Short'} ${Math.abs(pos)}`} />}
                </span>
                <span className={s.px}>{price(w.last)}</span>
                <span className={cx(s.ch, ch !== null && ch > 0 && s.up, ch !== null && ch < 0 && s.down)}>
                  {ch === null ? '' : `${ch >= 0 ? '+' : '−'}${Math.abs(ch * 100).toFixed(2)}%`}
                </span>
              </button>
              <button className={s.rm} onClick={() => remove(w.symbol)} aria-label={`Remove ${w.symbol}`}>
                <X size={12} />
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
