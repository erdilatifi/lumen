export function IntervalBar({ value, low, high, max = 1 }: { value: number; low: number; high: number; max?: number }) {
  const x = (v: number) => `${Math.max(0, Math.min(100, (v / max) * 100))}%`;
  return (
    <div className="relative h-3 w-28" aria-hidden>
      <div className="absolute inset-y-[5px] left-0 right-0 rounded-full bg-raised" />
      <div className="absolute inset-y-[3px] rounded-full bg-dense/35" style={{ left: x(low), width: `calc(${x(high)} - ${x(low)})` }} />
      <div className="absolute inset-y-0 w-0.5 rounded-full bg-dense" style={{ left: x(value) }} />
    </div>
  );
}
