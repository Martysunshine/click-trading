import { useEffect, useRef, useState } from 'react';
import {
  CandlestickSeries,
  HistogramSeries,
  LineStyle,
  createChart,
  type IChartApi,
  type IPriceLine,
  type ISeriesApi,
  type UTCTimestamp,
} from 'lightweight-charts';
import { api, type Bar, type Order, type Position, type Timeframe } from '../api';
import { alpha, baseOptions, useChartColors } from '../chartTheme';
import s from './Chart.module.css';

const TF_SECONDS: Record<Timeframe, number> = { '1Min': 60, '5Min': 300, '15Min': 900, '1Hour': 3600, '1Day': 86400 };

export function Chart({ symbol, timeframe, position, orders }: { symbol: string; timeframe: Timeframe; position: Position | null; orders: Order[] }) {
  const el = useRef<HTMLDivElement>(null);
  const chart = useRef<IChartApi | null>(null);
  const candles = useRef<ISeriesApi<'Candlestick'> | null>(null);
  const volume = useRef<ISeriesApi<'Histogram'> | null>(null);
  const last = useRef<Bar | null>(null);
  /** Minute volumes inside the current bucket, so repeated updates of one minute do not double count. */
  const minuteVol = useRef<Map<number, number>>(new Map());
  const lines = useRef<IPriceLine[]>([]);
  const [state, setState] = useState<'loading' | 'ready' | 'empty' | 'error'>('loading');
  const c = useChartColors();

  // Create the chart once.
  useEffect(() => {
    if (!el.current) return;
    const ch = createChart(el.current, baseOptions(c));
    candles.current = ch.addSeries(CandlestickSeries, {
      upColor: c['gain-mark'],
      downColor: c['loss-mark'],
      borderVisible: false,
      wickUpColor: c['gain-mark'],
      wickDownColor: c['loss-mark'],
      priceLineColor: c['ink-3'],
      priceLineStyle: LineStyle.Dotted,
    });
    volume.current = ch.addSeries(HistogramSeries, { priceFormat: { type: 'volume' }, priceScaleId: 'vol', lastValueVisible: false, priceLineVisible: false });
    ch.priceScale('vol').applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
    chart.current = ch;
    return () => {
      ch.remove();
      chart.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Theme changes.
  useEffect(() => {
    chart.current?.applyOptions(baseOptions(c));
    candles.current?.applyOptions({ upColor: c['gain-mark'], downColor: c['loss-mark'], wickUpColor: c['gain-mark'], wickDownColor: c['loss-mark'] });
  }, [c]);

  // History for symbol + timeframe.
  useEffect(() => {
    let cancelled = false;
    setState('loading');
    last.current = null;
    minuteVol.current.clear();
    api
      .bars(symbol, timeframe, 600)
      .then((bars) => {
        if (cancelled || !candles.current || !volume.current) return;
        candles.current.setData(bars.map((b) => ({ time: b.t as UTCTimestamp, open: b.o, high: b.h, low: b.l, close: b.c })));
        volume.current.setData(bars.map((b) => ({ time: b.t as UTCTimestamp, value: b.v, color: alpha(b.c >= b.o ? c['gain-mark'] : c['loss-mark'], 0.35) })));
        last.current = bars.at(-1) ?? null;
        chart.current?.timeScale().scrollToRealTime();
        setState(bars.length ? 'ready' : 'empty');
      })
      .catch(() => !cancelled && setState('error'));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [symbol, timeframe]);

  // Live minute bars, folded into the selected timeframe.
  useEffect(() => {
    const step = TF_SECONDS[timeframe];
    const un = api.onBar((b) => {
      if (b.symbol !== symbol || !candles.current || !volume.current) return;
      const bucket = Math.floor(b.t / step) * step;
      const prev = last.current;
      let next: Bar;
      if (prev && prev.t === bucket) {
        minuteVol.current.set(b.t, b.v);
        const vol = [...minuteVol.current.values()].reduce((a, x) => a + x, 0);
        next = { ...prev, h: Math.max(prev.h, b.h), l: Math.min(prev.l, b.l), c: b.c, v: step === 60 ? b.v : vol };
      } else if (!prev || bucket > prev.t) {
        minuteVol.current = new Map([[b.t, b.v]]);
        next = { symbol, t: bucket, o: b.o, h: b.h, l: b.l, c: b.c, v: b.v };
      } else {
        return; // older than what is drawn
      }
      last.current = next;
      candles.current.update({ time: next.t as UTCTimestamp, open: next.o, high: next.h, low: next.l, close: next.c });
      volume.current.update({ time: next.t as UTCTimestamp, value: next.v, color: alpha(next.c >= next.o ? c['gain-mark'] : c['loss-mark'], 0.35) });
      setState('ready');
    });
    return () => void un.then((f) => f());
  }, [symbol, timeframe, c]);

  // Entry price and resting orders as lines.
  useEffect(() => {
    const series = candles.current;
    if (!series) return;
    for (const l of lines.current) series.removePriceLine(l);
    lines.current = [];
    if (position && Number(position.qty) !== 0) {
      const long = Number(position.qty) > 0;
      lines.current.push(
        series.createPriceLine({
          price: Number(position.avg_entry_price),
          color: long ? c['gain-mark'] : c['loss-mark'],
          lineWidth: 1,
          lineStyle: LineStyle.Dashed,
          axisLabelVisible: true,
          title: `${long ? 'LONG' : 'SHORT'} ${Math.abs(Number(position.qty))}`,
        }),
      );
    }
    for (const o of orders) {
      if (o.symbol !== symbol || !o.limit_price) continue;
      lines.current.push(
        series.createPriceLine({
          price: Number(o.limit_price),
          color: c['accent'],
          lineWidth: 1,
          lineStyle: LineStyle.Dotted,
          axisLabelVisible: true,
          title: `${o.side.toUpperCase()} ${o.qty} LMT`,
        }),
      );
    }
  }, [position, orders, symbol, c]);

  return (
    <div className={s.wrap}>
      <div ref={el} className={s.chart} />
      {state !== 'ready' && (
        <div className={s.overlay}>
          {state === 'loading' ? 'Loading chart…' : state === 'empty' ? 'No bars for this range yet' : 'Chart data unavailable'}
        </div>
      )}
    </div>
  );
}
