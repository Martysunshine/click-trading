/** Chart theming from design tokens. Ported from trading-stockbot ui/src/charts/chartTheme.ts (3a421b3). */
import { useEffect, useState } from 'react';
import { ColorType, CrosshairMode, type ChartOptions, type DeepPartial, type Time } from 'lightweight-charts';

const VARS = ['ink', 'ink-2', 'ink-3', 'surface', 'chart-grid', 'chart-axis', 'accent', 'gain-mark', 'loss-mark', 'hairline'] as const;
export type ChartColors = Record<(typeof VARS)[number], string>;

function read(): ChartColors {
  const cs = getComputedStyle(document.documentElement);
  return Object.fromEntries(VARS.map((v) => [v, cs.getPropertyValue(`--${v}`).trim()])) as ChartColors;
}

export function useChartColors(): ChartColors {
  const [c, setC] = useState<ChartColors>(read);
  useEffect(() => {
    const mo = new MutationObserver(() => setC(read()));
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => mo.disconnect();
  }, []);
  return c;
}

export function baseOptions(c: ChartColors): DeepPartial<ChartOptions> {
  const time = new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit', hour12: false });
  const full = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit', hour12: false });
  return {
    autoSize: true,
    layout: {
      background: { type: ColorType.Solid, color: 'transparent' },
      textColor: c['ink-3'],
      fontFamily: getComputedStyle(document.body).fontFamily,
      fontSize: 11,
      // Lightweight Charts is Apache-2.0; its licence asks for TradingView attribution.
      attributionLogo: true,
      panes: { separatorColor: c['chart-grid'], separatorHoverColor: c['chart-axis'], enableResize: false },
    },
    grid: { vertLines: { visible: false }, horzLines: { color: c['chart-grid'] } },
    rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.1, bottom: 0.08 } },
    timeScale: {
      borderVisible: false,
      timeVisible: true,
      secondsVisible: false,
      rightOffset: 6,
      tickMarkFormatter: (t: Time) => time.format(new Date((t as number) * 1000)),
    },
    localization: { timeFormatter: (t: Time) => full.format(new Date((t as number) * 1000)) },
    crosshair: {
      mode: CrosshairMode.Normal,
      vertLine: { color: c['chart-axis'], width: 1, style: 3, labelBackgroundColor: c['surface'] },
      horzLine: { color: c['chart-axis'], width: 1, style: 3, labelBackgroundColor: c['surface'] },
    },
  };
}

export function alpha(color: string, a: number): string {
  if (color.startsWith('#')) {
    const h = color.length === 4 ? color.slice(1).split('').map((x) => x + x).join('') : color.slice(1, 7);
    const n = parseInt(h, 16);
    return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
  }
  return color;
}
