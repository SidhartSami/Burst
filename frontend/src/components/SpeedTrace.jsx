// One shared scale preserves relative interface throughput without layout observers.
export default function SpeedTrace({ data, series }) {
  if (!data?.length || !series.length) return null;
  const values = series.map(({ key }) => data.map(row => Math.max(0, Number(row[key]) || 0)));
  const peak = Math.max(...values.map(row => Math.max(...row))) || 1;
  return (
    <svg width="100%" height="40" viewBox="0 0 400 40" preserveAspectRatio="none"
      role="img" aria-label="Recent download speed by connection">
      {series.map(({ key, color }, i) => {
        const points = values[i].map((value, j) =>
          [400 * j / Math.max(1, data.length - 1), 38 - 36 * value / peak].join(',')
        ).join(' ');
        return <g key={key}>
          <polygon points={'0,38 ' + points + ' 400,38'} fill={color} fillOpacity=".1" />
          <polyline points={points} stroke={color} strokeLinejoin="round" strokeWidth="1.5"
            vectorEffect="non-scaling-stroke" fill="none" />
        </g>;
      })}
    </svg>
  );
}
